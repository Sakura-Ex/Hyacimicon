use crate::common;
use battle_core::{
    decision::*,
    diagnostics::{simulate, simulate_with_policy, ScenarioFile},
    engine::simulate as simulate_in_memory,
    model::*,
};
use common::*;

fn hook(owner: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}
fn run(s: Scenario) -> BattleResult {
    simulate(&s, 7, true).unwrap()
}
fn request(kind: RequestKind, name: Option<&str>) -> Effect {
    Effect::Request {
        kind,
        action: name.map(str::to_owned),
        target: Target::SelfUnit,
    }
}

#[test]
fn listener_priority_is_local_to_the_event_and_stable_within_a_tier() {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 1.;
    let gain = |amount| {
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
        )
    };
    // 按实际增减量核对同级次序、普通监听和显式零优先级，以及下一事件的边界。
    s.mechanics.register_trigger_at(80, gain(-10.));
    s.mechanics.register_trigger(gain(120.));
    s.mechanics.register_trigger_at(-50, gain(60.));
    s.mechanics.register_trigger_at(-50, gain(-90.));
    s.mechanics.register_trigger_at(0, gain(-80.));
    s.mechanics.register_trigger_at(
        -100,
        hook(
            UnitId(0),
            BattleEvent::WaveStart,
            vec![Effect::Energy {
                amount: 5.,
                target: Target::SelfUnit,
            }],
        ),
    );
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let r = run(file.battle);
    close(state(&r, UnitId(0)).energy, 15.);
    assert_eq!(
        r.events
            .iter()
            .filter(|e| e.kind == "energy")
            .map(|e| e.amount.unwrap())
            .collect::<Vec<_>>(),
        [60., -60., 100., -80., -10., 5.]
    );
}

#[test]
fn insert_effects_recheck_control_but_ignore_a_plain_follow_up_restriction() {
    use battle_core::modifiers::Property;
    for (status, permission, expected) in [
        (StatusKind::Control, Permission::FollowUp, 0.),
        (StatusKind::Debuff, Permission::Action, 0.),
        (StatusKind::Debuff, Permission::FollowUp, 10.),
    ] {
        let mut a = unit(UnitId(0), 100.);
        a.actions.push(Action {
            kind: ActionKind::InsertEffects,
            ..action(
                "aid",
                vec![Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                }],
            )
        });
        let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_av = 1.;
        let lock = timed_status(
            &mut s,
            "hold",
            status,
            1,
            &[Property::Restrict(permission)],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![request(RequestKind::InsertEffects, Some("aid")), lock],
        ));
        let r = run(s);
        close(state(&r, UnitId(0)).energy, expected);
        assert_eq!(r.actions, 0);
    }
}

#[test]
fn pure_effect_request_rejects_a_costless_follow_up() {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("follow", vec![])
    });
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.mechanics.register_trigger(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::request_insert_effects("follow")],
    ));
    assert!(simulate_in_memory(&s, 42)
        .unwrap_err()
        .contains("unique costless effect action"));
}
#[test]
fn inserted_effects_finish_the_last_action_without_spending_another_action() {
    let mut a = unit(UnitId(0), 100.);
    a.actions = vec![
        action(
            "hit",
            vec![
                request(RequestKind::FollowUp, Some("again")),
                request(RequestKind::InsertEffects, Some("aid")),
            ],
        ),
        Action {
            kind: ActionKind::InsertEffects,
            ..action("again", vec![damage(10., Target::AllEnemies)])
        },
        Action {
            kind: ActionKind::InsertEffects,
            ..action(
                "aid",
                vec![Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                }],
            )
        },
    ];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    // 截断与继续执行共用同一队首。优先级更低的效果不能越过尚未出手的追击。
    s.mechanics
        .set_insert_ability_priority(UnitId(0), "aid", InsertAbilityPriority::BuffAlly);
    let stop = run(s.clone());
    close(state(&stop, UnitId(0)).energy, 0.);
    close(state(&stop, UnitId(1)).hp, 1000.);
    s.mechanics
        .set_insert_ability_priority(UnitId(0), "aid", InsertAbilityPriority::HealAlly);
    let r = run(s);
    assert_eq!(r.actions, 1);
    close(state(&r, UnitId(0)).energy, 10.);
    close(state(&r, UnitId(1)).hp, 1000.);
    let end = r
        .events
        .iter()
        .position(|e| e.kind == "action_end")
        .unwrap();
    let heal = r
        .events
        .iter()
        .position(|e| e.kind == "energy" && e.action.as_deref() == Some("aid"))
        .unwrap();
    assert!(end < heal);
}

#[test]
fn bound_patient_must_be_selectable_when_the_request_is_made() {
    use battle_core::modifiers::Property;
    for (keep, hide_first) in [(true, true), (false, true), (true, false), (false, false)] {
        let mut caster = unit(UnitId(0), 10.);
        caster.actions.push(Action::insert_effects(
            "aid",
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.1,
                flat: 0.,
                target: Target::AbilityTarget,
            }],
        ));
        let mut s = scenario(
            vec![caster, unit(UnitId(1), 500.)],
            vec![vec![unit(UnitId(2), 1.)]],
        );
        s.max_actions = 1;
        let hide = timed_status(
            &mut s,
            "hide",
            StatusKind::Debuff,
            2,
            &[Property::Restrict(Permission::Target)],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let pay = Effect::SetHpFraction {
            fraction: 0.35,
            target: Target::SelfUnit,
        };
        s.allies[1].actions = vec![action(
            "pay",
            if hide_first {
                vec![hide, pay]
            } else {
                vec![pay, hide]
            },
        )];
        s.mechanics
            .set_insert_ability_priority(UnitId(0), "aid", InsertAbilityPriority::HealAlly)
            .keep_unselectable_target = keep;
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::UnitHpLost,
            vec![Effect::Request {
                kind: RequestKind::InsertEffects,
                action: Some("aid".into()),
                target: Target::EventTarget,
            }],
        ));
        let r = run(s);
        let allowed = keep && !hide_first;
        close(state(&r, UnitId(1)).hp, if allowed { 450. } else { 350. });
        assert_eq!(
            r.events.iter().any(|e| e.kind == "insert_effect_start"),
            allowed
        );
    }
}

