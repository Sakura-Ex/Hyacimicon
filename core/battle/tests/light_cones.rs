//! 光锥运行时系统集成测试（4.7 `TurnBasedGameData@dfdfe3337`）。
//!
//! 所有夹具均为自包含的最小合成数值，便于手算核验；不依赖 `diagnostics` 特性，
//! 在默认特性与 `--features diagnostics` 下均可完整执行。

mod offensive;
mod support;

use crate::common::*;
use battle_core::{
    content::*,
    decision::{DecisionPoint, Operation},
    elements::{Element, ElementProfile},
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::*,
};

fn num(value: f64) -> Expression {
    Expression::Constant { value }
}

fn lc(id: LightConeId, superimposition: u8) -> LightConeBuild {
    LightConeBuild {
        id,
        superimposition,
    }
}

fn build(owner: &str, id: u32, cone: Option<LightConeBuild>) -> CharacterBuild {
    let mut b = CharacterBuild::new(owner, id);
    b.light_cone = cone;
    b
}

fn build_no_traces(owner: &str, id: u32, cone: Option<LightConeBuild>) -> CharacterBuild {
    let mut b = build(owner, id, cone);
    b.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    b
}

fn hero_unit(id: &str, speed: f64) -> Unit {
    let mut u = unit(id, speed);
    u.stats.level = 80;
    u.stats.max_hp = 10_000.0;
    u.initial_hp = 10_000.0;
    u.stats.attack = 100.0;
    u.stats.defense = 100.0;
    u.stats.crit_rate = 0.0;
    u.stats.crit_damage = 0.5;
    u.stats.damage_bonus = 0.0;
    u
}

fn enemy_unit(id: &str, speed: f64) -> Unit {
    let mut e = unit(id, speed);
    e.stats.level = 80;
    e.stats.max_hp = 1_000_000.0;
    e.initial_hp = 1_000_000.0;
    e.stats.attack = 10.0;
    e.stats.defense = 0.0;
    e.stats.resistance = 0.0;
    e
}

fn set_toughness(s: &mut Scenario, enemy_id: &str, value: f64) {
    s.mechanics.toughness.insert(enemy_id.into(), value);
    s.mechanics.max_toughness.insert(enemy_id.into(), value);
}

/// 在光锥开场（`-80`）之前（`-95`）挂载常驻充能效率加成，用于验证 `RegenerateEnergy` 与 `DynamicEnergy` 差异。
fn add_opening_err(s: &mut Scenario, owner: &str, amount: f64) {
    let id = format!("test/{owner}/err");
    s.mechanics.modifier_definitions.insert(
        id.clone(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::EnergyRegenRate),
                value: num(amount),
            }],
        },
    );
    s.mechanics.register_trigger_at(
        -95,
        Trigger {
            owner: owner.into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::AddModifier {
                id,
                stacks: num(1.0),
                target: Target::SelfUnit,
            }],
        },
    );
}

