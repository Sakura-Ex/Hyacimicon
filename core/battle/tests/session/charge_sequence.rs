//! 蓄力和释放都在一次终结技内完成，按剩余段数与蓄力值验证进展。
use crate::common::*;
use battle_core::variables::VariableRegistrar;
use battle_core::{
    batch::{run_batch, BatchRequest},
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

fn change(key: &str, amount: f64) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Add {
            left: Box::new(Expression::Variable { key: key.into() }),
            right: Box::new(Expression::Constant { value: amount }),
        },
        target: Target::SelfUnit,
    }
}

fn sequence(remaining: f64) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.initial_energy = 100.;
    hero.actions.extend([
        Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ultimate", vec![])
        },
        Action {
            kind: ActionKind::FollowUp,
            ..action(
                "charge",
                vec![change("remaining", -1.), change("stored", 1.)],
            )
        },
        Action {
            kind: ActionKind::FollowUp,
            ..action(
                "release",
                vec![change("stored", -1.), damage(10., Target::AllEnemies)],
            )
        },
    ]);
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    let remaining = s
        .mechanics
        .variables_for(UnitId(0))
        .variable("remaining", remaining)
        .unwrap();
    let resource = s
        .mechanics
        .variables_for(UnitId(0))
        .variable("stored", 0.)
        .unwrap();
    s.mechanics.charge_sequences.insert(
        UnitId(0),
        ChargeSequence {
            ultimate: "ultimate".into(),
            charge: "charge".into(),
            release: "release".into(),
            remaining,
            resource,
            release_at: 1,
            finish: vec![damage(1., Target::AllEnemies)],
        },
    );
    s
}

fn choose(
    session: &mut BattleSession<'_>,
    point: DecisionPoint,
    slot: usize,
) -> Result<(), String> {
    let BattleStep::Decision(d) = session.advance()? else {
        panic!("missing {point:?}")
    };
    assert_eq!(d.point, point);
    let (id, op) = (
        d.id,
        d.legal.iter().find(|op| op.action == slot).unwrap().clone(),
    );
    session.submit(id, Some(op))
}

fn locked_combo() -> Scenario {
    let mut s = sequence(1.);
    let rule = s.mechanics.charge_sequences.remove(&UnitId(0)).unwrap();
    let step = vec![change("remaining", -1.), damage(10., Target::AbilityTarget)];
    s.allies[0].actions[2].effects = step.clone();
    s.allies[0].actions[3].effects = step;
    s.mechanics.combo_sequences.insert(
        UnitId(0),
        ComboSequence {
            ultimate: rule.ultimate,
            broken: rule.charge,
            intact: rule.release,
            remaining: rule.remaining,
            finish: vec![damage(1., Target::AbilityTarget)],
        },
    );
    s
}

#[test]
fn revival_during_a_child_closes_the_sequence_without_a_new_choice_or_finisher() {
    for mut s in [sequence(2.), locked_combo()] {
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        // 子动作在扣段数前换命。已执行的 7 点伤害有效，新生命不承担旧动作的进度检查。
        for child in &mut s.allies[0].actions[2..] {
            child.effects = vec![
                damage(7., Target::AllEnemies),
                Effect::ConsumeHp {
                    target: Target::SelfUnit,
                    cost: HpCost::Max { ratio: 1. },
                    minimum_hp: 0.,
                },
            ];
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        choose(&mut session, DecisionPoint::Insert, 1).unwrap();
        choose(&mut session, DecisionPoint::SegmentTarget, 2).unwrap();
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        for result in [session.into_result().unwrap(), simulate(&s, 42).unwrap()] {
            assert_eq!(result.actions, 1);
            close(state(&result, UnitId(0)).energy, 0.);
            close(state(&result, UnitId(0)).hp, 500.);
            close(state(&result, UnitId(1)).hp, 993.);
        }
    }
}

#[test]
fn combo_locks_the_chosen_enemy_once_for_the_whole_sequence() {
    let mut s = locked_combo();
    s.waves[0].push(unit(UnitId(2), 1.));
    let mut session = BattleSession::new_player(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!()
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    let (id, op) = (d.id, d.legal[0].clone());
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [UnitId(1), UnitId(2)]
    );
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    choose(&mut session, DecisionPoint::SegmentTarget, 2).unwrap();
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let manual = session.into_result().unwrap();
    let auto = simulate(&s, 42).unwrap();
    for (result, hit, missed) in [
        (&manual, UnitId(2), UnitId(1)),
        (&auto, UnitId(1), UnitId(2)),
    ] {
        close(state(result, hit).hp, 989.);
        close(state(result, missed).hp, 1000.);
        close(state(result, UnitId(0)).energy, 0.);
    }
}

#[test]
fn combo_needs_a_legal_center_before_payment_but_charge_can_start_without_one() {
    for (mut s, locks) in [(locked_combo(), true), (sequence(1.), false)] {
        let hide = restrict_turn(
            &mut s,
            "hide",
            Permission::PrimaryTarget,
            Target::AllEnemies,
            None,
        );
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![hide],
        ));
        let mut b = BattleSession::new_player(&s, 42).unwrap();
        let BattleStep::Decision(d) = b.advance().unwrap() else {
            panic!()
        };
        assert_eq!(d.legal.iter().any(|op| op.action == 1), !locks);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, if locks { 1000. } else { 989. });
        close(state(&r, UnitId(0)).energy, if locks { 100. } else { 0. });
    }
}