#[test]
fn a_bound_insert_can_abort_at_start_and_only_completes_on_success() {
    for (interrupt, revive) in [(false, false), (true, false), (true, true)] {
        let mut caster = unit(UnitId(0), 100.);
        let mut ally = unit(UnitId(1), 10.);
        ally.initial_hp = 300.;
        caster.actions.push(Action::insert_effects(
            "aid",
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.1,
                flat: 0.,
                target: Target::AbilityTarget,
            }],
        ));
        let mut s = scenario(vec![caster, ally], vec![vec![unit(UnitId(2), 1.)]]);
        s.max_av = 1.;
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::Request {
                kind: RequestKind::InsertEffects,
                action: Some("aid".into()),
                target: Target::AllyLowestHp,
            }],
        ));
        let energy = |amount| Effect::Energy {
            amount,
            target: Target::EventTarget,
        };
        let mut start = vec![energy(1.)];
        if revive {
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.,
                av_penalty: 0.,
            });
            start.push(Effect::SetHpFraction {
                fraction: 0.,
                target: Target::SelfUnit,
            });
        } else if interrupt {
            start.push(restrict_turn(
                &mut s,
                "freeze",
                Permission::Action,
                Target::SelfUnit,
                None,
            ));
        }
        for (event, effects) in [
            (BattleEvent::InsertEffectsQueued, vec![energy(2.)]),
            (BattleEvent::InsertEffectsStart, start),
            (BattleEvent::InsertEffectsFinish, vec![energy(10.)]),
            (BattleEvent::InsertEffectsAbort, vec![energy(20.)]),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(EventId::Unit(UnitId(0))),
                action: Some("aid".into()),
                ..hook(UnitId(0), event, effects)
            });
        }
        let r = run(s);
        let target = state(&r, UnitId(1));
        if revive {
            close(state(&r, UnitId(0)).hp, 1000.);
        }
        close(target.hp, if interrupt { 300. } else { 400. });
        close(target.energy, if interrupt { 23. } else { 13. });
        assert_eq!(r.actions, 0);
    }
}

#[test]
fn inserted_actions_compare_only_their_own_priorities_before_abilities() {
    let mut a = unit(UnitId(0), 100.);
    a.actions = vec![action("selected", vec![damage(1., Target::AllEnemies)])];
    for id in ["chain", "assist1", "assist2"] {
        a.actions
            .push(action(id, vec![damage(1., Target::AllEnemies)]));
    }
    a.actions.push(Action::insert_effects(
        "heal",
        vec![Effect::Energy {
            amount: 5.,
            target: Target::SelfUnit,
        }],
    ));
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 1.;
    s.mechanics
        .set_insert_ability_priority(UnitId(0), "heal", InsertAbilityPriority::HealAlly);
    let mut effects = vec![
        Effect::request_insert_effects("heal"),
        Effect::RequestExtraTurn {
            priority: InsertActionPriority::Chain,
        },
    ];
    for (id, priority) in [
        ("chain", InsertActionPriority::Chain),
        ("assist1", InsertActionPriority::Assist),
        ("assist2", InsertActionPriority::Assist),
    ] {
        s.mechanics
            .set_insert_action_priority(UnitId(0), RequestKind::ExtraTurn, id, priority);
        effects.push(request(RequestKind::ExtraTurn, Some(id)));
    }
    // 同一执行者的两次未选招回合来自不同来源，后入队的通用连击应排在助战前。
    effects.push(request(RequestKind::ExtraTurn, None));
    s.mechanics
        .register_trigger(hook(UnitId(0), BattleEvent::BattleStart, effects));
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let r = run(file.battle);
    assert_eq!(
        r.events
            .iter()
            .filter(|e| matches!(e.kind.as_str(), "action" | "energy"))
            .filter_map(|e| e.action.as_deref())
            .collect::<Vec<_>>(),
        ["selected", "assist1", "assist2", "selected", "chain", "heal"]
    );
    assert_eq!(r.actions, 5);
}

