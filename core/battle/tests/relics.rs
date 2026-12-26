//! 遗器与位面饰品的账号转换、战斗结算和诊断回读。
mod cavern;
mod planar;

use std::{collections::BTreeMap, path::Path};

use account_core::{
    playable::{
        attributes::Attribute,
        conversion::{convert_playable_account, ConversionRequest},
        PlayableAccount,
    },
    reference::{Element as AccountElement, PlayableData},
    RawAccount, RAW_ACCOUNT_SCHEMA_VERSION,
};
use battle_core::{
    elements::Element,
    engine::simulate,
    expression::Expression,
    model::*,
    relics::{install_passerby, RelicLoadout, RelicTeammate},
};

use crate::common::{action, close, damage, scenario, state, unit};

/// 固定种子先跑内存场景。启用诊断时，对比同一场景保存、回读后的完整结算。
fn settle(s: &Scenario) -> BattleResult {
    let result = simulate(s, 42).unwrap();
    #[cfg(feature = "diagnostics")]
    {
        let replay = reload_and_run(s, false);
        assert_eq!(
            serde_json::to_value(&result).unwrap(),
            serde_json::to_value(&replay).unwrap(),
        );
    }
    result
}

#[cfg(feature = "diagnostics")]
fn reload_and_run(s: &Scenario, trace: bool) -> BattleResult {
    use battle_core::diagnostics::{self, ScenarioFile};
    let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap()).unwrap();
    diagnostics::simulate(&file.battle, 42, trace).unwrap()
}

/// 沿用公开试用模板，替换套装和白值速度。常驻加成只由账号转换计算。
fn trial(outer: &str, planar: &str, speed: f64, stats: &[(Attribute, f64)]) -> PlayableAccount {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../account/tests/fixtures/reference");
    let mut data = PlayableData::from_dir(&root, &root.join("traces.json")).unwrap();
    data.trials[0].relics.outer_set_id = outer.into();
    data.characters[0].base.speed = speed;
    data.trials[0].relics.stats.extend(stats.iter().copied());
    data.trials[0].relics.planar_set_id = planar.into();
    for id in ["106", "328"] {
        data.set_properties.entry(id.into()).or_default();
    }
    for (id, pieces, attr, value) in [
        ("101", 2, Attribute::OutgoingHealingBoost, 0.10),
        ("103", 2, Attribute::DefensePercent, 0.15),
        ("109", 2, Attribute::LightningDamageBoost, 0.10),
        ("110", 2, Attribute::WindDamageBoost, 0.10),
        ("111", 2, Attribute::BreakEffect, 0.16),
        ("111", 4, Attribute::BreakEffect, 0.16),
        ("308", 2, Attribute::EnergyRegenerationRate, 0.05),
        ("301", 2, Attribute::AttackPercent, 0.12),
        ("304", 2, Attribute::DefensePercent, 0.15),
        ("307", 2, Attribute::BreakEffect, 0.16),
        ("311", 2, Attribute::AttackPercent, 0.12),
        ("303", 2, Attribute::EffectHitRate, 0.10),
        ("329", 2, Attribute::SpeedPercent, 0.06),
        ("113", 2, Attribute::HpPercent, 0.12),
        ("313", 2, Attribute::CritRate, 0.04),
        ("305", 2, Attribute::CritDamage, 0.16),
        ("105", 2, Attribute::PhysicalDamageBoost, 0.10),
        ("104", 2, Attribute::IceDamageBoost, 0.10),
        ("302", 2, Attribute::HpPercent, 0.12),
        ("310", 2, Attribute::EffectResistance, 0.10),
        ("317", 2, Attribute::EnergyRegenerationRate, 0.05),
        ("327", 2, Attribute::CritRate, 0.08),
        ("314", 2, Attribute::AttackPercent, 0.12),
        ("324", 2, Attribute::CritDamage, 0.16),
        ("124", 2, Attribute::QuantumDamageBoost, 0.10),
        ("124", 4, Attribute::SpeedPercent, -0.08),
        ("320", 2, Attribute::SpeedPercent, 0.06),
        ("319", 2, Attribute::HpPercent, 0.12),
    ] {
        data.set_properties
            .entry(id.into())
            .or_default()
            .insert(pieces, BTreeMap::from([(attr, value)]));
    }
    let raw = RawAccount {
        schema_version: RAW_ACCOUNT_SCHEMA_VERSION,
        config_id: "trial".into(),
        game_version: None,
        data_snapshot: None,
        characters: vec![],
        light_cones: vec![],
        relics: vec![],
    };
    let request = ConversionRequest {
        config_id: "test".into(),
        character_aliases: BTreeMap::new(),
    };
    let account = convert_playable_account(&raw, &data, &request).unwrap();
    serde_json::from_slice(&serde_json::to_vec(&account).unwrap()).unwrap()
}