#[test]
fn release_cannot_replenish_the_remaining_charges() {
    let mut s = sequence(2.);
    s.allies[0].actions[3].effects = vec![change("stored", -1.), change("remaining", 1.)];
    let mut session = BattleSession::new(&s, 42).unwrap();
    choose(&mut session, DecisionPoint::Insert, 1).unwrap();
    choose(&mut session, DecisionPoint::SegmentTarget, 2).unwrap();
    let error = choose(&mut session, DecisionPoint::SegmentTarget, 3).unwrap_err();
    assert!(
        error.contains("release increased remaining charges"),
        "{error}"
    );
    assert_eq!(session.advance().unwrap_err(), error);
}

#[test]
fn paused_and_forked_sequences_consume_one_payment_and_finish_once() {
    for (mut s, choices) in [(sequence(2.), &[2, 3, 2][..]), (locked_combo(), &[2][..])] {
        let actor = UnitId(0);
        let observer = UnitId(1);
        s.allies[0].actions[1].energy_gain = 5.;
        for (event, amount) in [
            (BattleEvent::ActionStart, 1.),
            (BattleEvent::EnergySpent, 3.),
            (BattleEvent::ActionEnd, 9.),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(actor.into()),
                ..Trigger::new(
                    observer,
                    event,
                    vec![Effect::Energy {
                        target: Target::SelfUnit,
                        amount,
                    }],
                )
            });
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        choose(&mut session, DecisionPoint::Insert, 1).unwrap();
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let mut fork = session.fork().unwrap();
        for branch in [&mut session, &mut fork] {
            for &slot in choices {
                choose(branch, DecisionPoint::SegmentTarget, slot).unwrap();
            }
            assert!(matches!(branch.advance().unwrap(), BattleStep::Finished(_)));
        }
        for result in [
            session.into_result().unwrap(),
            fork.into_result().unwrap(),
            simulate(&s, 42).unwrap(),
        ] {
            assert_eq!(result.actions, 1);
            close(state(&result, actor).energy, 5.);
            close(state(&result, observer).energy, 13.);
        }
    }
}