#[test]
fn initialization_and_each_wave_dispatch_real_effects() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action("kill", vec![damage(1000.0, Target::AllEnemies)])];
    let mut s = scenario(
        vec![a],
        vec![vec![unit(UnitId(1), 1.0)], vec![unit(UnitId(2), 1.0)]],
    );
    let mut wave = hook(
        UnitId(0),
        BattleEvent::WaveStart,
        vec![Effect::Energy {
            amount: 10.0,
            target: Target::SelfUnit,
        }],
    );
    wave.uses = 0;
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::Energy {
                amount: 5.0,
                target: Target::SelfUnit,
            }],
        ),
        wave,
    ];
    let r = run(s);
    close(state(&r, UnitId(0)).energy, 25.0);
    assert_eq!(r.waves_cleared, 2);
}
#[test]
fn ultimate_pays_once_and_skips_normal_turn_start() {
    for gain in [20.0, -100.0] {
        let mut a = unit(UnitId(0), 100.0);
        a.initial_energy = 100.0;
        let mut ult = action("ult", vec![damage(1.0, Target::AllEnemies)]);
        ult.kind = ActionKind::Ultimate;
        ult.energy_cost = 100.0;
        a.actions.insert(0, ult);
        let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
        s.max_actions = 1;
        s.mechanics.triggers = vec![hook(
            UnitId(0),
            BattleEvent::TurnStart,
            vec![Effect::Energy {
                amount: gain,
                target: Target::SelfUnit,
            }],
        )];
        let r = run(s);
        close(state(&r, UnitId(0)).energy, 0.0);
        close(r.elapsed_av, 0.0);
        let entry = r
            .events
            .iter()
            .find(|e| e.kind == "ultimate_turn_start")
            .unwrap();
        close(entry.amount.unwrap(), 0.0);
        assert_eq!(
            r.events.iter().filter(|e| e.kind == "energy_cost").count(),
            1
        );
        close(state(&r, UnitId(1)).hp, 999.0);
    }
}
#[test]
fn complete_action_then_followup_without_turn_events_or_av() {
    let mut a = unit(UnitId(0), 100.0);
    let mut fua = action("fua", vec![damage(7.0, Target::AllEnemies)]);
    fua.kind = ActionKind::FollowUp;
    a.actions = vec![
        action(
            "two_hits",
            vec![
                damage(3.0, Target::AllEnemies),
                damage(5.0, Target::AllEnemies),
            ],
        ),
        fua,
    ];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_actions = 2;
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::Hit,
        vec![request(RequestKind::FollowUp, Some("fua"))],
    )];
    let r = run(s.clone());
    close(state(&r, UnitId(1)).hp, 985.0);
    close(r.elapsed_av, 100.0);
    let action_end = r
        .events
        .iter()
        .position(|e| e.kind == "action_end" && e.action.as_deref() == Some("two_hits"))
        .unwrap();
    let follow = r
        .events
        .iter()
        .position(|e| e.kind == "action" && e.action.as_deref() == Some("fua"))
        .unwrap();
    assert!(action_end < follow);
    assert_eq!(
        r.events
            .iter()
            .filter(|e| e.kind.ends_with("turn_start"))
            .count(),
        1
    );
    let quiet = simulate(&s, 7, false).unwrap();
    close(state(&quiet, UnitId(1)).hp, 985.0);
}
#[test]
fn extra_turn_selects_after_natural_turn_end_and_distance_reset() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![
        idle(),
        action("chosen_after_entry", vec![damage(1.0, Target::AllEnemies)]),
    ];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_actions = 2;
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::ActionEnd,
        vec![request(RequestKind::ExtraTurn, None)],
    )];
    let mut extra_seen = false;
    let mut policy = |p: DecisionPoint, o: &Observation, legal: &[Operation]| {
        if p == DecisionPoint::ExtraTurn {
            extra_seen = true;
            close(
                o.axis
                    .iter()
                    .find(|x| x.id == EventId::Unit(UnitId(0)))
                    .unwrap()
                    .remaining_distance,
                10000.0,
            );
            legal.last().cloned()
        } else {
            legal.first().cloned()
        }
    };
    let r = simulate_with_policy(&s, 7, true, &mut || false, &mut policy).unwrap();
    assert!(extra_seen);
    close(r.elapsed_av, 100.0);
    close(state(&r, UnitId(1)).hp, 999.0);
}
#[test]
fn mid_wait_speed_change_preserves_remaining_distance() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.max_actions = 1;
    s.max_av = 200.0;
    s.mechanics.cycles = vec![50.0, 150.0];
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::CycleEnd,
        vec![Effect::Speed {
            value: 200.0,
            target: Target::SelfUnit,
        }],
    )];
    let r = run(s);
    close(r.elapsed_av, 75.0); // 50 AV at 100 speed + 5000 / 200.
}
#[test]
fn turn_end_applies_explicit_next_action_shift_after_all_inserts() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.max_actions = 2;
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::TurnEnd,
        vec![Effect::AdvanceNext {
            fraction: 0.25,
            target: Target::SelfUnit,
        }],
    )];
    let r = run(s);
    close(r.elapsed_av, 175.0);
}
#[test]
fn cycle_penalty_1t30_minus_50_caps_at_zero_without_distance_or_time_change() {
    let a = unit(UnitId(0), 100.0);
    let mut e = unit(UnitId(1), 1.0);
    let mut ult = action("kill", vec![damage(1000.0, Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.0;
    e.initial_energy = 100.0;
    e.actions.insert(0, ult);
    let mut s = scenario(vec![a], vec![vec![e]]);
    s.mechanics.currency_wars_revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 50.0,
    });
    s.max_av = 130.0;
    s.mechanics.cycles = vec![30.0, 100.0];
    s.max_actions = 1;
    let r = run(s);
    close(r.elapsed_av, 0.0);
    close(r.penalty_av, 30.0);
    assert_eq!(r.cycle, 2);
    close(r.cycle_remaining_av, 100.0);
    close(state(&r, UnitId(0)).remaining_distance, 10000.0);
    close(state(&r, UnitId(1)).remaining_distance, 10000.0);
}
#[test]
fn explicit_cycle_tie_policy_changes_only_the_documented_boundary() {
    for before in [false, true] {
        let mut a = unit(UnitId(0), 100.0);
        a.actions = vec![action("kill", vec![damage(1000.0, Target::AllEnemies)])];
        let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
        s.max_av = 100.0;
        s.mechanics.unit_before_cycle = before;
        let r = run(s);
        assert_eq!(
            r.outcome,
            if before {
                Outcome::Victory
            } else {
                Outcome::Defeat
            }
        );
    }
}
#[test]
fn break_and_death_events_register_actions_at_action_boundary() {
    let mut a = unit(UnitId(0), 100.0);
    let mut fua = action("fua", vec![damage(1.0, Target::AllEnemies)]);
    fua.kind = ActionKind::FollowUp;
    a.actions = vec![
        action(
            "break",
            vec![
                Effect::Toughness {
                    amount: 30.0,
                    target: Target::AllEnemies,
                },
                damage(5.0, Target::AllEnemies),
            ],
        ),
        fua,
    ];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_actions = 2;
    s.mechanics.toughness.insert(UnitId(1), 30.0);
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::Break,
        vec![request(RequestKind::FollowUp, Some("fua"))],
    )];
    let r = run(s);
    close(state(&r, UnitId(1)).toughness, 0.0);
    close(state(&r, UnitId(1)).hp, 994.0);
    assert_eq!(r.actions, 2);
}
#[test]
fn single_friendly_damage_factor_does_not_change_enemy_damage() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action("a", vec![damage(100.0, Target::AllEnemies)])];
    let mut e = unit(UnitId(1), 100.0);
    e.actions = vec![action("e", vec![damage(100.0, Target::AllEnemies)])];
    let mut s = scenario(vec![a], vec![vec![e]]);
    s.max_actions = 2;
    for (factor, enemy_hp) in [(1.0, 900.0), (0.3, 970.0), (0.0, 1_000.0)] {
        s.mechanics.ally_damage_factor = factor;
        let memory = simulate_in_memory(&s, 7).unwrap();
        close(state(&memory, UnitId(1)).hp, enemy_hp);
        close(state(&memory, UnitId(0)).hp, 900.0);
        let mut json = serde_json::to_value(&s).unwrap();
        if factor == 1.0 {
            json["mechanics"]
                .as_object_mut()
                .unwrap()
                .remove("ally_damage_factor");
        }
        let file = ScenarioFile::from_slice(&serde_json::to_vec(&json).unwrap()).unwrap();
        let diagnostic = simulate(&file.battle, 7, false).unwrap();
        assert_eq!(
            serde_json::to_value(memory).unwrap(),
            serde_json::to_value(diagnostic).unwrap()
        );
    }
}

