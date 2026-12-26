//! 天谴歌队入场战歌的调度反例。把执行顺序按十进制逐位记入 order。
use crate::common::{action, scenario, state, unit};
use battle_core::{engine::simulate, expression::Expression as E, model::*};
fn order(cry: InsertAbilityPriority, reverse: bool) -> u32 {
    let id = UnitId(1);
    let mut s = scenario(vec![unit(UnitId(0), 1.)], vec![vec![unit(id, 1.)]]);
    s.max_av = 1.;
    let record = |value| Effect::SetDynamicValue {
        key: "order".into(),
        value,
        target: Target::SelfUnit,
    };
    let mut queue = vec![record(E::Constant { value: 0. })];
    let mut jobs = [
        ("heal", InsertAbilityPriority::HealAlly, 1.),
        ("cry", cry, 2.),
        ("change", InsertAbilityPriority::EnemyChangeState, 3.),
    ];
    if reverse {
        jobs.reverse();
    }
    for (key, tier, value) in jobs {
        let next = E::Add {
            left: E::Multiply {
                left: E::Variable {
                    key: "order".into(),
                }
                .into(),
                right: E::Constant { value: 10. }.into(),
            }
            .into(),
            right: E::Constant { value }.into(),
        };
        s.waves[0][0].actions.push(Action {
            kind: ActionKind::InsertEffects,
            ..action(key, vec![record(next)])
        });
        s.mechanics.set_insert_ability_priority(id, key, tier);
        queue.push(Effect::request_insert_effects(key));
    }
    s.mechanics
        .register_trigger(Trigger::new(id, BattleEvent::BattleStart, queue));
    let r = simulate(&s, 0).unwrap();
    state(&r, id).dynamic_values[&"order".into()] as u32
}
#[test]
fn battle_cry_runs_between_healing_and_phase_change() {
    for reverse in [false, true] {
        assert_eq!(order(InsertAbilityPriority::EnemyBattleCry, reverse), 123);
    }
}
#[test]
fn break_aborts_battle_cry_before_and_after_start() {
    for interrupt in [
        BattleEvent::InsertEffectsQueued,
        BattleEvent::InsertEffectsStart,
    ] {
        let id = UnitId(1);
        let mut enemy = unit(id, 10.);
        enemy.stats.toughness_broken = false;
        enemy.actions.push(Action {
            kind: ActionKind::InsertEffects,
            ..action(
                "cry",
                vec![Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                }],
            )
        });
        let mut s = scenario(vec![unit(UnitId(0), 10.)], vec![vec![enemy]]);
        s.max_av = 1.;
        s.mechanics.toughness.insert(id, 10.);
        s.mechanics.max_toughness.insert(id, 10.);
        s.mechanics.register_trigger(Trigger::new(
            id,
            BattleEvent::BattleStart,
            vec![Effect::request_insert_effects("cry")],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(id.into()),
            ..Trigger::new(
                UnitId(0),
                interrupt,
                vec![Effect::Toughness {
                    amount: 10.,
                    target: Target::AllEnemies,
                }],
            )
        });
        s.mechanics
            .set_insert_ability_priority(id, "cry", InsertAbilityPriority::EnemyBattleCry)
            .condition = Some(Condition::Not {
            condition: Box::new(Condition::ToughnessBroken {
                target: Target::SelfUnit,
            }),
        });
        s.mechanics.register_trigger(Trigger {
            subject: Some(id.into()),
            ..Trigger::new(
                id,
                BattleEvent::InsertEffectsAbort,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            )
        });
        let r = simulate(&s, 1).unwrap();
        assert_eq!(state(&r, id).toughness, 0.);
        assert_eq!(state(&r, id).energy, 1.);
    }
}

#[test]
fn enemy_self_buff_follows_phase_changes() {
    for reverse in [false, true] {
        assert_eq!(order(InsertAbilityPriority::EnemyBuffSelf, reverse), 132);
    }
    assert_eq!(InsertAbilityPriority::EnemyBuffSelf as u32, 185);
}