#[test]
fn all_segments_and_the_final_release_share_one_action() {
    let s = sequence(2.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    choose(&mut session, DecisionPoint::Insert, 1).unwrap();
    for index in [2, 3, 2] {
        choose(&mut session, DecisionPoint::SegmentTarget, index).unwrap();
    }
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    for result in [session.into_result().unwrap(), simulate(&s, 42).unwrap()] {
        assert_eq!(
            (result.actions, result.termination),
            (1, Termination::ActionLimit)
        );
        close(state(&result, UnitId(0)).energy, 0.);
        close(
            state(&result, UnitId(0)).dynamic_values[&"remaining".into()],
            0.,
        );
        close(
            state(&result, UnitId(0)).dynamic_values[&"stored".into()],
            0.,
        );
        close(state(&result, UnitId(1)).hp, 979.);
    }
}

#[test]
fn a_released_hit_supplies_the_chase_target_even_when_the_outer_ultimate_is_empty() {
    for (remaining, choices) in [(1., &[2][..]), (2., &[2, 3, 2][..])] {
        let mut s = sequence(remaining);
        s.max_actions = 2;
        let mut hunter = unit(UnitId(1), 1.);
        hunter.actions.push(Action {
            kind: ActionKind::FollowUp,
            ..action("chase", vec![damage(100., Target::AbilityTarget)])
        });
        s.allies.push(hunter);
        crate::common::number_enemies(&mut s);
        s.waves[0][0].initial_hp = 500.;
        s.waves[0].push(unit(UnitId(3), 1.));
        s.mechanics
            .charge_sequences
            .get_mut(&UnitId(0))
            .unwrap()
            .finish
            .clear();
        s.allies[0].actions[3].effects = vec![
            change("stored", -1.),
            Effect::SelectNextEnemy {
                target: Target::EnemyLowestHp,
            },
            damage(10., Target::AbilityTarget),
        ];
        s.mechanics.triggers.push(Trigger {
            owner: UnitId(1).into(),
            subject: Some(UnitId(0).into()),
            event: BattleEvent::AfterAttack,
            action: None,
            uses: 0,
            effects: vec![Effect::RequestFollowUpOnAllyAttack {
                action: "chase".into(),
            }],
            expires_on: None,
            duration: 0,
        });
        for event in [BattleEvent::AfterAttack, BattleEvent::AttackCompleted] {
            s.mechanics.triggers[0].event = event;
            for seed in 0..8 {
                let mut session = BattleSession::new(&s, seed).unwrap();
                choose(&mut session, DecisionPoint::Insert, 1).unwrap();
                for &index in choices {
                    choose(&mut session, DecisionPoint::SegmentTarget, index).unwrap();
                }
                while let BattleStep::Decision(d) = session.advance().unwrap() {
                    assert_eq!(d.point, DecisionPoint::Insert);
                    let id = d.id;
                    session.submit(id, None).unwrap();
                }
                for r in [session.into_result().unwrap(), simulate(&s, seed).unwrap()] {
                    close(state(&r, UnitId(2)).hp, 400. - 10. * remaining);
                    close(state(&r, UnitId(3)).hp, 1000.);
                }
            }
        }
    }
}

#[test]
fn a_long_but_decreasing_sequence_still_obeys_the_schedule_budget() {
    let mut s = sequence(6000.);
    s.allies[0].actions[3].effects.truncate(1);
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("scheduling budget"), "{error}");
}

#[test]
fn invalid_release_is_rejected_in_batch_and_at_forced_completion() {
    for remaining in [2., 1.] {
        let mut s = sequence(remaining);
        // 剩一次时直接触发尾段释放，剩两次时由自动策略选择释放。
        s.allies[0].actions[3].effects = vec![change("stored", -1.), change("remaining", 1.)];
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("release increased remaining charges"),
            "{error}"
        );
        let batch = run_batch(
            &s,
            &BatchRequest {
                trials: 2,
                seed: 42,
            },
            &mut || false,
        )
        .unwrap_err();
        assert!(
            batch.contains("release increased remaining charges"),
            "{batch}"
        );

        s.allies[0].actions[3].effects = vec![change("stored", 0.)];
        let error = simulate(&s, 42).unwrap_err();
        assert!(error.contains("release consumed no resource"), "{error}");
    }
}