#[test]
fn invalid_friendly_damage_factor_cannot_change_enemy_shield() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action("a", vec![damage(100.0, Target::AllEnemies)])];
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_actions = 1;
    for factor in [-1.0, f64::NAN, f64::INFINITY] {
        s.mechanics.ally_damage_factor = factor;
        assert_eq!(
            simulate_in_memory(&s, 7).expect_err("invalid factor must prevent damage settlement"),
            "ally_damage_factor must be finite and non-negative"
        );
    }
    s.mechanics.ally_damage_factor = -1.0;
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    assert_eq!(
        simulate(&file.battle, 7, false).unwrap_err(),
        "ally_damage_factor must be finite and non-negative"
    );
}

#[test]
fn friendly_damage_without_a_live_target_does_not_apply_the_factor() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.mechanics.ally_damage_factor = -1.0;
    let mut after_death = hook(
        UnitId(0),
        BattleEvent::Death,
        vec![damage(100.0, Target::AllEnemies)],
    );
    after_death.subject = Some(EventId::Unit(UnitId(1)));
    s.mechanics.triggers = vec![
        hook(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![damage(1000.0, Target::SelfUnit)],
        ),
        after_death,
    ];
    let result = run(s);
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert_eq!(result.actions, 0);
    let damage_events: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .collect();
    assert_eq!(damage_events.len(), 1);
    assert_eq!(damage_events[0].actor, EventId::Unit(UnitId(1)));
    assert!(result
        .events
        .iter()
        .any(|e| e.kind == "trigger" && e.actor == EventId::Unit(UnitId(0))));
}
#[test]
fn event_status_expiry_and_illegal_policy_are_observable() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.max_actions = 2;
    let mut t = hook(
        UnitId(0),
        BattleEvent::ActionEnd,
        vec![Effect::Energy {
            amount: 7.0,
            target: Target::SelfUnit,
        }],
    );
    t.uses = 0;
    t.expires_on = Some(BattleEvent::TurnStart);
    t.duration = 2;
    s.mechanics.triggers = vec![t];
    let r = run(s.clone());
    close(state(&r, UnitId(0)).energy, 7.0);
    let mut bad = |_: DecisionPoint, _: &Observation, _: &[Operation]| {
        Some(Operation {
            actor: 999,
            action: 999,
        })
    };
    assert!(simulate_with_policy(&s, 1, false, &mut || false, &mut bad)
        .unwrap_err()
        .contains("illegal operation"));
}

#[test]
fn config_bound_target_is_not_reselected_after_first_hit_kills() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "bound",
        vec![
            damage(1000.0, Target::AbilityTarget),
            damage(1000.0, Target::AbilityTarget),
        ],
    )];
    let mut s = scenario(
        vec![a],
        vec![vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)]],
    );
    s.max_actions = 1;
    let r = run(s);
    close(state(&r, UnitId(1)).hp, 0.0);
    close(state(&r, UnitId(2)).hp, 1000.0);
    assert_eq!(r.events.iter().filter(|e| e.kind == "damage").count(), 1);
}