fn elation_team() -> TeamBuild {
    TeamBuild {
        moment: Some(AhaMoment {
            speed: 100.0,
            base_damage: 100.0,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// 隔离测试动作数值时替换某队员的动作表，并清理角色原有动作引用以免触发未知动作校验。
/// 已登记的追击或纯效果动作名保留为空效果占位，避免角色固有监听报错且不干扰回合选招。
fn replace_actions(s: &mut Scenario, owner: &str, mut actions: Vec<Action>) {
    let has_resource = s.mechanics.resources.contains_key(owner);
    if let Some(unit) = s.allies.iter_mut().find(|u| u.id == owner) {
        let existing = std::mem::take(&mut unit.actions);
        let needs_ult = has_resource && !actions.iter().any(|a| a.kind == ActionKind::Ultimate);
        for old in existing {
            if (matches!(
                old.kind,
                ActionKind::FollowUp | ActionKind::InsertEffects | ActionKind::Elation
            ) || (needs_ult && old.kind == ActionKind::Ultimate))
                && !actions.iter().any(|a| a.id == old.id)
            {
                let effects = if old.kind == ActionKind::FollowUp {
                    vec![damage(0.0, Target::AbilityTarget)]
                } else {
                    vec![]
                };
                actions.push(Action {
                    effects,
                    sp_cost: 0,
                    sp_gain: 0,
                    energy_cost: 0.0,
                    energy_gain: 0.0,
                    ..old
                });
            }
        }
        unit.actions = actions;
    }
    let m = &mut s.mechanics;
    m.basic_enhancements.remove(owner);
    m.persistent_listeners.retain(|l| l.owner != owner);
    m.ally_target_actions.remove(owner);
    m.ally_target_weights.remove(owner);
    m.ally_preferences.remove(owner);
    m.ally_action_rules.remove(owner);
    m.request_only_actions.remove(owner);
    m.enemy_scores.remove(owner);
    m.enemy_target_modifiers.remove(owner);
    m.strong_enemy_targets.remove(owner);
    m.break_blast_targets.remove(owner);
    m.auto_skip_with_modifier.remove(owner);
    m.auto_skip_below_sp.remove(owner);
    m.auto_blast_attacks.remove(owner);
    m.auto_marked_attacks.remove(owner);
    m.auto_healing.remove(owner);
    m.action_modifier_requirements.remove(owner);
    m.insert_abilities.remove(owner);
    m.insert_action_priorities.remove(owner);
    m.combo_sequences.remove(owner);
    m.triggers
        .retain(|t| t.owner != owner || !requests_follow_up(&t.effects));
}

fn requests_follow_up(effects: &[Effect]) -> bool {
    effects.iter().any(|effect| match effect {
        Effect::RequestUniqueFollowUp { .. } => true,
        Effect::Conditional {
            then_effects,
            else_effects,
            ..
        } => requests_follow_up(then_effects) || requests_follow_up(else_effects),
        Effect::Chance { effects, .. }
        | Effect::DynamicChance { effects, .. }
        | Effect::Limited { effects, .. }
        | Effect::Repeat { effects, .. }
        | Effect::WithTargets { effects, .. }
        | Effect::WithEnemyTargets { effects, .. }
        | Effect::ForEachAttackTarget { effects } => requests_follow_up(effects),
        _ => false,
    })
}

fn lc_mod(owner: &str, cone: LightConeId, slot: &str) -> String {
    format!("lc/{owner}/{}/{slot}", cone.raw())
}

fn global_lc_mod(cone: LightConeId, slot: &str) -> String {
    format!("lc/global/{}/{slot}", cone.raw())
}

fn mod_stacks(result: &BattleResult, unit_id: &str, mod_id: &str) -> u32 {
    state(result, unit_id)
        .modifiers
        .iter()
        .filter(|m| m.id == mod_id)
        .map(|m| m.stacks)
        .sum()
}

fn mod_entry<'a>(
    result: &'a BattleResult,
    unit_id: &str,
    mod_id: &str,
) -> Option<&'a ModifierState> {
    state(result, unit_id)
        .modifiers
        .iter()
        .find(|m| m.id == mod_id)
}

fn run_manual(
    s: &Scenario,
    seed: u64,
    mut choose: impl FnMut(
        usize,
        &DecisionPoint,
        &[Operation],
        &Scenario,
    ) -> Option<(usize, Option<String>)>,
) -> BattleResult {
    let mut session = BattleSession::new(s, seed).unwrap();
    let mut step_idx = 0usize;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        match choose(step_idx, &d.point, &d.legal, s) {
            Some((opt_idx, Some(target))) => {
                let op = d.legal[opt_idx].clone();
                session.submit_targeted(id, op, &target).unwrap();
            }
            Some((opt_idx, None)) => {
                let op = d.legal[opt_idx].clone();
                session.submit(id, Some(op)).unwrap();
            }
            None => session.submit(id, None).unwrap(),
        }
        step_idx += 1;
    }
    session.into_result().unwrap()
}

fn install_scene(
    allies: Vec<Unit>,
    enemies: Vec<Vec<Unit>>,
    builds: &[CharacterBuild],
    team: TeamBuild,
) -> Scenario {
    let mut s = scenario(allies, enemies);
    s.ally_skill_points = SkillPoints {
        initial: 5,
        maximum: 5,
    };
    s.install_lineup_with_fixed_allies(builds, team).unwrap();
    s
}

fn make_element_zero(s: &mut Scenario, id: &str, elem: Element) {
    s.mechanics
        .element_profiles
        .entry(id.into())
        .or_insert_with(|| ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        })
        .resistance
        .insert(elem, 0.0);
}

