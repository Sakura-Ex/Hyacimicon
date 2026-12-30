//! 状态施加与驱散沿用实际提交结果，回调可以在读取回执前改写状态簿。
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::{Expression, TargetContextField},
    model::*,
    modifiers::Property,
    variables::ValueKey,
};

fn scene() -> Scenario {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s
}

fn mark(s: &mut Scenario) -> Effect {
    timed_status(
        s,
        "mark",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap()
}

fn read(field: OutcomeField, target: Target) -> Effect {
    Effect::DynamicEnergy {
        amount: field.read(),
        target,
    }
}

fn observe(effect: Effect, status: EffectStatus) -> Effect {
    Effect::WithResult {
        effect: Box::new(effect),
        on_each: vec![
            Effect::Conditional {
                condition: Condition::OutcomeIs { status },
                then_effects: vec![Effect::Energy {
                    amount: 10.,
                    target: Target::ContextTarget,
                }],
                else_effects: vec![],
            },
            read(OutcomeField::Actual, Target::ContextTarget),
        ],
        on_complete: vec![
            read(OutcomeField::Count, Target::SelfUnit),
            read(OutcomeField::SuccessCount, Target::SelfUnit),
            read(OutcomeField::TotalActual, Target::SelfUnit),
        ],
    }
}

/// 首次施加新增一层，刷新仍成功。旧成功分支移除原件后，两笔记录保留各自的增量。
#[test]
fn refresh_keeps_zero_gain_after_success_removes_the_instance() {
    let mut s = scene();
    let first = mark(&mut s);
    let refresh = Effect::ApplyModifier {
        id: "cw/status/mark".into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
        options: Box::new(ModifierOptions {
            on_success: vec![Effect::RemoveModifier {
                id: "cw/status/mark".into(),
                from_any_source: true,
                target: Target::ContextTarget,
            }],
            ..Default::default()
        }),
    };
    s.allies[0].actions = vec![action(
        "refresh",
        vec![
            observe(first, EffectStatus::Applied),
            observe(refresh, EffectStatus::Applied),
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 5.);
    close(state(&r, UnitId(1)).energy, 21.);
    assert!(state(&r, UnitId(1)).modifiers.is_empty());
}

/// 免疫、抵抗和固定概率未命中都执行旧失败分支，只有抵抗触发旧抵抗分支。
#[test]
fn rejection_reuses_the_original_check() {
    for (property, chance, status, expected) in [
        (
            Property::Immunity(StatusKind::Buff),
            Chance::Base(Expression::Constant { value: 1. }),
            EffectStatus::Blocked,
            12.,
        ),
        (
            Property::EffectRes,
            Chance::Base(Expression::Constant { value: 1. }),
            EffectStatus::Resisted,
            15.,
        ),
        (
            Property::EffectRes,
            Chance::Fixed(Expression::Constant { value: 0. }),
            EffectStatus::Skipped,
            12.,
        ),
    ] {
        let mut s = scene();
        let _ = mark(&mut s);
        let block = timed_status(
            &mut s,
            "guard",
            StatusKind::Debuff,
            2,
            &[property],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        let apply = Effect::ApplyModifier {
            id: "cw/status/mark".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllEnemies,
            options: Box::new(ModifierOptions {
                chance: Some(chance),
                on_failure: vec![Effect::Energy {
                    amount: 2.,
                    target: Target::ContextTarget,
                }],
                on_resisted: vec![Effect::Energy {
                    amount: 3.,
                    target: Target::ContextTarget,
                }],
                ..Default::default()
            }),
        };
        s.allies[0].actions = vec![action("attempt", vec![block, observe(apply, status)])];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).energy, 1.);
        close(state(&r, UnitId(1)).energy, expected);
    }
}

/// 移除通知重施同名状态，驱散计数和回执仍只计入被摘下的旧实例。
#[test]
fn dispel_counts_the_old_instance_even_when_reapplied() {
    let kind = StatusKind::Buff;
    let target = Target::AllEnemies;
    for dispel in [
        Effect::Dispel {
            kind,
            target,
            count: Some(1),
        },
        Effect::DispelLatest { kind, target },
        Effect::DispelMatching {
            kind,
            target,
            any_of: vec![],
            limit: None,
            include_defeated: false,
            count_key: Some("removed".into()),
        },
        Effect::DispelWith {
            category: DispelCategory::Status(kind),
            target,
            any_of: vec![],
            limit: None,
            options: Box::default(),
            count_key: Some("removed".into()),
        },
    ] {
        let mut s = scene();
        let apply = mark(&mut s);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![apply.clone()],
        ));
        let writes_count = matches!(
            dispel,
            Effect::DispelMatching { .. } | Effect::DispelWith { .. }
        );
        s.allies[0].actions = vec![action(
            "clean",
            vec![apply, observe(dispel, EffectStatus::Applied)],
        )];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(0)).energy, 3.);
        close(state(&r, UnitId(1)).energy, 11.);
        assert_eq!(state(&r, UnitId(1)).modifiers.len(), 1);
        if writes_count {
            close(
                state(&r, UnitId(0)).dynamic_values[&ValueKey::from("removed")],
                1.,
            );
        }
    }
}

