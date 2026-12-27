//! 角色组装、手动选招和伤害观测的共用场景。
use battle_core::{
    content::{CharacterBuild, SkillLevels, TeamBuild, Traces},
    decision::{Decision, DecisionPoint},
    elements::Element,
    engine::{BattleSession, BattleStep},
    model::{BattleResult, Scenario, UnitId, UnitResult},
};

/// 固定普攻 6 级、战技/终结技/天赋 10 级，关闭三条额外能力。
/// None 沿用场景或注册表的能量，Some(0.) 验证明确的零能量。
pub(crate) fn build_at(owner: UnitId, id: u32, initial_energy: Option<f64>) -> CharacterBuild {
    let mut b = CharacterBuild::new(owner, id);
    b.initial_energy = initial_energy;
    b.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    b.levels = SkillLevels {
        basic: 6,
        skill: 10,
        ultimate: 10,
        talent: 10,
        ..Default::default()
    };
    b
}

pub(crate) fn add_elements(s: &mut Scenario, elements: &[Element]) {
    for profile in s.mechanics.element_profiles.values_mut() {
        for &element in elements {
            profile.damage_bonus.insert(element, 0.);
            profile.resistance.insert(element, 0.);
        }
    }
}

pub(crate) const TARGET_HP: f64 = 100_000.;
pub(crate) fn target_loss(r: &BattleResult, id: UnitId) -> f64 {
    TARGET_HP - crate::common::state(r, id).hp
}

pub(crate) fn enemy_loss(r: &BattleResult, i: usize) -> f64 {
    let first_enemy = r.units.iter().take_while(|u| u.ally).count();
    let enemy = crate::common::state(r, UnitId(first_enemy + i));
    assert!(!enemy.ally);
    TARGET_HP - enemy.hp
}

/// 跳过没有合法操作的插入窗口。需要主动放弃的窗口交给用例决定。
pub(crate) fn next_decision(session: &mut BattleSession<'_>) -> Decision {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected decision")
        };
        if d.point != DecisionPoint::Insert || !d.legal.is_empty() {
            return d.clone();
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    }
}

pub(crate) fn observed(d: &Decision, id: UnitId) -> &UnitResult {
    d.observation
        .units
        .iter()
        .find(|u| u.id == id)
        .unwrap_or_else(|| panic!("missing {id} at {:?}", d.point))
}

/// 一组便于手算的量子伤害靶。取消随机幸运一击，保留引擎真实的行动和伤害结算。
pub(crate) fn quantum_scene(
    party: Vec<(battle_core::model::Unit, battle_core::model::BattleRow)>,
    enemies: usize,
) -> battle_core::model::Scenario {
    use crate::common::{scenario, unit};
    use battle_core::{
        elements::{Element, ElementProfile},
        model::*,
    };
    let (allies, rows): (Vec<_>, Vec<_>) = party.into_iter().unzip();
    let foes = (0..enemies)
        .map(|i| {
            let mut foe = unit(UnitId(allies.len() + i), 1.);
            foe.stats.max_hp = TARGET_HP;
            foe.initial_hp = foe.stats.max_hp;
            foe
        })
        .collect();
    let mut s = scenario(allies, vec![foes]);
    s.max_actions = 1;
    s.mechanics.currency_wars = rows
        .into_iter()
        .map(|row| CurrencyWarsPanel {
            row,
            lucky_hit_rate: 0.,
            ..Default::default()
        })
        .collect();
    for u in s.allies.iter().chain(&s.waves[0]) {
        s.mechanics.element_profiles.insert(
            u.id,
            ElementProfile {
                damage_bonus: [(Element::Quantum, 0.)].into(),
                resistance: [(Element::Quantum, 0.)].into(),
            },
        );
    }
    s
}
/// 首位角色在首个普通回合施放战技，检查显式选择和选人随机记录。
#[cfg(feature = "diagnostics")]
pub(crate) fn replay_skill_target(
    s: &Scenario,
    explicit: Option<usize>,
    recorded: Option<usize>,
) -> Result<(), String> {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let skill = &s.allies[0]
        .actions
        .iter()
        .find(|a| a.kind == battle_core::model::ActionKind::Skill)
        .unwrap()
        .id;
    let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap()).unwrap();
    let mut choice = json!({"kind":"action", "actor":0, "action":skill});
    if let Some(id) = explicit {
        choice["target"] = json!(id);
    }
    let draws: Vec<_> = recorded
        .into_iter()
        .map(|id| {
            json!({
                "step":1, "actor":0, "action":skill,
                "result":{"kind":"formation","target":id}
            })
        })
        .collect();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1, "steps":[{"point":"insert", "choice":{"kind":"skip"}},
            {"point":"normal_turn", "choice":choice}], "random_outcomes":draws
    }))
    .unwrap();
    replay(&file, 42, &script).map(|_| ())
}

pub(crate) fn play(
    s: &battle_core::model::Scenario,
    steps: &[(usize, battle_core::model::ActionKind, Option<UnitId>)],
) -> battle_core::model::BattleResult {
    #[cfg(feature = "diagnostics")]
    let session = BattleSession::with_trace(s, 42, true).unwrap();
    #[cfg(not(feature = "diagnostics"))]
    let session = BattleSession::new(s, 42).unwrap();
    play_steps(s, session, steps)
}

