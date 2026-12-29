//! 4.8 合成场景。计数按当前场上实例读取，身份比较跟随原绑定。
use super::*;
use crate::common::{restrict_turn, war_buff};
use UnitLifeState::*;

fn field(field: FieldValue) -> X {
    X::Field { field }
}

fn life(target: Target, state: UnitLifeState) -> Condition {
    Condition::TargetLife { target, state }
}

fn different_instances(left: Target, right: Target) -> Condition {
    Condition::Compare {
        left: X::Instance { target: left },
        comparison: Comparison::NotEqual,
        right: X::Instance { target: right },
    }
}

fn save(key: &str, target: Target, value: X) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target,
        value,
    }
}

fn reward(condition: Condition, amount: f64) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![Effect::Energy {
            target: Target::SelfUnit,
            amount,
        }],
        else_effects: vec![],
    }
}

#[test]
fn wave_counts_change_before_entry_and_stay_fixed_through_the_clearing_action() {
    let hero = UnitId(0);
    let current = field(FieldValue::CurrentWave);
    let total = field(FieldValue::TotalWaves);
    for queued in [false, true] {
        let (first, next) = (unit(UnitId(1), 1.), unit(UnitId(2), 1.));
        let waves = if queued {
            vec![vec![first, next]]
        } else {
            vec![vec![first], vec![next]]
        };
        let mut s = scenario(vec![unit(hero, 100.)], waves);
        s.mechanics.queue_capacity = queued.then_some(1);
        s.mechanics.triggers.extend([
            Trigger::new(
                hero,
                BattleEvent::EnemyEntered,
                vec![
                    save("entry", Target::EventTarget, current.clone()),
                    save("total", Target::EventTarget, total.clone()),
                ],
            ),
            Trigger::new(
                hero,
                BattleEvent::WaveStart,
                vec![Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: current.clone(),
                }],
            ),
            Trigger::new(
                hero,
                BattleEvent::ActionEnd,
                vec![save("end", Target::EventTarget, current.clone())],
            ),
        ]);
        s.allies[0].actions[0].effects = vec![
            damage(1000., Target::AbilityTarget),
            reward(
                Condition::Compare {
                    left: current.clone(),
                    comparison: Comparison::Equal,
                    right: total.clone(),
                },
                10.,
            ),
        ];
        let result = simulate(&s, 7).unwrap();
        let last = if queued { 1. } else { 2. };
        for (enemy, wave) in [(UnitId(1), 1.), (UnitId(2), last)] {
            let values = &state(&result, enemy).dynamic_values;
            close(values[&"entry".into()], wave);
            close(values[&"end".into()], wave);
            close(values[&"total".into()], last);
        }
        // 补位时两次攻击都在唯一的一波内，换波时仅第二次满足末波条件。
        close(state(&result, hero).energy, if queued { 21. } else { 13. });
    }
}