fn selection_energy(field: TargetContextField) -> Effect {
    Effect::DynamicEnergy {
        target: Target::ContextTarget,
        amount: Expression::TargetContext { field },
    }
}

fn attempt(target: Target, options: ModifierOptions) -> Effect {
    Effect::ApplyModifier {
        id: "cw/status/mark".into(),
        stacks: Expression::Constant { value: 1. },
        target,
        options: Box::new(options),
    }
}

/// 禁选使追加伤害失去落点，逐笔回能仍沿用原生成功回调的选人序号。
#[test]
fn review_impact_matches_native_status_response() {
    for target in [
        Target::AllEnemies,
        Target::EnemyLowestHp,
        Target::AbilityTarget,
    ] {
        for wrapped in [false, true] {
            let mut s = scene();
            s.waves[0].push(unit(UnitId(2), 1.));
            let _ = mark(&mut s);
            let steps = vec![
                restrict_turn(
                    &mut s,
                    "hide",
                    Permission::Target,
                    Target::ContextTarget,
                    None,
                ),
                damage(10., Target::ContextTarget),
                selection_energy(TargetContextField::TargetIndex),
            ];
            let op = if wrapped {
                Effect::WithResult {
                    effect: Box::new(attempt(target, ModifierOptions::default())),
                    on_each: steps,
                    on_complete: vec![],
                }
            } else {
                attempt(
                    target,
                    ModifierOptions {
                        on_success: steps,
                        ..Default::default()
                    },
                )
            };
            s.allies[0].actions = vec![action("mark", vec![op])];
            let r = simulate(&s, 6).unwrap();
            let values = [1, 2].map(|id| {
                let u = state(&r, UnitId(id));
                (u.hp, u.energy)
            });
            let second = if target == Target::AllEnemies { 2. } else { 0. };
            assert_eq!(
                values,
                [(1000., 1.), (1000., second)],
                "{target:?} wrapped={wrapped}"
            );
        }
    }
}

/// 外层第二名再次被单选时使用内层序号，显式引用时沿用外层序号和名单长度。
#[test]
fn failed_status_and_dispel_keep_their_selection() {
    for target in [
        Target::ContextTarget,
        Target::AllEnemies,
        Target::EnemyLowestHp,
    ] {
        for dispel in [false, true] {
            let mut s = scene();
            s.waves[0].push(unit(UnitId(2), 1.));
            s.waves[0][1].initial_hp = 500.;
            let first = mark(&mut s);
            let effect = if dispel {
                Effect::DispelLatest {
                    kind: StatusKind::Buff,
                    target,
                }
            } else {
                attempt(
                    target,
                    ModifierOptions {
                        chance: Some(Chance::Fixed(Expression::Constant { value: 0. })),
                        ..Default::default()
                    },
                )
            };
            let op = Effect::WithTargets {
                selection: TargetSelection::new(TargetSide::Opposing),
                effects: vec![Effect::WithResult {
                    effect: Box::new(effect),
                    on_each: vec![
                        selection_energy(TargetContextField::TargetIndex),
                        selection_energy(TargetContextField::SelectionCount),
                    ],
                    on_complete: vec![],
                }],
            };
            s.allies[0].actions = vec![action("check", vec![first, op])];
            let r = simulate(&s, 6).unwrap();
            let expected = match target {
                Target::ContextTarget => [3., 4.],
                Target::AllEnemies => [6., 8.],
                Target::EnemyLowestHp => [0., 4.],
                _ => unreachable!(),
            };
            for (id, energy) in [UnitId(1), UnitId(2)].into_iter().zip(expected) {
                close(state(&r, id).energy, energy);
            }
        }
    }
}
