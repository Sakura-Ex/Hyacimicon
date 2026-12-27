//! 队伍资料、技能范围和共享战技点的构建与回放约束。
use crate::common::{action, close, scenario, state, unit};
use battle_core::{
    elements::Element,
    engine::simulate,
    expression::{Expression as X, FieldValue},
    model::*,
};

fn num(value: f64) -> X {
    X::Constant { value }
}
fn restore(amount: f64) -> Effect {
    Effect::SkillPoints {
        amount: num(amount),
    }
}
fn capacity(group: u32, n: f64) -> Effect {
    Effect::SkillPointCapacity {
        group,
        amount: num(n),
    }
}
fn energy(amount: X) -> Effect {
    Effect::DynamicEnergy {
        amount,
        target: Target::SelfUnit,
    }
}
fn check(condition: Condition, amount: f64) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![energy(num(amount))],
        else_effects: vec![],
    }
}

#[test]
fn capacity_replaces_per_source_takes_group_maximum_and_clamps_on_withdrawal() {
    let (a, b) = (UnitId(0), UnitId(1));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::BattleStart,
        vec![capacity(1, 2.), capacity(1, 3.), capacity(2, 1.)],
    ));
    s.mechanics.triggers.push(Trigger::new(
        b,
        BattleEvent::BattleStart,
        vec![capacity(1, 2.)],
    ));
    s.allies[0].actions = vec![action(
        "pay",
        vec![
            restore(12.),
            energy(X::Field {
                field: FieldValue::SkillPointCap,
            }),
            capacity(1, 0.),
        ],
    )];
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::SkillPointsRestored,
        vec![energy(X::Event {
            field: EventValue::ResourceAmount,
        })],
    ));
    s.mechanics.triggers.push(Trigger::new(
        b,
        BattleEvent::SkillPointsGained,
        vec![energy(X::Event {
            field: EventValue::ResourceAmount,
        })],
    ));
    let r = simulate(&s, 1).unwrap();
    assert_eq!(r.ally_skill_points, 8);
    close(state(&r, a).energy, 21.);
    close(state(&r, b).energy, 9.);
    s.allies[0].actions = vec![action("invalid", vec![capacity(3, 255.)])];
    assert!(simulate(&s, 1).unwrap_err().contains("capacity overflow"));
}

#[test]
fn identity_and_audience_queries_distinguish_friend_from_enemy_and_self() {
    let (a, b) = (UnitId(0), UnitId(1));
    let mut s = scenario(
        vec![unit(a, 100.), unit(b, 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    let path = BattlePath::Hunt;
    for id in [a, b] {
        s.mechanics
            .battle_profiles
            .insert(id, BattleProfile::new(42, Some(path), Element::Ice));
    }
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::BeforeSkillUse,
        vec![
            check(
                Condition::SharesPath {
                    target: Target::SelfUnit,
                },
                1.,
            ),
            check(
                Condition::CombatElement {
                    target: Target::SelfUnit,
                    element: Element::Ice,
                },
                2.,
            ),
            check(
                Condition::Audience {
                    audience: SkillAudience::Team,
                },
                4.,
            ),
            check(
                Condition::Audience {
                    audience: SkillAudience::Caster,
                },
                8.,
            ),
            check(Condition::EnhancedBasic, 16.),
            energy(X::Field {
                field: FieldValue::PathCount(path),
            }),
        ],
    ));
    s.allies[0].actions = vec![action(
        "assist",
        vec![Effect::Energy {
            amount: 1.,
            target: Target::AllAllies,
        }],
    )];
    close(state(&simulate(&s, 42).unwrap(), a).energy, 10.);
    let profile = s.mechanics.battle_profiles.get_mut(&a).unwrap();
    profile.enhanced_basics.push("assist".into());
    profile
        .audiences
        .insert("assist".into(), SkillAudience::Caster);
    close(state(&simulate(&s, 42).unwrap(), a).energy, 30.);
    s.mechanics.battle_profiles.get_mut(&b).unwrap().path = None;
    close(state(&simulate(&s, 42).unwrap(), a).energy, 28.);
}

#[test]
fn next_action_ranks_by_remaining_distance_over_speed_after_a_shift() {
    let (a, b, c, d) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(a, 120.), unit(b, 90.), unit(c, 70.)],
        vec![vec![unit(d, 1.)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "choose",
        vec![
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Ally(c),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Advance {
                    fraction: 0.4,
                    target: Target::ContextTarget,
                }],
            },
            Effect::WithTargets {
                selection: TargetSelection {
                    exclude_self: true,
                    count: Some(1),
                    order: TargetOrder::NextAction,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    amount: 7.,
                    target: Target::ContextTarget,
                }],
            },
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, b).energy, 0.);
    close(state(&r, c).energy, 7.);
}