#[test]
fn countdown_opens_each_cycle_once_without_spending_an_action() {
    let mut s = scenario(vec![unit(UnitId(0), 1.0)], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_av = 60.0;
    s.mechanics.cycles = vec![10.0, 0.0, 50.0];
    for (event, amount) in [(BattleEvent::CycleStart, 1.0), (BattleEvent::CycleEnd, 2.0)] {
        let mut t = hook(
            UnitId(0),
            event,
            vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
        );
        t.uses = 0;
        s.mechanics.triggers.push(t);
    }
    let result = run(s);
    assert_eq!(result.actions, 0);
    assert_eq!(result.cycle, 3);
    close(result.elapsed_av, 60.0);
    let events: Vec<_> = result
        .events
        .iter()
        .filter(|e| e.kind == "energy")
        .map(|e| (e.av, e.amount.unwrap()))
        .collect();
    assert_eq!(
        events,
        [
            (0.0, 1.0),
            (10.0, 2.0),
            (10.0, 1.0),
            (10.0, 2.0),
            (10.0, 1.0),
            (60.0, 2.0)
        ]
    );
}

#[test]
fn cycle_end_damage_settles_victory_at_the_shared_boundary() {
    let mut s = scenario(vec![unit(UnitId(0), 1.0)], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_av = 30.0;
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::CycleEnd,
        vec![damage(1000.0, Target::AllEnemies)],
    )];
    let r = run(s);
    assert_eq!(r.outcome, Outcome::Victory);
    close(r.elapsed_av, 30.0);
}

#[test]
fn lethal_turn_start_waits_until_the_next_natural_turn() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![request(RequestKind::ExtraTurn, None)],
        ),
        hook(
            UnitId(1),
            BattleEvent::TurnStart,
            vec![damage(1000.0, Target::AllEnemies)],
        ),
    ];
    let r = run(s);
    assert_eq!(r.outcome, Outcome::Defeat);
    assert_eq!(r.actions, 1);
    close(r.elapsed_av, 100.0);
}

#[test]
fn inserted_turns_are_fifo_before_followups_without_normal_turn_ticks() {
    use battle_core::{
        expression::Expression,
        modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
    };
    for ultimate_first in [false, true] {
        let mut hero = unit(UnitId(0), 100.0);
        hero.initial_energy = 100.0;
        hero.actions = vec![
            action("chosen", vec![]),
            Action {
                kind: ActionKind::Ultimate,
                energy_cost: 100.0,
                ..action("ult", vec![])
            },
            Action {
                kind: ActionKind::FollowUp,
                ..action("follow", vec![])
            },
        ];
        let mut input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
        input.max_actions = 3;
        let mut marks = Vec::new();
        for (id, event) in [
            ("start", BattleEvent::TurnStart),
            ("end", BattleEvent::TurnEnd),
        ] {
            input.mechanics.modifier_definitions.insert(
                id.into(),
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: Some(Lifetime {
                        event,
                        unit: TickUnit::Owner,
                        ticks: 2,
                    }),
                    properties: vec![],
                },
            );
            marks.push(Effect::AddModifier {
                id: id.into(),
                stacks: Expression::Constant { value: 1.0 },
                target: Target::SelfUnit,
            });
        }
        let mut requests = vec![
            request(RequestKind::FollowUp, Some("follow")),
            request(RequestKind::ExtraTurn, None),
            request(RequestKind::Ultimate, Some("ult")),
        ];
        if ultimate_first {
            requests.swap(1, 2);
        }
        input.mechanics.triggers = vec![
            hook(UnitId(0), BattleEvent::BattleStart, marks),
            hook(UnitId(0), BattleEvent::BattleStart, requests),
            hook(
                UnitId(0),
                BattleEvent::TurnStart,
                vec![damage(10.0, Target::AllEnemies)],
            ),
            hook(
                UnitId(0),
                BattleEvent::TurnEnd,
                vec![damage(20.0, Target::AllEnemies)],
            ),
        ];
        let result = run(input);
        let actions: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == "action")
            .map(|e| e.action.as_deref().unwrap())
            .collect();
        assert_eq!(
            actions,
            if ultimate_first {
                ["ult", "chosen", "follow"]
            } else {
                ["chosen", "ult", "follow"]
            }
        );
        let marks = &state(&result, UnitId(0)).modifiers;
        assert_eq!(marks.len(), 2);
        assert!(marks.iter().all(|m| m.remaining_ticks == Some(2)));
        close(result.elapsed_av, 0.0);
        close(state(&result, UnitId(1)).hp, 1000.0);
        close(state(&result, UnitId(0)).energy, 0.0);
    }
}

#[test]
fn invalidated_queued_ultimate_does_not_pay_and_priority_is_explicit() {
    let mut a = unit(UnitId(0), 100.0);
    a.initial_energy = 100.0;
    let mut ult = action("u", vec![damage(1.0, Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.0;
    a.actions.insert(0, ult);
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 1.0)]]);
    s.max_actions = 1;
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![
            request(RequestKind::Ultimate, Some("u")),
            Effect::Energy {
                amount: -100.0,
                target: Target::SelfUnit,
            },
        ],
    )];
    let r = run(s);
    assert!(r.events.iter().any(|e| e.kind == "request_invalid"));
    assert!(!r.events.iter().any(|e| e.kind == "ultimate_turn_start"));
    close(state(&r, UnitId(0)).energy, 0.0);
}

#[test]
fn runtime_listeners_continue_after_trace_limit() {
    let mut a = unit(UnitId(0), 100.0);
    a.max_energy = 1000000.0;
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 0.001)]]);
    s.max_actions = 16000;
    s.max_av = 2000000.0;
    let mut t = hook(
        UnitId(0),
        BattleEvent::ActionEnd,
        vec![Effect::Energy {
            amount: 1.0,
            target: Target::SelfUnit,
        }],
    );
    t.uses = 0;
    s.mechanics.triggers = vec![t];
    let checked = s;
    let noisy = simulate(&checked, 7, true).unwrap();
    let quiet = simulate(&checked, 7, false).unwrap();
    assert!(noisy.trace_truncated);
    close(state(&noisy, UnitId(0)).energy, 16000.0);
    close(state(&quiet, UnitId(0)).energy, 16000.0);
}

