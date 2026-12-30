//! 跨领域验证直接操作、逐笔回调与完成分支的作用域。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};
use OutcomeField::*;

const HERO: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);

fn scene(effect: Effect) -> Scenario {
    let mut s = scenario(
        vec![unit(HERO, 100.), unit(ALLY, 10.)],
        vec![vec![unit(FOE, 20.)]],
    );
    s.allies[0].actions = vec![action("basic", vec![effect])];
    s.max_actions = 1;
    s
}

fn save(key: &str, target: Target, field: OutcomeField) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target,
        value: field.read(),
    }
}

fn energy(target: Target, amount: Expression, on_result: Vec<Effect>) -> Effect {
    Effect::ChangeResource {
        resource: Resource::Target {
            target,
            kind: UnitResource::Energy,
        },
        operation: ResourceOperation::Add,
        amount,
        on_result,
    }
}

fn wrap(effect: Effect, on_each: Vec<Effect>, on_complete: Vec<Effect>) -> Effect {
    Effect::WithResult {
        effect: Box::new(effect),
        on_each,
        on_complete,
    }
}

fn value(result: &BattleResult, unit: UnitId, key: &str) -> f64 {
    state(result, unit).dynamic_values[&key.into()]
}

#[test]
fn nested_resource_reads_outer_shield_and_restores_each_target() {
    let shield = Effect::Shield {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 10.,
        max_total: 100.,
        duration_turns: 3,
        target: Target::AllAllies,
    };
    let inner = wrap(
        energy(Target::ContextTarget, Actual.read(), vec![]),
        vec![save("credited", Target::ContextTarget, Actual)],
        vec![save("inner", Target::ContextTarget, TotalOverflow)],
    );
    let mut s = scene(wrap(
        shield,
        vec![
            inner,
            save("restored", Target::ContextTarget, Actual),
            save("batch", Target::ContextTarget, TotalRequested),
        ],
        vec![save("count", Target::SelfUnit, Count)],
    ));
    s.allies[0].initial_energy = 99.;
    s.allies[1].initial_energy = 96.;
    let r = simulate(&s, 1).unwrap();
    for (id, amount) in [(HERO, 1.), (ALLY, 4.)] {
        assert_eq!(value(&r, id, "credited"), amount);
        assert_eq!(value(&r, id, "inner"), 10. - amount);
        assert_eq!(value(&r, id, "restored"), 10.);
        assert_eq!(value(&r, id, "batch"), 20.);
    }
    assert_eq!(value(&r, HERO, "count"), 2.);
}

#[test]
fn listener_and_inline_resource_callback_stay_out_of_direct_batch() {
    let add = |value| energy(Target::SelfUnit, Expression::Constant { value }, vec![]);
    let direct = energy(
        Target::AllAllies,
        Expression::Constant { value: 3. },
        vec![add(5.)],
    );
    let mut s = scene(wrap(
        direct,
        vec![save("sum", Target::ContextTarget, TotalActual)],
        vec![save(
            "applied",
            Target::SelfUnit,
            StatusCount {
                status: EffectStatus::Applied,
            },
        )],
    ));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(HERO, BattleEvent::EnergyChanged, vec![add(7.)])
    });
    let r = simulate(&s, 1).unwrap();
    assert_eq!(value(&r, HERO, "sum"), 6.);
    assert_eq!(value(&r, ALLY, "sum"), 6.);
    assert_eq!(value(&r, HERO, "applied"), 2.);
    assert_eq!(state(&r, HERO).energy, 20.);
}

