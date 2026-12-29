//! 4.8 合成场景。死亡记录随本次回调生效，复活和新实例各自重新判定。
use super::*;

const MARK: &str = "cw/status/mark";

fn mark(s: &mut Scenario, target: Target) -> Effect {
    timed_status(s, "mark", StatusKind::Debuff, 3, &[], None, target).unwrap()
}

fn clear() -> Effect {
    Effect::RemoveModifier {
        id: MARK.into(),
        from_any_source: true,
        target: Target::DefeatedSelf,
    }
}

fn had(target: Target, source: Option<Target>) -> Condition {
    Condition::HadModifierBeforeDeath {
        id: MARK.into(),
        target,
        source,
    }
}

fn on(condition: Condition, effect: Effect) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![effect],
        else_effects: vec![],
    }
}

#[test]
fn removal_keeps_the_lethal_event_but_does_not_inherit_its_record() {
    use BattleEvent::*;
    use Target::*;
    let (hero, foe) = (UnitId(0), UnitId(1));
    for cleanup in [Death, DeathRattle] {
        let mut s = scenario(vec![unit(hero, 100.)], vec![vec![unit(foe, 1.)]]);
        let apply = mark(&mut s, AbilityTarget);
        s.allies[0].actions = vec![action("finish", vec![apply, damage(1000., AbilityTarget)])];
        s.mechanics
            .register_trigger(hook(foe, cleanup, vec![clear()]));
        let live = Condition::HasModifier {
            id: MARK.into(),
            target: EventTarget,
        };
        let history = had(EventTarget, Some(EventSource));
        for (event, amount) in [(Death, 1.), (EnemyDefeated, 2.), (Kill, 4.)] {
            s.mechanics.register_trigger(hook(
                hero,
                event,
                vec![
                    on(history.clone(), reward(amount)),
                    on(live.clone(), reward(20.)),
                    on(had(EventTarget, Some(EventTarget)), reward(20.)),
                    on(had(SelfUnit, None), reward(20.)),
                ],
            ));
        }
        s.mechanics.register_trigger(hook(
            hero,
            ModifierRemoved,
            vec![
                on(Condition::RemovedModifier { id: MARK.into() }, reward(8.)),
                on(had(EventTarget, None), reward(20.)),
            ],
        ));
        s.mechanics.register_trigger(hook(
            hero,
            ActionEnd,
            vec![on(had(EventTarget, None), reward(20.))],
        ));
        s.mechanics.register_trigger(hook(
            foe,
            DeathRattle,
            vec![on(
                Condition::All {
                    conditions: vec![
                        had(SelfUnit, None),
                        history,
                        Condition::Not {
                            condition: Box::new(live),
                        },
                        // 亡语清空动作主目标，未绑定的来源不能当作任意来源。
                        Condition::Not {
                            condition: Box::new(had(EventTarget, Some(AbilityTarget))),
                        },
                    ],
                },
                Effect::SetDynamicValue {
                    key: "loss".into(),
                    target: EventTarget,
                    value: Expression::Event {
                        field: EventValue::HpLoss,
                    },
                },
            )],
        ));
        let result = simulate(&s, 7).unwrap();
        close(state(&result, hero).energy, 1. + 2. + 4. + 8.);
        let dead = state(&result, foe);
        assert!(dead.modifiers.is_empty());
        close(dead.dynamic_values[&"loss".into()], 1000.);
    }
}

#[test]
fn nested_death_restores_the_outer_mark_source_and_damage() {
    use Target::*;
    let (hero, first, second) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(hero, 100.)],
        vec![vec![unit(first, 1.), unit(second, 1.)]],
    );
    s.waves[0][0].initial_hp = 300.;
    let apply = mark(&mut s, EnemyLowestHp);
    s.allies[0].actions = vec![action("strike", vec![apply, damage(300., EnemyLowestHp)])];
    s.mechanics.register_trigger(hook(
        second,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: MARK.into(),
            target: SelfUnit,
            stacks: Expression::Constant { value: 1. },
        }],
    ));
    for (victim, source, key) in [
        (first, EventSource, "outer"),
        (second, EventTarget, "inner"),
    ] {
        let mut effects = vec![];
        if victim == first {
            effects.push(damage(1000., AllEnemies));
        }
        effects.push(on(
            had(EventTarget, Some(source)),
            record(key, EventValue::HpLoss),
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(victim.into()),
            ..hook(hero, BattleEvent::Death, effects)
        });
    }
    let result = simulate(&s, 7).unwrap();
    let values = &state(&result, hero).dynamic_values;
    close(values[&"inner".into()], 1000.);
    close(values[&"outer".into()], 300.);
}

#[test]
fn phase_change_and_revival_leave_no_record_for_the_next_life() {
    use BattleEvent::*;
    let (hero, foe) = (UnitId(0), UnitId(1));
    let mut s = scenario(vec![unit(hero, 100.)], vec![vec![unit(foe, 1.)]]);
    s.mechanics.enemy_phases.insert(
        foe,
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            clear_modifiers: true,
            actions: None,
        }],
    );
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    let apply = mark(&mut s, Target::AbilityTarget);
    let hit = damage(1000., Target::AbilityTarget);
    s.allies[0].actions = vec![action("twice", vec![apply, hit.clone(), hit])];
    s.mechanics
        .register_trigger(hook(foe, Death, vec![clear()]));
    for (event, amount) in [
        (EnemyPhaseChanged, 1.),
        (Death, 2.),
        (Revive, 4.),
        (Kill, 8.),
    ] {
        s.mechanics.register_trigger(hook(
            hero,
            event,
            vec![
                reward(amount),
                on(
                    had(Target::EventTarget, None),
                    reward(if event == Death { 16. } else { 32. }),
                ),
            ],
        ));
    }
    let result = simulate(&s, 7).unwrap();
    assert_eq!(result.actions, 2);
    close(state(&result, hero).energy, 1. + 2. * 2. + 4. + 8. + 16.);
}

#[test]
fn replacement_in_the_same_slot_has_its_own_binding() {
    use Target::*;
    let (hero, owner, child) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(hero, 100.)],
        vec![vec![unit(owner, 1.), unit(child, 1.)]],
    );
    s.mechanics.enemy_reserves.insert(child, owner);
    s.waves[0][1].initial_hp = 100.;
    s.max_actions = 1;
    s.mechanics.register_trigger(hook(
        owner,
        BattleEvent::BattleStart,
        vec![Effect::SummonEnemy {
            nearest_end: false,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    ));
    let apply = mark(&mut s, EnemyLowestHp);
    s.allies[0].actions = vec![action("strike", vec![apply, damage(100., EnemyLowestHp)])];
    s.mechanics.register_trigger(Trigger {
        subject: Some(child.into()),
        ..hook(
            owner,
            BattleEvent::EnemyDefeated,
            vec![Effect::SummonEnemyWith {
                reserve: Some(0),
                position: EnemyPlacement::Vacated,
                inherit: EnemyInheritance::default(),
                delay_ratio: 1.,
                on_created: vec![
                    on(had(ContextTarget, None), reward(10.)),
                    on(had(EventTarget, None), reward(1.)),
                ],
            }],
        )
    });
    let result = simulate(&s, 7).unwrap();
    assert!(!state(&result, child).alive);
    assert!(state(&result, UnitId(3)).alive);
    close(state(&result, owner).energy, 1.);
}