#[test]
fn a_fork_can_cancel_at_an_unsubmitted_segment_without_changing_the_parent() {
    let s = sequence(2.);
    let mut parent = BattleSession::new(&s, 42).unwrap();
    choose(&mut parent, DecisionPoint::Insert, 1).unwrap();
    choose(&mut parent, DecisionPoint::SegmentTarget, 2).unwrap();
    assert!(matches!(parent.advance().unwrap(), BattleStep::Decision(_)));
    let mut child = parent.fork().unwrap();
    let BattleStep::Finished(cancelled) = child.advance_cancellable(&mut || true).unwrap() else {
        panic!("cancellation did not finish the fork");
    };
    assert_eq!(
        (cancelled.actions, cancelled.termination),
        (1, Termination::Cancelled)
    );
    close(
        state(cancelled, UnitId(0)).dynamic_values[&"stored".into()],
        1.,
    );
    choose(&mut parent, DecisionPoint::SegmentTarget, 3).unwrap();
    choose(&mut parent, DecisionPoint::SegmentTarget, 2).unwrap();
    let BattleStep::Finished(done) = parent.advance().unwrap() else {
        panic!("unexpected segment")
    };
    assert_eq!(done.termination, Termination::ActionLimit);
    close(state(done, UnitId(1)).hp, 979.);
}

#[test]
fn sequence_requires_a_unique_child_in_its_owners_table() {
    for duplicate in [false, true] {
        let mut s = sequence(2.);
        let release = s.allies[0].actions[3].clone();
        s.waves[0][0].actions.push(release.clone());
        if duplicate {
            s.allies[0].actions.push(release);
        } else {
            s.allies[0].actions.remove(3);
        }
        assert!(
            matches!(BattleSession::new(&s, 42), Err(e) if e.contains("sequence action") && e.contains("release"))
        );
    }
}

#[test]
fn unknown_modifier_for_a_bound_action_is_rejected_at_setup() {
    let mut s = sequence(2.);
    s.mechanics.action_modifier_requirements.insert(
        UnitId(0),
        [("ultimate".into(), ("undeclared".into(), true))].into(),
    );
    assert!(matches!(BattleSession::new(&s,42),Err(e) if e.contains("undeclared")));
}

#[test]
fn combo_setup_can_choose_a_local_target_without_rebinding_later_steps() {
    let mut s = locked_combo();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.waves[0][0].initial_hp = 400.;
    s.allies[0].actions[1].effects = vec![
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(2., Target::AbilityTarget),
    ];
    let mut session = BattleSession::new_player(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected the ultimate to be available");
    };
    let (id, op) = (d.id, d.legal[0].clone());
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    choose(&mut session, DecisionPoint::SegmentTarget, 2).unwrap();
    let BattleStep::Finished(result) = session.advance().unwrap() else {
        panic!("expected the combo to finish");
    };
    assert_eq!(state(result, UnitId(1)).hp, 398.);
    assert_eq!(state(result, UnitId(2)).hp, 989.);
}

#[test]
fn a_child_reselection_cannot_redirect_the_locked_combo_finish() {
    let mut s = locked_combo();
    s.waves[0][0].initial_hp = 10.;
    s.waves[0].push(unit(UnitId(2), 1.));
    for step in &mut s.allies[0].actions[2..] {
        step.effects.push(Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        });
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, UnitId(1)).hp, 0.);
    assert_eq!(state(&r, UnitId(2)).hp, 1000.);
}

#[test]
fn a_lethal_opening_keeps_the_combo_center_until_settlement() {
    let mut s = locked_combo();
    s.allies[0].actions[1].effects = vec![
        Effect::OpenDeathWindow,
        damage(1000., Target::AbilityTarget),
    ];
    war_buff(&mut s, "late", &[]);
    let child = vec![
        change("remaining", -1.),
        Effect::ApplyModifier {
            id: "late".into(),
            target: Target::AbilityTarget,
            stacks: Expression::Constant { value: 1. },
            options: Box::new(ModifierOptions {
                include_pending_death: true,
                on_success: vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 3.,
                }],
                ..Default::default()
            }),
        },
    ];
    for action in &mut s.allies[0].actions[2..] {
        action.effects = child.clone();
    }
    s.mechanics
        .combo_sequences
        .get_mut(&UnitId(0))
        .unwrap()
        .finish = vec![
        Effect::CloseDeathWindow,
        Effect::Energy {
            target: Target::SelfUnit,
            amount: 5.,
        },
    ];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::Kill,
        vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 7.,
        }],
    ));
    let result = simulate(&s, 11).unwrap();
    close(state(&result, UnitId(0)).energy, 15.);
    assert!(!state(&result, UnitId(1)).alive);
}