#[test]
fn revived_recipient_cannot_take_over_a_recorded_life() {
    let mut s = scene(wrap(
        damage(100000., Target::AllEnemies),
        vec![
            save("original", Target::ContextTarget, Actual),
            save("seen", Target::SelfUnit, Count),
        ],
        vec![],
    ));
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::ActionTargetResolved,
        vec![Effect::SetDynamicValue {
            key: "resolved".into(),
            target: Target::SelfUnit,
            value: Expression::Constant { value: 1. },
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    assert_eq!(value(&r, HERO, "seen"), 1.);
    assert_eq!(value(&r, HERO, "resolved"), 1.);
    assert!(!state(&r, FOE)
        .dynamic_values
        .contains_key(&"original".into()));
}

#[test]
fn wrapped_damage_keeps_one_attack_and_one_pair_of_script_events() {
    let mark = |amount| Effect::Energy {
        target: Target::SelfUnit,
        amount,
    };
    let observe = |key: &str| Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value: Resource::Target {
            target: Target::SelfUnit,
            kind: UnitResource::Energy,
        }
        .read(ResourceField::Amount),
    };
    for wrapped in [false, true] {
        let hit = damage(10., Target::AllEnemies);
        let start = hit.on_start();
        let operation = if wrapped {
            wrap(
                hit,
                vec![observe("each"), mark(2.)],
                vec![observe("complete"), mark(4.)],
            )
        } else {
            hit
        };
        assert_eq!(operation.lifecycle_name(), EffectKind::Damage.name());
        let end = operation.on_end();
        let mut s = scene(operation);
        s.mechanics
            .register_trigger(Trigger::new(HERO, start, vec![mark(1.)]));
        s.mechanics
            .register_trigger(Trigger::new(HERO, end, vec![observe("end"), mark(10.)]));
        s.mechanics
            .register_trigger(Trigger::new(ALLY, BattleEvent::AttackStart, vec![mark(1.)]));
        let r = simulate(&s, 1).unwrap();
        assert_eq!(state(&r, ALLY).energy, 1.);
        assert_eq!(state(&r, HERO).energy, if wrapped { 17. } else { 11. });
        assert_eq!(value(&r, HERO, "end"), if wrapped { 7. } else { 1. });
        if wrapped {
            assert_eq!(value(&r, HERO, "each"), 1.);
            assert_eq!(value(&r, HERO, "complete"), 3.);
        }
    }
}

#[test]
fn later_steps_recheck_the_life_after_a_nested_hit() {
    let mut s = scene(wrap(
        damage(10., Target::AbilityTarget),
        vec![
            save("before", Target::ContextTarget, Count),
            damage(100000., Target::ContextTarget),
            save("after", Target::ContextTarget, Count),
            save("still_readable", Target::SelfUnit, Count),
        ],
        vec![],
    ));
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let r = simulate(&s, 1).unwrap();
    assert_eq!(value(&r, FOE, "before"), 1.);
    assert!(!state(&r, FOE).dynamic_values.contains_key(&"after".into()));
    assert_eq!(value(&r, HERO, "still_readable"), 1.);
}

#[test]
fn direct_receipts_retain_enemy_permissions_and_positions() {
    use battle_core::expression::TargetContextField;
    let target = Target::AllEnemies;
    let scale = Scale::Attack;
    for (effect, expected_hp) in [
        (
            Effect::Heal {
                scale,
                ratio: 0.,
                flat: 1.,
                target,
            },
            1000.,
        ),
        (
            Effect::Shield {
                scale,
                ratio: 0.,
                flat: 1.,
                max_total: 1.,
                duration_turns: 1,
                target,
            },
            1000.,
        ),
        (
            energy(target, Expression::Constant { value: 0. }, vec![]),
            1000.,
        ),
        (damage(2., target), 998.),
    ] {
        let mut s = scene(effect.clone());
        let second = UnitId(3);
        s.waves[0].push(unit(second, 1.));
        let hide = restrict_turn(
            &mut s,
            "after_selection",
            Permission::Target,
            Target::ContextTarget,
            None,
        );
        let size = Effect::SetDynamicValue {
            key: "size".into(),
            target: Target::ContextTarget,
            value: Expression::TargetContext {
                field: TargetContextField::SelectionCount,
            },
        };
        let index = Effect::DynamicEnergy {
            target: Target::ContextTarget,
            amount: Expression::TargetContext {
                field: TargetContextField::TargetIndex,
            },
        };
        s.allies[0].actions = vec![action(
            "basic",
            vec![wrap(
                effect.clone(),
                vec![hide, damage(10., Target::ContextTarget), index, size],
                vec![],
            )],
        )];
        let r = simulate(&s, 6).unwrap();
        assert_eq!([FOE, second].map(|id| value(&r, id, "size")), [2., 2.]);
        assert_eq!(
            [FOE, second].map(|id| {
                let u = state(&r, id);
                (u.hp, u.energy)
            }),
            [(expected_hp, 1.), (expected_hp, 2.)],
            "{effect:?}"
        );
    }
}

fn status_hit_scene(operation: Effect, event: BattleEvent) -> Scenario {
    use battle_core::modifiers::{ModifierDefinition, StackMode};
    let mut s = scene(Effect::Energy {
        target: Target::SelfUnit,
        amount: 0.,
    });
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.mechanics.modifier_definitions.insert(
        "probe".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "probe".into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1. },
        }],
    ));
    s.mechanics.modifier_triggers.insert(
        "probe".into(),
        vec![ModifierTrigger {
            event: BattleEvent::TurnStart,
            effects: vec![
                operation,
                Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 40.,
                },
            ],
        }],
    );
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(FOE, event, vec![damage(1500., Target::AllEnemies)])
    });
    s
}