fn battle(outer: &str) -> Scenario {
    let account = trial(outer, "synthetic-inner", 120., &[]);
    let character = &account.characters[0];
    let counts = character.relics.set_counts(&account.owned_relics).unwrap();
    let mut healer = unit(UnitId(1), 120.);
    healer.stats.healing_bonus = character.panel.outgoing_healing_boost;
    healer.actions = vec![action(
        "heal",
        vec![
            Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 1000.,
                target: Target::AllyLowestHp,
            },
            damage(10_000., Target::EnemyLowestHp),
        ],
    )];
    let mut ally = unit(UnitId(0), 90.);
    ally.stats.max_hp = 5000.;
    ally.initial_hp = 100.;
    let mut s = scenario(vec![ally, healer], vec![vec![unit(UnitId(2), 60.)]]);
    s.ally_skill_points.initial = 3;
    install_passerby(&mut s, 1, &counts).unwrap();
    s
}

#[test]
fn converted_panel_heals_once_and_four_pieces_grant_one_point() {
    for (outer, healed, sp) in [("synthetic-outer", 1000., 3), ("101", 1100., 4)] {
        let result = settle(&battle(outer));
        assert_eq!(result.outcome, Outcome::Victory);
        assert_eq!(result.actions, 1);
        close(state(&result, UnitId(0)).hp - 100., healed);
        assert_eq!(result.ally_skill_points, sp);
    }
}

#[test]
fn mixed_outer_sets_do_not_award_a_starting_point() {
    for count in [2, 3] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.)],
            vec![vec![unit(UnitId(1), 60.)]],
        );
        s.max_actions = 1;
        s.ally_skill_points.initial = 3;
        let counts = BTreeMap::from([("101", count), ("102", 4 - count)]);
        install_passerby(&mut s, 0, &counts).unwrap();
        assert_eq!(settle(&s).ally_skill_points, 3);
    }
}

#[test]
fn only_participants_can_supply_opening_points() {
    let mut s = scenario(
        vec![unit(UnitId(0), 120.), unit(UnitId(1), 90.)],
        vec![vec![unit(UnitId(2), 60.)]],
    );
    s.ally_skill_points.initial = 3;
    s.max_actions = 1;
    s.mechanics.ally_positions = [BattleRow::Front, BattleRow::Back]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    s.mechanics.roster_only.insert(1);
    let counts = BTreeMap::from([("101", 4)]);
    assert_eq!(
        install_passerby(&mut s, 2, &counts).unwrap_err(),
        "unknown relic wearer at index 2"
    );
    install_passerby(&mut s, 1, &counts).unwrap();
    assert_eq!(settle(&s).ally_skill_points, 3);
    install_passerby(&mut s, 0, &counts).unwrap();
    assert_eq!(settle(&s).ally_skill_points, 4);
}

#[test]
fn distinct_wearers_each_grant_a_point() {
    let mut s = battle("101");
    install_passerby(&mut s, 0, &BTreeMap::from([("101", 4)])).unwrap();
    assert_eq!(settle(&s).ally_skill_points, 5);
}

#[test]
fn capped_start_and_later_wave_do_not_refund_spent_points() {
    let mut s = battle("101");
    s.ally_skill_points.initial = 5;
    s.allies[1].actions[0].sp_cost = 1;
    s.waves.push(vec![unit(UnitId(3), 60.)]);
    let result = settle(&s);
    assert_eq!(result.waves_cleared, 2);
    assert_eq!(result.ally_skill_points, 3);
}