#[test]
fn automatic_priority_direction_is_explicit_and_rechecks_after_each_action() {
    for larger in [false, true] {
        let mut a = unit(UnitId(0), 100.0);
        a.initial_energy = 100.0;
        let mut ult = action("u", vec![damage(1.0, Target::AllEnemies)]);
        ult.kind = ActionKind::Ultimate;
        ult.energy_cost = 100.0;
        a.actions.insert(0, ult);
        let mut b = a.clone();
        b.id = UnitId(1);
        let mut s = scenario(vec![a, b], vec![vec![unit(UnitId(2), 1.0)]]);
        s.max_actions = 2;
        s.mechanics.ultimate_priority.insert(UnitId(0), 10);
        s.mechanics.ultimate_priority.insert(UnitId(1), 50);
        s.mechanics.larger_priority_first = larger;
        let r = run(s);
        let actors: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "action")
            .map(|e| e.actor.clone())
            .collect();
        assert_eq!(
            actors,
            if larger {
                vec![EventId::Unit(UnitId(1)), EventId::Unit(UnitId(0))]
            } else {
                vec![EventId::Unit(UnitId(0)), EventId::Unit(UnitId(1))]
            }
        );
        close(r.elapsed_av, 0.0);
    }
}

#[test]
fn unit_first_cycle_tie_drains_both_due_units_before_cycle_end() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 100.0)]],
    );
    s.max_av = 100.0;
    s.mechanics.unit_before_cycle = true;
    let r = run(s);
    assert_eq!(r.actions, 2);
    assert_eq!(r.termination, Termination::AvBudgetExhausted);
    let kinds: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "action" || e.kind == "cycle_end")
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(kinds, vec!["action", "action", "cycle_end"]);
}

#[test]
fn death_listener_queues_followup_after_the_remaining_effects() {
    let mut a = unit(UnitId(0), 100.0);
    let mut fua = action("fua", vec![damage(7.0, Target::AllEnemies)]);
    fua.kind = ActionKind::FollowUp;
    a.actions = vec![
        action(
            "kill",
            vec![
                damage(1000.0, Target::AbilityTarget),
                Effect::Energy {
                    amount: 5.0,
                    target: Target::SelfUnit,
                },
            ],
        ),
        fua,
    ];
    let mut s = scenario(
        vec![a],
        vec![vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)]],
    );
    s.max_actions = 2;
    s.mechanics.triggers = vec![hook(
        UnitId(0),
        BattleEvent::Death,
        vec![request(RequestKind::FollowUp, Some("fua"))],
    )];
    let r = run(s);
    close(state(&r, UnitId(2)).hp, 993.0);
    close(state(&r, UnitId(0)).energy, 5.0);
    let end = r
        .events
        .iter()
        .position(|e| e.kind == "action_end" && e.action.as_deref() == Some("kill"))
        .unwrap();
    let follow = r
        .events
        .iter()
        .position(|e| e.kind == "action" && e.action.as_deref() == Some("fua"))
        .unwrap();
    assert!(end < follow);
}

#[test]
fn personal_damage_percent_applies_before_shield_and_only_to_assigned_allies() {
    let mut a = unit(UnitId(0), 120.0);
    a.actions = vec![action(
        "hit",
        vec![
            damage(100.0, Target::AllEnemies),
            Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 50.0,
                max_total: 50.0,
                duration_turns: 2,
                target: Target::SelfUnit,
            },
        ],
    )];
    let b = unit(UnitId(1), 10.0);
    let mut enemy = unit(UnitId(2), 100.0);
    enemy.actions = vec![action("counter", vec![damage(100.0, Target::AllEnemies)])];
    let mut s = scenario(vec![a, b], vec![vec![enemy]]);
    s.max_actions = 2;
    s.mechanics.ally_damage_factor = 0.5;
    s.mechanics.ally_damage_percent = vec![
        DamagePercent {
            dealt: 150,
            taken: 150,
        },
        DamagePercent::default(),
    ];
    let r = simulate_in_memory(&s, 7).unwrap();
    close(state(&r, UnitId(2)).hp, 925.0);
    close(state(&r, UnitId(0)).hp, 900.0);
    close(state(&r, UnitId(1)).hp, 900.0);
    s.mechanics.ally_damage_percent.pop();
    assert_eq!(
        simulate_in_memory(&s, 7).unwrap_err(),
        "ally_damage_percent must be empty or match allies"
    );
}

#[test]
fn opening_loss_uses_max_hp_and_only_initial_enemies() {
    let mut enemy = unit(UnitId(1), 100.0);
    enemy.initial_hp = 600.0;
    enemy.stats.damage_reduction = 0.5;
    let mut weak = unit(UnitId(2), 100.0);
    weak.initial_hp = 10.0;
    weak.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.0,
    });
    let mut s = scenario(
        vec![unit(UnitId(0), 150.0)],
        vec![vec![enemy, weak, unit(UnitId(3), 50.0)]],
    );
    s.mechanics.queue_capacity = Some(2);
    s.mechanics.ally_damage_factor = 0.0;
    s.mechanics.opening_enemy_hp_loss_percent = 12;
    s.max_actions = 1;
    let r = run(s.clone());
    close(state(&r, UnitId(1)).hp, 480.0);
    close(state(&r, UnitId(2)).hp, 500.0);
    assert_eq!(state(&r, UnitId(2)).revivals_left, 0);
    s.waves[0][1].revival = None;
    let r = run(s);
    close(state(&r, UnitId(3)).hp, 1000.0);
}