#[test]
fn invalid_superimposition_is_rejected() {
    for bad in [0u8, 6u8] {
        let mut s = scenario(
            vec![hero_unit("p", 100.0)],
            vec![vec![enemy_unit("e", 1.0)]],
        );
        let err = s
            .install_lineup_with_fixed_allies(
                &[build(
                    "p",
                    1408,
                    Some(lc(LightConeId::THUS_BURNS_THE_DAWN, bad)),
                )],
                TeamBuild::default(),
            )
            .unwrap_err();
        assert!(
            err.contains("superimposition"),
            "unexpected error for S{bad}: {err}"
        );
    }
}

#[test]
fn path_mismatch_missing_path_and_unregistered_cone_are_skipped_without_error() {
    // 1. 命途不匹配：同谐角色星期日（1313）装备毁灭光锥黎明恰如此燃烧（23044）
    let mut s = install_scene(
        vec![hero_unit("sunday", 100.0)],
        vec![vec![enemy_unit("e", 1.0)]],
        &[build(
            "sunday",
            1313,
            Some(lc(LightConeId::THUS_BURNS_THE_DAWN, 5)),
        )],
        TeamBuild::default(),
    );
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    assert!(mod_entry(
        &r,
        "sunday",
        &lc_mod("sunday", LightConeId::THUS_BURNS_THE_DAWN, "def_ignore")
    )
    .is_none());

    // 2. 缺少命途（path: None）：货币战争后台帕姆（604202）装备任意光锥均不挂载且不报错
    let mut s_pam = scenario(
        vec![hero_unit("pam", 100.0), hero_unit("front", 100.0)],
        vec![vec![enemy_unit("e", 1.0)]],
    );
    s_pam.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
    ];
    s_pam
        .install_lineup_with_fixed_allies(
            &[build(
                "pam",
                604202,
                Some(lc(LightConeId::A_GROUNDED_ASCENT, 5)),
            )],
            TeamBuild::default(),
        )
        .unwrap();
    s_pam.max_actions = 1;
    let r_pam = simulate(&s_pam, 1).unwrap();
    assert!(mod_entry(
        &r_pam,
        "pam",
        &lc_mod("pam", LightConeId::A_GROUNDED_ASCENT, "hymn")
    )
    .is_none());

    // 3. 未注册的合法光锥编号静默跳过
    let unregistered = LightConeId::new(20001).unwrap();
    assert!(light_cone_registration(unregistered).is_none());
    let mut s_unreg = install_scene(
        vec![hero_unit("p", 100.0)],
        vec![vec![enemy_unit("e", 1.0)]],
        &[build("p", 1408, Some(lc(unregistered, 5)))],
        TeamBuild::default(),
    );
    s_unreg.max_actions = 1;
    simulate(&s_unreg, 1).unwrap();
}

#[test]
fn currency_wars_back_row_skips_dynamic_cone_and_preserves_panel_multiplier() {
    let mut s = scenario(
        vec![hero_unit("p", 100.0), hero_unit("front", 100.0)],
        vec![vec![enemy_unit("e", 1.0)]],
    );
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
    ];
    s.mechanics.currency_wars = vec![
        CurrencyWarsPanel {
            row: BattleRow::Back,
            independent_multiplier: 1.35,
            ..Default::default()
        },
        CurrencyWarsPanel {
            row: BattleRow::Front,
            ..Default::default()
        },
    ];
    s.install_lineup_with_fixed_allies(
        &[build(
            "p",
            140802,
            Some(lc(LightConeId::THUS_BURNS_THE_DAWN, 5)),
        )],
        TeamBuild::default(),
    )
    .unwrap();
    s.max_actions = 1;
    close(s.mechanics.currency_wars[0].independent_multiplier, 1.35);
    let r = simulate(&s, 42).unwrap();
    assert!(mod_entry(
        &r,
        "p",
        &lc_mod("p", LightConeId::THUS_BURNS_THE_DAWN, "def_ignore")
    )
    .is_none());
}