#[test]
fn reviving_the_wearer_does_not_repeat_battle_start() {
    let mut wearer = unit(UnitId(0), 100.);
    wearer.revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 10.,
    });
    let mut enemy = unit(UnitId(1), 110.);
    enemy.actions = vec![action("hit", vec![damage(10_000., Target::EnemyLowestHp)])];
    let mut s = scenario(vec![wearer], vec![vec![enemy]]);
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.max_actions = 1;
    install_passerby(&mut s, 0, &BTreeMap::from([("101", 4)])).unwrap();
    let result = settle(&s);
    assert_eq!(state(&result, UnitId(0)).revivals_left, 0);
    close(state(&result, UnitId(0)).hp, 1000.);
    assert_eq!(result.ally_skill_points, 1);
}

#[test]
fn opening_point_is_resolved_in_character_buff_order() {
    // 先扣点能腾出空间，后扣点时过客已经在满点处结算。
    for (order, expected) in [
        (priority::EnterBattle::BeforeBattle, 5),
        (priority::EnterBattle::LateBuff, 4),
    ] {
        let mut s = battle("101");
        s.ally_skill_points.initial = 5;
        s.mechanics.register_trigger_at(
            order as i32,
            Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::SkillPoints {
                    amount: Expression::Constant { value: -1. },
                }],
            ),
        );
        assert_eq!(settle(&s).ally_skill_points, expected);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn diagnostic_reload_preserves_the_opening_and_heal() {
    let s = battle("101");
    let replayed = reload_and_run(&s, true);
    let original = settle(&s);
    assert_eq!(original.ally_skill_points, replayed.ally_skill_points);
    close(
        state(&original, UnitId(0)).hp,
        state(&replayed, UnitId(0)).hp,
    );
    close(original.remaining_av, replayed.remaining_av);
    let points: Vec<_> = replayed
        .events
        .iter()
        .filter(|event| event.kind == "skill_points")
        .collect();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].actor, EventId::Unit(UnitId(1)));
    assert_eq!(points[0].amount, Some(1.));
    close(points[0].av, 0.);
    let heal = replayed
        .events
        .iter()
        .find(|event| event.kind == "heal")
        .unwrap();
    assert_eq!(heal.target, Some(EventId::Unit(UnitId(0))));
    close(heal.amount.unwrap(), 1100.);
    assert!(points[0].index < heal.index);
}

/// 用转换后的账号配置创建一名可控穿戴者。行动参数由各对照用例指定。
fn dressed(outer: &str, planar: &str, speed: f64) -> Scenario {
    dressed_with_hit(outer, planar, speed, 0.)
}

fn dressed_with_hit(outer: &str, planar: &str, speed: f64, hit: f64) -> Scenario {
    from_account(&trial(
        outer,
        planar,
        speed,
        &[(Attribute::EffectHitRate, hit)],
    ))
}

fn from_account(account: &PlayableAccount) -> Scenario {
    assemble(account, None)
}

fn assemble(account: &PlayableAccount, sprite: Option<Unit>) -> Scenario {
    let mut s = with_panel(account, sprite);
    let team = [RelicTeammate {
        path: None,
        astral_express: false,
        effect_resistance: account.characters[0].panel.effect_resistance,
    }];
    equip_trial(&mut s, 0, account, &team);
    s
}

/// 将同一份试用配装交给指定角色，其余队员只参加阵容条件判定。
fn equip_trial(
    s: &mut Scenario,
    wearer: usize,
    account: &PlayableAccount,
    team: &[RelicTeammate<account_core::reference::GamePath>],
) {
    let character = &account.characters[0];
    let counts = character.relics.set_counts(&account.owned_relics).unwrap();
    RelicLoadout {
        counts: &counts,
        energy_regeneration_rate: character.panel.energy_regeneration_rate,
        effect_hit_rate: character.panel.effect_hit_rate,
    }
    .install_with_team(s, wearer, team)
    .unwrap();
}

