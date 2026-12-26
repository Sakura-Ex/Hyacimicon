//! 合成分段测试。招式顺序、倍率和各段先伤害后削韧的时点均用于手算。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

fn branch(target: Target, broken: Vec<Effect>, intact: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::ToughnessBroken { target },
        then_effects: broken,
        else_effects: intact,
    }
}

fn mark(target: Target, recipient: Target, yes: f64, no: f64) -> Effect {
    let energy = |amount| Effect::Energy {
        amount,
        target: recipient,
    };
    branch(target, vec![energy(yes)], vec![energy(no)])
}

fn listen(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn ultimate(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 200.);
    hero.initial_energy = 100.;
    hero.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("ultimate", vec![Effect::AttackInstance { effects }])
    });
    let mut main = unit(UnitId(2), 1.);
    main.stats.toughness_broken = false;
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.), main]]);
    s.max_actions = 1;
    s
}

fn cast(s: &Scenario) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected an insert window")
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    let (id, op) = (d.id, d.legal[0].clone());
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [UnitId(1), UnitId(2)]
    );
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    session.into_result().unwrap()
}

fn strike(broken: f64, intact: f64) -> Effect {
    let hit = |flat, efficiency| {
        vec![
            damage(flat, Target::AbilityTarget),
            Effect::ElementalToughness {
                amount: 5.,
                element: Element::Wind,
                ignore_weakness: 1.,
                efficiency,
                super_break: None,
                break_damage: BreakDamage {
                    level_multiplier: 100.,
                    stance_unit: 10.,
                    break_effect: 0.,
                },
                target: Target::AbilityTarget,
            },
        ]
    };
    branch(Target::AbilityTarget, hit(broken, 0.), hit(intact, 1.))
}

#[test]
fn six_preset_strikes_and_a_finisher_share_one_attack_and_read_the_live_break() {
    let mut s = ultimate(vec![
        Effect::Repeat {
            count: Expression::Constant { value: 3. },
            effects: vec![strike(20., 10.), strike(10., 30.)],
        },
        // 末击声明动作可绑定主目标。条件与循环不参与可选目标推导。
        damage(40., Target::AbilityTarget),
    ]);
    s.mechanics.natural_weaknesses.insert(UnitId(2), vec![]);
    s.mechanics.toughness.insert(UnitId(2), 20.);
    s.mechanics.max_toughness.insert(UnitId(2), 20.);
    let record = |key: &str, field| Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value: Expression::Event { field },
    };
    s.mechanics.triggers.extend([
        listen(
            BattleEvent::Break,
            vec![mark(Target::EventTarget, Target::SelfUnit, 7., 0.)],
        ),
        listen(
            BattleEvent::AttackSegmentEnd,
            vec![mark(Target::AbilityTarget, Target::SelfUnit, 1., 10.)],
        ),
        listen(
            BattleEvent::AfterAttack,
            vec![
                record("id", EventValue::AttackId),
                record("segments", EventValue::SegmentIndex),
                record("hits", EventValue::HitIndex),
                record("targets", EventValue::TargetCount),
            ],
        ),
    ]);

    let r = cast(&s);
    let hero = state(&r, UnitId(0));
    assert_eq!(r.actions, 1);
    close(hero.dynamic_values[&"id".into()], 1.);
    close(hero.dynamic_values[&"segments".into()], 7.);
    close(hero.dynamic_values[&"hits".into()], 7.);
    close(hero.dynamic_values[&"targets".into()], 1.);
    // 前两段各削韧 5 × 2，第二段后击破。击破事件已见新状态，其余五段均读到已击破。
    close(hero.energy, 2. * 10. + 7. + 5.);
    close(state(&r, UnitId(2)).toughness, 0.);
    close(state(&r, UnitId(1)).hp, 1000.);
    // 前两段受未击破减伤，风击破另结 150，随后两对分段和独立尾击。
    close(
        state(&r, UnitId(2)).hp,
        1000. - (10. + 30.) * 0.9 - 150. - 2. * (20. + 10.) - 40.,
    );
}