#[test]
fn empty_filter_checks_both_marks_on_the_unselectable_summoned_enemy() {
    let (hero, caller, child) = (UnitId(0), UnitId(1), UnitId(2));
    for mark in ["first", "second", "unrelated"] {
        let mut s = scenario(
            vec![unit(hero, 100.)],
            vec![vec![unit(caller, 1.), unit(child, 1.)]],
        );
        s.max_actions = 1;
        s.mechanics.enemy_reserves.insert(child, caller);
        let hidden = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
        let status = war_buff(&mut s, mark, &[]);
        s.mechanics.triggers.extend([
            Trigger::new(
                caller,
                BattleEvent::BattleStart,
                vec![Effect::SummonEnemy {
                    nearest_end: false,
                    inherit_hp: false,
                    delay_ratio: 1.,
                }],
            ),
            Trigger {
                subject: Some(child.into()),
                ..Trigger::new(child, BattleEvent::EnemyEntered, vec![status, hidden])
            },
        ]);
        let marked = |target| Condition::Any {
            conditions: ["first", "second"]
                .map(|id| Condition::HasModifier {
                    id: id.into(),
                    target,
                })
                .into(),
        };
        let check = |area, key: &str| Effect::WithFilteredTargets {
            selection: TargetSelection {
                area,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            condition: marked(Target::ContextTarget),
            effects: vec![save(key, Target::SelfUnit, constant(1.))],
            empty_effects: vec![save(key, Target::SelfUnit, constant(0.))],
        };
        s.allies[0].actions[0].effects = vec![
            check(TargetArea::All, "visible"),
            check(TargetArea::AllIncludingUnselectable, "including_hidden"),
            // 候选是全部存活敌人时，零匹配可直接用条件树判断。
            reward(
                Condition::Not {
                    condition: marked(Target::EnemyAuraRecipients).into(),
                },
                1.,
            ),
        ];
        let result = simulate(&s, 7).unwrap();
        let values = &state(&result, hero).dynamic_values;
        close(values[&"visible".into()], 0.);
        close(state(&result, hero).energy, f64::from(mark == "unrelated"));
        close(
            values[&"including_hidden".into()],
            f64::from(mark != "unrelated"),
        );
    }
}

#[test]
fn living_characters_follow_death_and_revival_while_the_event_keeps_its_identity() {
    let (observer, other, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut ally = unit(other, 1.);
    ally.initial_hp = 5.;
    ally.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let mut attacker = unit(enemy, 100.);
    attacker.actions[0].effects = vec![damage(10., Target::AllEnemies)];
    let mut s = scenario(vec![unit(observer, 1.), ally], vec![vec![attacker]]);
    s.max_actions = 1;
    let event_target = Target::EventTarget;
    // 先检查事件绑定，缺失时短路。死亡通知仍能使用已归零的实例编号。
    let different = Condition::All {
        conditions: vec![
            Condition::Any {
                conditions: [Alive, PendingDeath, Down]
                    .map(|state| life(event_target, state))
                    .into(),
            },
            different_instances(event_target, Target::SelfUnit),
        ],
    };
    for (event, key) in [
        (BattleEvent::BattleStart, "missing"),
        (BattleEvent::Death, "down"),
        (BattleEvent::Revive, "back"),
    ] {
        let record = Effect::Conditional {
            condition: different.clone(),
            then_effects: vec![save(
                key,
                Target::SelfUnit,
                field(FieldValue::LivingCharacters),
            )],
            else_effects: vec![],
        };
        for owner in [observer, other] {
            s.mechanics
                .triggers
                .push(Trigger::new(owner, event, vec![record.clone()]));
        }
    }
    let result = simulate(&s, 7).unwrap();
    let seen = &state(&result, observer).dynamic_values;
    assert!(!seen.contains_key(&"missing".into()));
    close(seen[&"down".into()], 1.);
    close(seen[&"back".into()], 2.);
    assert!(!state(&result, other)
        .dynamic_values
        .contains_key(&"back".into()));
}

#[test]
fn recalled_sprite_keeps_its_exit_binding_when_a_new_instance_takes_the_slot() {
    let (hero, ally, enemy, sprite) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    let mut s = scenario(
        vec![unit(hero, 100.), unit(ally, 1.)],
        vec![vec![unit(enemy, 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.memosprites.push(Memosprite {
        owner: hero,
        unit: unit(sprite, 1.),
        position: BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "axis".into(),
        owner: hero,
        speed: 1.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("assist", vec![])
        },
    });
    let event = Target::EventTarget;
    let owned = Target::OwnedMemosprite;
    let summon = Effect::SummonMemosprite { id: sprite };
    let characters = field(FieldValue::LivingCharacters);
    s.mechanics.triggers.extend([
        Trigger::new(
            hero,
            BattleEvent::MemospriteEnter,
            vec![reward(
                Condition::SameUnit {
                    left: owned,
                    right: event,
                },
                1.,
            )],
        ),
        Trigger::new(
            hero,
            BattleEvent::MemospriteExit,
            vec![
                reward(life(owned, Departed), 50.),
                summon.clone(),
                reward(
                    Condition::All {
                        conditions: vec![
                            life(event, Departed),
                            life(owned, Alive),
                            different_instances(event, owned),
                        ],
                    },
                    10.,
                ),
            ],
        ),
    ]);
    s.allies[0].actions[0].effects = vec![
        summon,
        Effect::DismissMemosprite { id: sprite },
        save("roster", Target::SelfUnit, characters.clone()),
        save(
            "team",
            Target::SelfUnit,
            X::TeamCount {
                summons_only: false,
            },
        ),
        save(
            "summons",
            Target::SelfUnit,
            X::TeamCount { summons_only: true },
        ),
        save("seen_by_enemy", Target::AllEnemies, characters),
    ];
    let result = simulate(&s, 7).unwrap();
    let owner = state(&result, hero);
    close(owner.energy, 12.);
    close(owner.dynamic_values[&"roster".into()], 2.);
    close(owner.dynamic_values[&"team".into()], 3.);
    close(owner.dynamic_values[&"summons".into()], 2.);
    close(
        state(&result, enemy).dynamic_values[&"seen_by_enemy".into()],
        2.,
    );
}

#[test]
fn shared_part_follows_its_pool_through_pending_death_and_revival() {
    let (hero, caller, part) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(hero, 100.)],
        vec![vec![unit(caller, 1.), unit(part, 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.enemy_reserves.insert(part, caller);
    s.mechanics.shared_hp_reserves.insert(part);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let target = Target::ContextTarget;
    s.mechanics.triggers.extend([
        Trigger::new(
            caller,
            BattleEvent::BattleStart,
            vec![Effect::SummonEnemyAt {
                reserve: 0,
                position: EnemyPlacement::BeforeCaster,
                inherit_hp: false,
                delay_ratio: 1.,
            }],
        ),
        Trigger::new(
            hero,
            BattleEvent::Death,
            vec![reward(life(Target::EventTarget, Down), 4.)],
        ),
    ]);
    s.allies[0].actions[0].effects = vec![Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot: 0,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![
            Effect::DeferDeathSettlement {
                effects: vec![
                    damage(1000., target),
                    reward(life(target, PendingDeath), 1.),
                    reward(
                        Condition::SameUnit {
                            left: target,
                            right: target,
                        },
                        16.,
                    ),
                    reward(life(target, Departed), 32.),
                ],
            },
            reward(life(target, Alive), 2.),
        ],
    }];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, hero).energy, 7.);
    close(state(&result, part).hp, 500.);
}