fn with_panel(account: &PlayableAccount, sprite: Option<Unit>) -> Scenario {
    let panel = &account.characters[0].panel;
    let mut hero = unit(UnitId(0), panel.speed.total());
    hero.stats.attack = panel.attack.total();
    hero.stats.defense = panel.defense.total();
    hero.stats.crit_rate = panel.crit_rate;
    hero.stats.crit_damage = panel.crit_damage;
    hero.stats.healing_bonus = panel.outgoing_healing_boost;
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 60.)]]);
    if let Some(unit) = sprite {
        s.mechanics.memosprites.push(Memosprite {
            owner: UnitId(0),
            unit,
            position: BattlePosition::Line {
                row: BattleRow::Front,
                slot: 1,
            },
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
    }
    for (account_element, element) in [
        (AccountElement::Physical, Element::Physical),
        (AccountElement::Ice, Element::Ice),
        (AccountElement::Wind, Element::Wind),
        (AccountElement::Lightning, Element::Thunder),
        (AccountElement::Quantum, Element::Quantum),
    ] {
        if let Some(&value) = panel.elemental_damage_boost.get(&account_element) {
            s.mechanics
                .element_profiles
                .entry(UnitId(0))
                .or_insert_with(|| battle_core::elements::ElementProfile {
                    damage_bonus: BTreeMap::new(),
                    resistance: BTreeMap::new(),
                })
                .damage_bonus
                .insert(element, value);
        }
    }
    s.mechanics.base_attack.insert(UnitId(0), panel.attack.base);
    s.mechanics
        .base_defense
        .insert(UnitId(0), panel.defense.base);
    s.ally_skill_points.initial = 3;
    s.max_actions = 1;
    s
}

/// 穿戴者先召唤再行动，随后由面板独立的忆灵执行同一效果。
fn with_sprite(account: &PlayableAccount, effect: Effect) -> Scenario {
    let mut sprite = unit(UnitId(2), 300.);
    sprite.actions[0].effects = vec![effect.clone()];
    let mut s = assemble(account, Some(sprite));
    s.waves[0][0].stats.speed = 20.;
    s.allies[0].actions[0].effects = vec![Effect::SummonMemosprite { id: UnitId(2) }, effect];
    s.max_actions = 2;
    s
}

/// 只比较装配写入。账号提供的常驻属性在各套装的实际结算中另测。
#[cfg(feature = "diagnostics")]
#[test]
fn only_participants_reaching_the_first_dynamic_tier_register_effects() {
    for (id, active_counts) in [
        ("101", 4..=4),
        ("308", 2..=2),
        ("103", 4..=4),
        ("301", 2..=2),
        ("304", 2..=2),
        ("307", 2..=2),
        ("311", 2..=2),
        ("109", 4..=4),
        ("110", 4..=4),
        ("111", 4..=4),
        ("303", 2..=2),
        ("329", 2..=2),
        ("328", 2..=2),
        ("113", 4..=4),
        ("313", 2..=2),
        ("305", 2..=2),
        ("106", 2..=4),
        ("105", 4..=4),
        ("104", 4..=4),
        ("302", 2..=2),
        ("310", 2..=2),
        ("317", 2..=2),
        ("327", 2..=2),
        ("314", 2..=2),
        ("324", 2..=2),
        ("124", 4..=4),
        ("320", 2..=2),
        ("319", 2..=2),
    ] {
        for pieces in 0..=*active_counts.end() {
            for active in [true, false] {
                let mut s = scenario(
                    vec![unit(UnitId(0), 120.), unit(UnitId(1), 100.)],
                    vec![vec![unit(UnitId(2), 60.)]],
                );
                s.mechanics.ally_positions = [BattleRow::Front, BattleRow::Back]
                    .map(|row| BattlePosition::Line { row, slot: 0 })
                    .into();
                if !active {
                    s.mechanics.roster_only.insert(1);
                }
                s.mechanics.base_attack.insert(UnitId(0), 10.);
                s.mechanics.base_attack.insert(UnitId(1), 10.);
                s.mechanics.base_defense.insert(UnitId(1), 0.);
                let before = serde_json::to_value(&s).unwrap();
                RelicLoadout {
                    counts: &BTreeMap::from([(id, pieces)]),
                    energy_regeneration_rate: 1.,
                    effect_hit_rate: 0.,
                }
                .install_with_team(
                    &mut s,
                    1,
                    &[0, 0].map(|p| RelicTeammate {
                        path: Some(p),
                        astral_express: true,
                        effect_resistance: 0.,
                    }),
                )
                .unwrap();
                assert_eq!(
                    before != serde_json::to_value(&s).unwrap(),
                    active && active_counts.contains(&pieces),
                    "set {id}, pieces {pieces}, participant {active}"
                );
            }
        }
    }
}

fn fire_break(outer: &str, planar: &str, speed: f64) -> Scenario {
    let account = trial(outer, planar, speed, &[]);
    let mut s = from_account(&account);
    fire_target(&mut s);
    s.allies[0].actions[0].effects = vec![fire_hit(account.characters[0].panel.break_effect)];
    s
}

fn fire_target(s: &mut Scenario) {
    let id = s.waves[0][0].id;
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics
        .natural_weaknesses
        .insert(id, vec![Element::Fire]);
    s.mechanics.toughness.insert(id, 10.);
    s.mechanics.max_toughness.insert(id, 20.);
}

fn fire_hit(break_effect: f64) -> Effect {
    Effect::ElementalToughness {
        amount: 10.,
        element: Element::Fire,
        ignore_weakness: 0.,
        efficiency: 0.,
        super_break: None,
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect,
        },
        target: Target::AllEnemies,
    }
}