pub(crate) fn play_steps(
    s: &Scenario,
    mut session: BattleSession<'_>,
    steps: &[(usize, battle_core::model::ActionKind, Option<UnitId>)],
) -> BattleResult {
    use battle_core::model::ActionKind;
    let mut commands = steps.iter().peekable();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert
            && !matches!(commands.peek(), Some((_, ActionKind::Ultimate, _)))
        {
            session.submit(id, None).unwrap();
            continue;
        }
        if d.legal.len() == 1
            && !d.observation.units[d.legal[0].actor].ally
            && d.point == DecisionPoint::NormalTurn
        {
            let op = d.legal[0].clone();
            session.submit(id, Some(op)).unwrap();
            continue;
        }
        let &(actor, kind, target) = commands.next().expect("missing decision");
        let op = d
            .legal
            .iter()
            .find(|o| o.actor == actor && s.allies[actor].actions[o.action].kind == kind)
            .unwrap_or_else(|| panic!("missing {actor} {kind:?} at {:?}: {:?}", d.point, d.legal))
            .clone();
        if let Some(t) = target {
            session.submit_targeted(id, op, t).unwrap();
        } else {
            session.submit(id, Some(op)).unwrap();
        }
    }
    assert!(commands.next().is_none());
    session.into_result().unwrap()
}

pub(crate) fn elation_scene(
    party: Vec<(battle_core::model::Unit, battle_core::model::BattleRow)>,
    foes: usize,
    base: bool,
) -> battle_core::model::Scenario {
    let mut s = quantum_scene(party, foes);
    if base {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    add_elements(&mut s, &[Element::Imaginary, Element::Physical]);
    s
}
pub(crate) fn elation_team(speed: f64) -> TeamBuild {
    use battle_core::model::*;
    TeamBuild {
        moment: Some(AhaMoment {
            speed,
            base_damage: 100.,
            ..Default::default()
        }),
        ..Default::default()
    }
}
pub(crate) fn elation_build(owner: UnitId, id: u32) -> CharacterBuild {
    let mut b = build_at(owner, id, Some(0.));
    b.levels.elation = 10;
    b
}
/// 同一次装队失败后，原场景的阵容、面板、动作和联动都必须保留。
#[track_caller]
pub(crate) fn rejected_install(
    scene: &mut Scenario,
    install: impl FnOnce(&mut Scenario) -> Result<(), String>,
) -> String {
    let before = format!("{scene:?}");
    let error = install(scene).expect_err("installation unexpectedly succeeded");
    assert_eq!(format!("{scene:?}"), before, "{error}");
    error
}

/// 让首个敌人换一条生命。两阶段共用敌人实例，可单独验证阶段清状态的影响。
pub(crate) fn phase_first_enemy(s: &mut Scenario, hp: f64, clear_modifiers: bool) {
    let foe = &mut s.waves[0][0];
    foe.initial_hp = hp;
    s.mechanics.enemy_phases.insert(
        foe.id,
        vec![battle_core::model::EnemyPhase {
            max_hp: TARGET_HP,
            clear_modifiers,
            ..Default::default()
        }],
    );
}

/// 在技能或伤害事件之后解除指定队员的追击限制。解除后不再制造新的攻击事件。
pub(crate) fn block_follow_until(
    s: &mut Scenario,
    owner: UnitId,
    start: battle_core::model::BattleEvent,
    subject: Option<UnitId>,
    release: UnitId,
) {
    use battle_core::model::*;
    let lock = crate::common::restrict_turn(
        s,
        "pause_follow",
        Permission::FollowUp,
        Target::SelfUnit,
        None,
    );
    s.mechanics.register_trigger(Trigger {
        subject: subject.map(EventId::Unit),
        uses: 1,
        ..Trigger::new(owner, start, vec![lock])
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(release.into()),
        ..Trigger::new(
            owner,
            BattleEvent::ActionEnd,
            vec![Effect::RevokeModifier {
                id: "cw/status/pause_follow".into(),
            }],
        )
    });
}

/// 完整组装前台刃，再用指定普攻构造损血边界。保留角色的两类追击和状态监听。
pub(crate) fn blade_loss_scene(s: &mut Scenario, stars: u8, attack: battle_core::model::Action) {
    let [owner] = s.allies.as_slice() else {
        panic!("expected one Blade")
    };
    let build = {
        let mut b = build_at(owner.id, 120502, Some(0.));
        b.stars = stars;
        b
    };
    s.install_lineup(&[build], TeamBuild::default()).unwrap();
    s.mechanics.currency_wars[0].lucky_hit_rate = 0.;
    // 仅保留追击与测试用扣血动作，移除原动作表的预检和选敌规则。
    let id = s.allies[0].id;
    s.mechanics.auto_profiles.remove(&id);
    s.mechanics.break_blast_targets.remove(&id);
    let actions = &mut s.allies[0].actions;
    actions.retain(|a| matches!(a.id.as_str(), "blade.extra" | "blade.charged"));
    actions.insert(0, attack);
}