#[test]
fn timed_shield_expires_without_removing_opening_shield() {
    let mut a = unit(UnitId(0), 100.0);
    a.initial_hp = 400.0;
    let mut s = scenario(vec![a], vec![vec![unit(UnitId(1), 10.0)]]);
    s.max_actions = 1;
    s.mechanics.opening_ally_shield_percent = vec![25];
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 100.0,
                max_total: 500.0,
                duration_turns: 1,
                target: Target::SelfUnit,
            }],
        ),
        hook(
            UnitId(1),
            BattleEvent::WaveStart,
            vec![damage(60.0, Target::AllEnemies)],
        ),
    ];
    let r = run(s.clone());
    close(state(&r, UnitId(0)).hp, 400.0);
    close(state(&r, UnitId(0)).shield, 250.0);
    s.mechanics.opening_ally_shield_percent.push(0);
    assert!(simulate_in_memory(&s, 7).is_err());
}

#[test]
fn persistent_follow_up_rechecks_conditions_and_allows_refunds() {
    use battle_core::expression::Expression as E;
    let mut hero = unit(UnitId(0), 100.);
    let mut s = scenario(vec![hero.clone()], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 50.;
    s.max_actions = 8;
    s.mechanics
        .dynamic_values
        .entry(UnitId(0))
        .or_default()
        .insert("charge".into(), 15.);
    s.mechanics.persistent_listeners.push(PersistentListener {
        owner: UnitId(0),
        condition: Condition::Compare {
            left: E::Variable {
                key: "charge".into(),
            },
            comparison: Comparison::GreaterEqual,
            right: E::Constant { value: 5. },
        },
        response: PersistentResponse::FollowUp {
            action: "follow".into(),
        },
    });
    // 一个已有请求和持续监听指向同一追击，不能重复入队。
    s.mechanics.register_trigger(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![request(RequestKind::FollowUp, Some("follow")); 2],
    ));
    // 动作尚未扣费时的嵌套监听也不能为同一条件再占一个队列位置。
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::ActionStart,
        vec![request(RequestKind::FollowUp, Some("follow"))],
    ));
    for (cost, expected, remaining) in [(5., 3, 0.), (6., 2, 3.)] {
        hero.actions = vec![
            action("basic", vec![]),
            Action {
                kind: ActionKind::FollowUp,
                ..action(
                    "follow",
                    vec![Effect::SetDynamicValue {
                        target: Target::SelfUnit,
                        key: "charge".into(),
                        value: E::Add {
                            left: Box::new(E::Variable {
                                key: "charge".into(),
                            }),
                            right: Box::new(E::Constant { value: -cost }),
                        },
                    }],
                )
            },
        ];
        s.allies[0] = hero.clone();
        let r = run(s.clone());
        assert_eq!(r.actions, expected);
        close(
            state(&r, UnitId(0)).dynamic_values[&"charge".into()],
            remaining,
        );
        assert_eq!(
            r.events
                .iter()
                .filter(|e| e.kind == "request_queued")
                .count(),
            expected as usize
        );
    }
    let set = |value| Effect::SetDynamicValue {
        key: "charge".into(),
        target: Target::SelfUnit,
        value: E::Constant { value },
    };
    // 入队后，开战的下一个效果花掉了资源。
    s.mechanics.triggers[0].effects.push(set(0.));
    assert_eq!(run(s.clone()).actions, 0);

    // 余额不足不能抢占队列。先执行独立动作，再执行资源达标的追击。
    s.mechanics.triggers.clear();
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("charge".into(), 0.);
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("other", vec![])
    });
    s.mechanics.register_trigger(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![
            request(RequestKind::FollowUp, Some("follow")),
            request(RequestKind::FollowUp, Some("other")),
            set(5.),
        ],
    ));
    let r = run(s.clone());
    assert_eq!(
        r.events
            .iter()
            .filter(|e| e.kind == "action")
            .map(|e| e.action.as_deref())
            .collect::<Vec<_>>(),
        [Some("other"), Some("follow")]
    );

    // 每次消耗后全额返还，敌人被打倒时自然停止，队列无需知道资源变化。
    s.mechanics.triggers.clear();
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("charge".into(), 5.);
    s.allies[0].actions[1].effects = vec![set(0.), set(5.), damage(400., Target::AllEnemies)];
    let r = run(s.clone());
    assert_eq!(r.actions, 3);
    close(state(&r, UnitId(0)).dynamic_values[&"charge".into()], 5.);
    // 直接效果可以多次响应，直到条件失效。
    s.mechanics.persistent_listeners[0].response = PersistentResponse::Effects {
        id: "drain".into(),
        effects: vec![Effect::SetDynamicValue {
            target: Target::SelfUnit,
            key: "charge".into(),
            value: E::Add {
                left: Box::new(E::Variable {
                    key: "charge".into(),
                }),
                right: Box::new(E::Constant { value: -1. }),
            },
        }],
    };
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("charge".into(), 7.);
    let r = run(s);
    close(state(&r, UnitId(0)).dynamic_values[&"charge".into()], 4.);
    assert_eq!(r.actions, 0);
}

#[test]
fn ordered_follow_up_binds_the_first_qualifying_enemy_even_on_the_right() {
    use battle_core::expression::{Expression as E, TargetHealthField};
    let mut hero = unit(UnitId(0), 100.);
    hero.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("mark", vec![damage(20., Target::AbilityTarget)])
    });
    let mut s = scenario(
        vec![hero],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.max_av = 50.;
    s.mechanics.persistent_listeners.push(PersistentListener {
        owner: UnitId(0),
        condition: Condition::HasSelectableEnemy,
        response: PersistentResponse::Ordered {
            action: "mark".into(),
            kind: RequestKind::FollowUp,
            side: TargetSide::Opposing,
            row: None,
            eligible: Box::new(Condition::Compare {
                left: E::TargetHealth {
                    target: Target::ContextTarget,
                    field: TargetHealthField::Hp,
                },
                comparison: Comparison::Less,
                right: E::Constant { value: 1000. },
            }),
            source: OrderedSource::State,
        },
    });
    let hit = |slot| Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(10., Target::ContextTarget)],
    };
    s.mechanics.register_trigger(hook(
        UnitId(0),
        BattleEvent::WaveStart,
        vec![hit(1), hit(0)],
    ));
    let r = run(s);
    assert_eq!(r.actions, 1);
    close(state(&r, UnitId(2)).hp, 970.);
    close(state(&r, UnitId(1)).hp, 990.);
}