fn ready_ultimate(actor: &mut Unit) {
    let mut ult = action("ultimate", crate::common::idle().effects);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = actor.max_energy;
    actor.initial_energy = actor.max_energy;
    actor.actions.push(ult);
}

fn neutral_target(s: &mut Scenario) {
    s.mechanics.element_profiles.insert(
        s.waves[0][0].id,
        battle_core::elements::ElementProfile {
            damage_bonus: BTreeMap::new(),
            resistance: BTreeMap::from([
                (Element::Physical, 0.),
                (Element::Ice, 0.),
                (Element::Wind, 0.),
                (Element::Thunder, 0.),
                (Element::Quantum, 0.),
            ]),
        },
    );
}

fn elemental_hit(element: Element, ratio: f64, flat: f64, can_crit: bool) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: ratio },
        flat: Expression::Constant { value: flat },
        element: battle_core::elements::DamageElement::Fixed { element },
        attack_type: AttackType::Direct,
        can_crit,
        target: Target::AbilityTarget,
    }
}

fn crit_rate_hit() -> Effect {
    stat_hit(battle_core::mechanics::attributes::Attribute::CritRate)
}

/// 把当前属性的百分点变为不随机暴击的固定伤害，观察每次攻击读到的实际属性。
fn stat_hit(stat: battle_core::mechanics::attributes::Attribute) -> Effect {
    use battle_core::mechanics::attributes::Read;
    Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Multiply {
            left: Box::new(Expression::Attribute {
                stat,
                read: Read::Total,
            }),
            right: Box::new(Expression::Constant { value: 100. }),
        },
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

/// 两个独立攻击各自收尾，单次分组攻击中间多一个空收尾标记。
fn two_hits(hit: Effect, separate: bool) -> Vec<Effect> {
    if separate {
        vec![Effect::AttackInstance { effects: vec![hit] }; 2]
    } else {
        vec![
            hit.clone(),
            Effect::AttackFinish,
            Effect::AttackFinish,
            hit,
            Effect::AttackFinish,
        ]
    }
}

#[test]
fn sprite_inherits_the_panel_without_copying_shared_relics_twice() {
    use battle_core::mechanics::attributes::Attribute as BattleStat;

    // 完整继承主人的常规面板，同时单独获得一份共享套装加成。
    for mode in [InheritanceMode::Dynamic, InheritanceMode::Snapshot] {
        for (outer, planar, stat, inherited, expected) in [
            (
                "124",
                "319",
                BattleStat::CritRate,
                InheritedStat::CritRate,
                74.,
            ),
            (
                "124",
                "319",
                BattleStat::CritDamage,
                InheritedStat::CritDamage,
                256.,
            ),
            (
                "101",
                "320",
                BattleStat::HealingBonus,
                InheritedStat::HealingBonus,
                60.,
            ),
        ] {
            let speed = if outer == "124" { 100. } else { 180. };
            let account = trial(outer, planar, speed, &[]);
            let mut s = with_sprite(&account, stat_hit(stat));
            s.allies[0].stats.max_hp = 5000.;
            s.mechanics.memosprite_inheritance.insert(
                UnitId(2),
                vec![MemospriteInheritance {
                    stat: inherited,
                    mode,
                    ratio: 1.,
                }],
            );
            close(1000. - state(&settle(&s), UnitId(1)).hp, expected);
        }
    }
}