#[test]
fn static_ability_properties_are_not_double_counted_by_battle_core() {
    // 23002(ATK%), 23015(CR), 23038(CD), 23044(BaseSpeed), 23054(SPD%) 均由 core/account 处理。
    let cases = [
        (1408, LightConeId::SOMETHING_IRREPLACEABLE),
        (1408, LightConeId::BRIGHTER_THAN_THE_SUN),
        (1408, LightConeId::THUS_BURNS_THE_DAWN),
        (1403, LightConeId::IF_TIME_WERE_A_FLOWER),
        (1502, LightConeId::YAO_GUANG_SIGNATURE),
    ];
    for (char_id, cone_id) in cases {
        let mut with_cone = hero_unit("p", 100.0);
        with_cone.stats.attack = 100.0;
        with_cone.stats.crit_rate = 0.05;
        with_cone.stats.crit_damage = 0.5;
        let without_cone = with_cone.clone();

        let team = if char_id == 1502 {
            elation_team()
        } else {
            TeamBuild::default()
        };
        let mut s_with = install_scene(
            vec![with_cone],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build("p", char_id, Some(lc(cone_id, 5)))],
            team.clone(),
        );
        let mut s_without = install_scene(
            vec![without_cone],
            vec![vec![enemy_unit("e", 1.0)]],
            &[build("p", char_id, None)],
            team,
        );
        let add_probe = |s: &mut Scenario| {
            let stats = [
                (
                    "probe_atk",
                    battle_core::mechanics::attributes::Attribute::Attack,
                ),
                (
                    "probe_cr",
                    battle_core::mechanics::attributes::Attribute::CritRate,
                ),
                (
                    "probe_cd",
                    battle_core::mechanics::attributes::Attribute::CritDamage,
                ),
                (
                    "probe_spd",
                    battle_core::mechanics::attributes::Attribute::Speed,
                ),
            ];
            let effects = stats
                .into_iter()
                .map(|(key, stat)| Effect::SetDynamicValue {
                    key: key.into(),
                    value: Expression::Attribute {
                        stat,
                        read: battle_core::mechanics::attributes::Read::Total,
                    },
                    target: Target::SelfUnit,
                })
                .collect();
            s.mechanics.register_trigger_at(
                0,
                Trigger {
                    owner: "p".into(),
                    event: BattleEvent::BattleStart,
                    subject: None,
                    action: None,
                    uses: 1,
                    expires_on: None,
                    duration: 0,
                    effects,
                },
            );
        };
        add_probe(&mut s_with);
        add_probe(&mut s_without);
        s_with.max_actions = 0;
        s_without.max_actions = 0;
        let r_with = simulate(&s_with, 1).unwrap();
        let r_without = simulate(&s_without, 1).unwrap();
        close(state(&r_with, "p").speed, state(&r_without, "p").speed);
        let (d_atk, d_cr, d_cd, d_spd) = match cone_id {
            LightConeId::IF_TIME_WERE_A_FLOWER => (0.0, 0.0, 0.96, 0.0),
            LightConeId::YAO_GUANG_SIGNATURE => (0.0, 0.14, 0.60, 0.0),
            _ => (0.0, 0.0, 0.0, 0.0),
        };
        for (key, delta) in [
            ("probe_atk", d_atk),
            ("probe_cr", d_cr),
            ("probe_cd", d_cd),
            ("probe_spd", d_spd),
        ] {
            close(
                state(&r_with, "p").dynamic_values[key],
                state(&r_without, "p").dynamic_values[key] + delta,
            );
        }
        let no_static = state(&r_with, "p")
            .modifiers
            .iter()
            .filter(|m| m.id.starts_with("lc/"))
            .all(|m| !m.id.ends_with("/static"));
        assert!(no_static);
        if cone_id == LightConeId::SOMETHING_IRREPLACEABLE
            || cone_id == LightConeId::BRIGHTER_THAN_THE_SUN
            || cone_id == LightConeId::THUS_BURNS_THE_DAWN
        {
            assert_eq!(state(&r_with, "p").hp, state(&r_without, "p").hp);
            assert_eq!(state(&r_with, "p").speed, state(&r_without, "p").speed);
            assert_eq!(mod_stacks(&r_with, "p", &lc_mod("p", cone_id, "atk")), 0);
            assert_eq!(mod_stacks(&r_with, "p", &lc_mod("p", cone_id, "cr")), 0);
        }
        if cone_id == LightConeId::YAO_GUANG_SIGNATURE {
            close(state(&r_with, "p").speed, 100.0);
        }
    }
}