#[test]
fn ordered_inserts_are_cancelled_by_owner_and_action_and_do_not_take_a_turn() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_av = 50.;
    let mut requests = vec![];
    for (id, amount) in [("first", 10.), ("second", 3.)] {
        s.allies[0].actions.push(Action {
            kind: ActionKind::InsertEffects,
            ..action(
                id,
                vec![
                    Effect::Energy {
                        amount,
                        target: Target::AbilityTarget,
                    },
                    Effect::CancelOrdered { action: id.into() },
                ],
            )
        });
        s.mechanics.persistent_listeners.push(PersistentListener {
            owner: UnitId(0),
            condition: Condition::HasSelectableEnemy,
            response: PersistentResponse::Ordered {
                action: id.into(),
                kind: RequestKind::InsertEffects,
                side: TargetSide::Friendly,
                row: None,
                eligible: Box::new(Condition::HasSelectableEnemy),
                source: OrderedSource::Events { fallback: None },
            },
        });
        requests.push(Effect::RequestOrdered {
            action: id.into(),
            target: Some(Target::ContextTarget),
        });
    }
    requests.push(Effect::CancelOrdered {
        action: "first".into(),
    });
    s.mechanics.register_trigger(hook(
        UnitId(0),
        BattleEvent::WaveStart,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Ally(UnitId(1)),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: requests,
        }],
    ));
    let r = run(s);
    assert_eq!(r.actions, 0);
    close(state(&r, UnitId(1)).energy, 3.);
    close(state(&r, UnitId(0)).energy, 0.);
}

#[test]
fn endless_effects_and_follow_ups_report_the_same_resolution_limit() {
    for response in [
        PersistentResponse::FollowUp {
            action: "loop".into(),
        },
        PersistentResponse::AllyFollowUp {
            action: "loop".into(),
        },
        PersistentResponse::InsertEffects {
            action: "loop".into(),
        },
        PersistentResponse::FreeUltimate {
            action: "loop".into(),
        },
        PersistentResponse::Effects {
            id: "loop".into(),
            effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
        },
    ] {
        let mut hero = unit(UnitId(0), 100.);
        hero.actions.push(Action {
            kind: match response {
                PersistentResponse::FreeUltimate { .. } => ActionKind::Ultimate,
                PersistentResponse::InsertEffects { .. } => ActionKind::InsertEffects,
                _ => ActionKind::FollowUp,
            },
            ..action("loop", vec![])
        });
        let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_actions = 20000;
        s.mechanics.persistent_listeners.push(PersistentListener {
            owner: UnitId(0),
            condition: Condition::HasSelectableEnemy,
            response,
        });
        let error = simulate_in_memory(&s, 42).unwrap_err();
        for field in ["10001", "AV 0", "UnitId(0)", "loop"] {
            assert!(error.contains(field), "{error}");
        }
    }
}

#[test]
fn persistent_free_ultimate_waits_for_permission_even_if_already_queued() {
    for queued in [false, true] {
        let mut hero = unit(UnitId(0), 100.);
        hero.initial_energy = 8.;
        hero.actions.push(Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ult", vec![damage(1000., Target::AllEnemies)])
        });
        let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_av = 101.;
        s.mechanics.persistent_listeners.push(PersistentListener {
            owner: UnitId(0),
            condition: Condition::HasSelectableEnemy,
            response: PersistentResponse::FreeUltimate {
                action: "ult".into(),
            },
        });
        let block = restrict_turn(
            &mut s,
            "block",
            Permission::Ultimate,
            Target::SelfUnit,
            None,
        );
        let mut opening = vec![block];
        if queued {
            opening.insert(0, request(RequestKind::FreeUltimate, Some("ult")));
        }
        s.mechanics
            .register_trigger(hook(UnitId(0), BattleEvent::BattleStart, opening));
        let r = run(s);
        assert_eq!(
            r.events
                .iter()
                .filter(|e| e.kind == "action")
                .map(|e| e.action.as_deref())
                .collect::<Vec<_>>(),
            [Some("wait"), Some("ult")]
        );
        close(state(&r, UnitId(0)).energy, 8.);
        close(r.elapsed_av, 100.);
    }
}

#[test]
fn selected_units_report_action_permission_and_control_separately() {
    use battle_core::modifiers::Property;
    for (kind, permission, expected) in [
        (StatusKind::Control, Permission::FollowUp, 11.),
        (StatusKind::Debuff, Permission::Action, 0.),
        (StatusKind::Debuff, Permission::FollowUp, 1.),
    ] {
        let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_av = 1.;
        let lock = timed_status(
            &mut s,
            "hold",
            kind,
            1,
            &[Property::Restrict(permission)],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        let probe = |condition, amount| Effect::Conditional {
            condition,
            then_effects: vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        };
        s.mechanics.register_trigger(hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![
                lock,
                Effect::WithTargets {
                    selection: TargetSelection::new(TargetSide::Opposing),
                    effects: vec![
                        probe(
                            Condition::CanAct {
                                target: Target::ContextTarget,
                            },
                            1.,
                        ),
                        probe(
                            Condition::HasStatusKind {
                                target: Target::ContextTarget,
                                kind: StatusKind::Control,
                            },
                            10.,
                        ),
                    ],
                },
            ],
        ));
        close(state(&run(s), UnitId(0)).energy, expected);
    }
}