#[test]
fn a_bound_primary_and_each_scoped_target_can_have_different_break_flags() {
    let s = ultimate(vec![
        damage(10., Target::AbilityTarget),
        Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::All,
            effects: vec![
                mark(Target::AbilityTarget, Target::ContextTarget, 10., 20.),
                mark(Target::ContextTarget, Target::ContextTarget, 1., 2.),
            ],
        },
    ]);
    let r = cast(&s);
    // 两个目标都未配置韧性槽，标志分别为真、假。逐目标作用域始终沿用手选的第二人。
    close(state(&r, UnitId(1)).energy, 21.);
    close(state(&r, UnitId(2)).energy, 22.);
}

#[test]
fn dead_primary_and_dead_context_target_do_not_fall_back_to_a_survivor() {
    let mut s = ultimate(vec![Effect::DynamicBounce {
        selection: battle_core::model::BounceSelection::BoundFirst,
        hits: battle_core::expression::Expression::Constant { value: 1. },
        repeat_factor: 1.,
        effects: vec![
            damage(2000., Target::ContextTarget),
            mark(Target::AbilityTarget, Target::SelfUnit, 10., 1.),
            mark(Target::ContextTarget, Target::SelfUnit, 20., 2.),
        ],
    }]);
    s.waves[0][1].stats.toughness_broken = true;
    let r = cast(&s);
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(0)).energy, 3.);
}

#[test]
fn recovery_changes_the_next_read_without_a_new_status() {
    let mut hero = unit(UnitId(0), 200.);
    hero.actions = vec![action(
        "check",
        vec![
            mark(Target::AbilityTarget, Target::SelfUnit, 10., 1.),
            damage(10., Target::AbilityTarget),
        ],
    )];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 125.)]]);
    s.max_av = 110.;
    s.mechanics.toughness_recovery.insert(UnitId(1));
    s.mechanics.max_toughness.insert(UnitId(1), 90.);
    s.mechanics.toughness.insert(UnitId(1), 0.);
    let r = simulate(&s, 42).unwrap();
    // 主角在 50 与 100 行动，敌人在 80 恢复韧性。
    close(state(&r, UnitId(0)).energy, 11.);
    close(state(&r, UnitId(1)).toughness, 90.);
    close(state(&r, UnitId(1)).hp, 981.);
}

#[test]
fn absent_bindings_are_false_and_event_source_is_distinct_from_the_listener() {
    let mut enemy = unit(UnitId(1), 200.);
    enemy.stats.toughness_broken = false;
    enemy.actions = vec![action("hit", vec![damage(10., Target::AbilityTarget)])];
    let mut s = scenario(vec![unit(UnitId(0), 1.)], vec![vec![enemy]]);
    s.max_actions = 1;
    let check = |target| mark(target, Target::SelfUnit, 10., 1.);
    s.mechanics.triggers.extend([
        listen(
            BattleEvent::BattleStart,
            vec![
                check(Target::AbilityTarget),
                check(Target::EventSource),
                check(Target::EventTarget),
            ],
        ),
        listen(
            BattleEvent::AfterAttack,
            vec![
                check(Target::SelfUnit),
                check(Target::EventSource),
                check(Target::EventTarget),
            ],
        ),
    ]);
    let r = simulate(&s, 42).unwrap();
    // 开场无绑定。攻击结束时，自身与受击者都是已击破的主角，来源是未击破的敌人。
    close(state(&r, UnitId(0)).energy, 3. + 10. + 1. + 10.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn toughness_condition_uses_the_standard_tagged_target_format() {
    use serde_json::json;
    let value = json!({"type":"toughness_broken","target":"context_target"});
    let condition: Condition = serde_json::from_value(value.clone()).unwrap();
    assert!(matches!(
        condition,
        Condition::ToughnessBroken {
            target: Target::ContextTarget
        }
    ));
    assert_eq!(serde_json::to_value(condition).unwrap(), value);
}

#[test]
fn rejects_missing_context_and_selectors_that_would_have_to_search_or_roll() {
    for target in [
        Target::ContextTarget,
        Target::AllEnemies,
        Target::AllAllies,
        Target::EnemyLowestHp,
        Target::AllyLowestHp,
        Target::EnemyRandomTaunt,
        Target::EnemyRandomUniform,
    ] {
        let s = ultimate(vec![mark(target, Target::SelfUnit, 1., 0.)]);
        let err = simulate(&s, 42).unwrap_err();
        if target == Target::ContextTarget {
            assert!(err.contains("outside a target scope"), "{err}");
        } else {
            assert!(err.contains("unsupported toughness_broken target"), "{err}");
        }
    }
}