#[test]
fn light_cone_opening_and_turn_start_priorities_match_priority_config() {
    // 核验开场 -92/-90 < 光锥 -80 < -60 < 0，以及 TurnStart <200 < 200（23044 移除）。
    let mut s = install_scene(
        vec![hero_unit("p", 100.0)],
        vec![vec![enemy_unit("e", 1.0)]],
        &[build(
            "p",
            1213,
            Some(lc(LightConeId::THUS_BURNS_THE_DAWN, 5)),
        )],
        TeamBuild::default(),
    );
    s.mechanics
        .natural_weaknesses
        .insert("e".into(), vec![Element::Imaginary]);
    s.allies[0].initial_energy = 140.0;
    // action 1 = t=0 Ult 挂上 blazing_sun；action 2 = 第 1 自然回合，TurnStart 先于 200 仍保有 blazing_sun，200 后被移除。
    s.max_actions = 2;
    let check_has_lc =
        |s: &mut Scenario, event: BattleEvent, prio: i32, key: &str, mod_id: String| {
            s.mechanics.register_trigger_at(
                prio,
                Trigger {
                    owner: "p".into(),
                    event,
                    subject: (event == BattleEvent::TurnStart).then(|| "p".into()),
                    action: None,
                    uses: 0,
                    expires_on: None,
                    duration: 0,
                    effects: vec![Effect::Conditional {
                        condition: Condition::HasModifier {
                            id: mod_id,
                            target: Target::SelfUnit,
                        },
                        then_effects: vec![Effect::SetDynamicValue {
                            key: key.into(),
                            value: num(1.0),
                            target: Target::SelfUnit,
                        }],
                        else_effects: vec![Effect::SetDynamicValue {
                            key: key.into(),
                            value: num(0.0),
                            target: Target::SelfUnit,
                        }],
                    }],
                },
            );
        };

    let def_mod = lc_mod("p", LightConeId::THUS_BURNS_THE_DAWN, "def_ignore");
    let sun_mod = lc_mod("p", LightConeId::THUS_BURNS_THE_DAWN, "blazing_sun");
    check_has_lc(
        &mut s,
        BattleEvent::BattleStart,
        -92,
        "at_n92",
        def_mod.clone(),
    );
    check_has_lc(
        &mut s,
        BattleEvent::BattleStart,
        -90,
        "at_n90",
        def_mod.clone(),
    );
    check_has_lc(
        &mut s,
        BattleEvent::BattleStart,
        -60,
        "at_n60",
        def_mod.clone(),
    );
    check_has_lc(&mut s, BattleEvent::BattleStart, 0, "at_0", def_mod);
    check_has_lc(
        &mut s,
        BattleEvent::TurnStart,
        100,
        "sun_at_100",
        sun_mod.clone(),
    );
    check_has_lc(&mut s, BattleEvent::TurnStart, 201, "sun_at_201", sun_mod);

    let r = run_manual(&s, 7, |_, point, legal, s| {
        if *point == DecisionPoint::Insert {
            legal
                .iter()
                .position(|op| s.allies[op.actor].actions[op.action].kind == ActionKind::Ultimate)
                .map(|i| (i, None))
        } else {
            let idx = legal
                .iter()
                .position(|op| s.allies[op.actor].actions[op.action].kind == ActionKind::Basic)
                .unwrap_or(0);
            Some((idx, None))
        }
    });
    let vals = &state(&r, "p").dynamic_values;
    assert_eq!(vals.get("at_n92").copied(), Some(0.0));
    assert_eq!(vals.get("at_n90").copied(), Some(0.0));
    assert_eq!(vals.get("at_n60").copied(), Some(1.0));
    assert_eq!(vals.get("at_0").copied(), Some(1.0));
    assert_eq!(vals.get("sun_at_100").copied(), Some(1.0));
    assert_eq!(vals.get("sun_at_201").copied(), Some(0.0));
}