#[test]
fn committed_hit_resumes_status_after_source_revival() {
    let mark = |amount| Effect::Energy {
        target: Target::SelfUnit,
        amount,
    };
    let current = |amount| Effect::Conditional {
        condition: Condition::OutcomeSourceCurrent,
        then_effects: vec![mark(amount)],
        else_effects: vec![],
    };
    for (event, opt_in, expected) in [
        (BattleEvent::Hit, false, 0.),
        (BattleEvent::BeforeDamage, true, 0.),
        (BattleEvent::DamageResolved, true, 0.),
        (BattleEvent::Hit, true, 7.),
    ] {
        let hit = damage(10., Target::AllEnemies);
        let inner = wrap(
            energy(Target::SelfUnit, Expression::Constant { value: 1. }, vec![]),
            vec![current(2.)],
            vec![],
        );
        let on_each = vec![
            inner,
            current(8.),
            save("hit", Target::ContextTarget, Actual),
        ];
        let on_complete = vec![
            mark(4.),
            current(16.),
            save("total", Target::SelfUnit, Count),
        ];
        let operation = if opt_in {
            Effect::WithCommittedHit {
                effect: Box::new(hit),
                on_each,
                on_complete,
            }
        } else {
            wrap(hit, on_each, on_complete)
        };
        let s = status_hit_scene(operation, event);
        let r = simulate(&s, 7).unwrap();
        let hero = state(&r, HERO);
        assert_eq!(hero.hp, 500., "{event:?}");
        assert_eq!(hero.energy, expected, "{event:?}, opt_in={opt_in}");
        if expected > 0. {
            assert_eq!(value(&r, HERO, "total"), 1.);
            assert_eq!(value(&r, FOE, "hit"), 10.);
        }
    }
}

#[test]
fn nested_committed_hit_skips_interrupted_entries_and_replaced_recipients() {
    let mark = |amount| Effect::Energy {
        target: Target::SelfUnit,
        amount,
    };
    let hit = Effect::WithCommittedHit {
        effect: Box::new(damage(1200., Target::AllEnemies)),
        on_each: vec![mark(1.), save("old", Target::ContextTarget, Actual)],
        on_complete: vec![
            save("batch", Target::SelfUnit, Count),
            save("applied", Target::SelfUnit, SuccessCount),
        ],
    };
    let outer = wrap(
        energy(Target::SelfUnit, Expression::Constant { value: 0. }, vec![]),
        vec![hit, mark(2.)],
        vec![mark(4.)],
    );
    let mut s = status_hit_scene(outer, BattleEvent::Hit);
    let second = UnitId(3);
    s.waves[0].push(unit(second, 1.));
    for enemy in &mut s.waves[0] {
        enemy.revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
    }
    // 首人扣血前复活，次人扣血后复活。次人的 Hit 触发反击，令原状态来源也复活。
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(HERO.into()),
        ..Trigger::new(
            FOE,
            BattleEvent::BeforeFirstHit,
            vec![Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 1. },
                minimum_hp: 0.,
                target: Target::EventTarget,
            }],
        )
    });
    let r = simulate(&s, 7).unwrap();
    assert_eq!(state(&r, HERO).hp, 500.);
    assert_eq!(state(&r, HERO).energy, 1.);
    assert_eq!(value(&r, HERO, "batch"), 2.);
    assert_eq!(value(&r, HERO, "applied"), 1.);
    for id in [FOE, second] {
        assert_eq!(state(&r, id).hp, 500.);
        assert!(!state(&r, id).dynamic_values.contains_key(&"old".into()));
    }
}
