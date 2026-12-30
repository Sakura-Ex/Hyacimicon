//! 准备输入后的取消与面板权限。
use super::*;

fn preparation(point: DecisionPoint, permission: InputPermission) -> Scenario {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.ally_skill_points.initial = 1;
    s.allies[0].actions = vec![
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action(
                "setup",
                vec![
                    Effect::PrepareSkill {
                        max_uses_per_turn: 1,
                        count_free_sp: false,
                    },
                    Effect::Energy {
                        target: Target::SelfUnit,
                        amount: 7.,
                    },
                ],
            )
        },
        action("strike", vec![damage(40., Target::AbilityTarget)]),
    ];
    s.mechanics
        .action_input_permissions
        .entry(UnitId(0))
        .or_default()
        .insert("setup".into(), permission);
    s.max_av = 110.;
    if point == DecisionPoint::ExtraTurn {
        s.max_av = 50.;
        opening_request(&mut s, RequestKind::ExtraTurn, None);
    }
    s
}

fn assert_cancelled_after_preparation(r: &BattleResult) {
    assert_eq!(r.termination, Termination::Cancelled);
    assert_eq!(r.actions, 0);
    assert_eq!(r.ally_skill_points, 0);
    close(state(r, UnitId(0)).energy, 7.);
    close(state(r, UnitId(1)).hp, 1000.);
}

#[test]
fn stepped_player_can_cancel_before_resuming_a_prepared_turn() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        let s = preparation(point, InputPermission::Exclusive);
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        let turn = decision(&mut player, point);
        player.submit(turn.id, Some(turn.legal[0].clone())).unwrap();
        let BattleStep::Finished(r) = player.advance_cancellable(&mut || true).unwrap() else {
            panic!("resumed {point:?} despite cancellation");
        };
        assert_cancelled_after_preparation(r);
    }
}

#[test]
fn continuous_player_can_cancel_before_resuming_a_prepared_turn() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        let s = preparation(point, InputPermission::Exclusive);
        let cancel = std::cell::Cell::new(false);
        let r = BattleSession::new_player(&s, 42)
            .unwrap()
            .run_with_choices(&mut || cancel.get(), &mut |actual, ops| {
                assert_eq!(actual, point);
                cancel.set(true);
                Some(ops[0].clone())
            })
            .unwrap();
        assert_cancelled_after_preparation(&r);
    }
}

#[test]
fn automatic_ultimates_obey_the_preparation_panel() {
    use InputPermission::{Exclusive, HideCustom, Open};
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        for (panel, hp, energy) in [
            (Open, 900., 0.),
            (Exclusive, 960., 100.),
            (
                HideCustom {
                    registrant: Some(UnitId(0)),
                },
                960.,
                100.,
            ),
        ] {
            let mut s = preparation(point, panel);
            s.max_actions = 1;
            let mut ally = table().allies.remove(1);
            ally.initial_energy = 0.;
            s.allies.push(ally);
            number_enemies(&mut s);
            s.mechanics.automatic_allies.insert(UnitId(1));
            s.allies[0].actions[0].effects.push(Effect::Energy {
                target: Target::AllAllies,
                amount: 100.,
            });
            let mut player = BattleSession::new_player(&s, 42).unwrap();
            let turn = decision(&mut player, point);
            player.submit(turn.id, Some(turn.legal[0].clone())).unwrap();
            let r = finish(player);
            assert_eq!((r.actions, r.ally_skill_points), (1, 0));
            close(state(&r, UnitId(2)).hp, hp);
            close(state(&r, UnitId(1)).energy, energy);
        }
    }
}

#[test]
fn an_ultimate_only_window_keeps_the_prepared_turn() {
    for permission in [InputPermission::Exclusive, InputPermission::Open] {
        check_prepared_recharge(permission);
    }
}

fn prepared_recharge(point: DecisionPoint, permission: InputPermission) -> Scenario {
    let panel = InputPermission::HideCustom {
        registrant: Some(UnitId(1)),
    };
    let mut s = preparation(point, panel);
    s.max_actions = 2;
    s.allies.extend(table().allies.into_iter().skip(1));
    number_enemies(&mut s);
    s.allies[0].actions[1].kind = ActionKind::Skill;
    s.allies[0].actions[1].sp_cost = 1;
    s.allies[1].actions[1].sp_gain = 1;
    s.mechanics
        .action_input_permissions
        .entry(UnitId(1))
        .or_default()
        .insert("ult".into(), permission);
    s
}

fn check_prepared_recharge(permission: InputPermission) {
    let s = prepared_recharge(DecisionPoint::NormalTurn, permission);
    let mut player = BattleSession::new_player(&s, 42).unwrap();
    leave_insert(&mut player);
    let turn = decision(&mut player, DecisionPoint::NormalTurn);
    player.submit(turn.id, Some(turn.legal[0].clone())).unwrap();
    leave_insert(&mut player);
    let recharge = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&recharge), [1]);
    player
        .submit_targeted(recharge.id, recharge.legal[0].clone(), UnitId(3))
        .unwrap();
    let resumed = decision(&mut player, DecisionPoint::NormalTurn);
    assert_eq!(actor_ids(&resumed), [0]);
    close(resumed.observation.units[3].hp, 900.);
    let r = finish(player);
    assert_eq!((r.actions, r.ally_skill_points), (2, 0));
    close(state(&r, UnitId(0)).energy, 7.);
    close(state(&r, UnitId(1)).energy, 0.);
    close(state(&r, UnitId(2)).energy, 100.);
    close(state(&r, UnitId(3)).hp, 860.);
}

#[test]
fn queued_recharge_keeps_the_preparation_panel_until_the_turn_resumes() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        let mut s = prepared_recharge(point, InputPermission::Exclusive);
        s.mechanics.automatic_allies.extend([UnitId(0), UnitId(2)]);
        s.allies[2].initial_energy = 0.;
        s.allies[0].actions[0].effects.push(Effect::Energy {
            target: Target::AllAllies,
            amount: 100.,
        });
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        leave_insert(&mut player);
        let before = decision(&mut player, DecisionPoint::Insert);
        assert_eq!(actor_ids(&before), [1]);
        assert_eq!(before.observation.ally_skill_points, 1);
        player
            .submit_targeted(before.id, before.legal[0].clone(), UnitId(3))
            .unwrap();
        let r = finish(player);
        assert_eq!((r.actions, r.ally_skill_points), (2, 0), "{point:?}");
        close(state(&r, UnitId(1)).energy, 0.);
        close(state(&r, UnitId(2)).energy, 100.);
        close(state(&r, UnitId(3)).hp, 860.);
    }
}

#[test]
fn a_priority_turn_spends_and_closes_in_its_own_frame_before_selection_resumes() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        let mut s = preparation(point, InputPermission::Open);
        s.ally_skill_points.initial = 2;
        s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
        s.allies[0].actions[0].effects.push(Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some("strike".into()),
            target: Target::SelfUnit,
        });
        let by_spending = |paid, free| Effect::Conditional {
            condition: Condition::TurnRosterSpentAtLeast { amount: 1 },
            then_effects: vec![damage(paid, Target::AllEnemies)],
            else_effects: vec![damage(free, Target::AllEnemies)],
        };
        s.allies[0].actions[1].effects = vec![by_spending(40., 10.)];
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                UnitId(0),
                BattleEvent::ExtraTurnEnd,
                vec![by_spending(100., 20.)],
            )
        });

        let mut player = BattleSession::new_player(&s, 42).unwrap();
        let first = decision(&mut player, point);
        player
            .submit(first.id, Some(first.legal[0].clone()))
            .unwrap();
        let resumed = decision(&mut player, point);
        // 内层出手和结束通知都没有实付点数。外层仍有一点可用，但本回合已经准备过。
        close(resumed.observation.units[1].hp, 970.);
        assert_eq!(resumed.observation.ally_skill_points, 1);
        assert_eq!(resumed.legal.len(), 1);
        player
            .submit(resumed.id, Some(resumed.legal[0].clone()))
            .unwrap();
        let r = finish(player);
        assert_eq!(r.actions, 2);
        close(state(&r, UnitId(1)).hp, 930.);
    }
}

fn priority_strike(point: DecisionPoint) -> Scenario {
    let mut s = prepared_recharge(point, InputPermission::Open);
    s.allies[2].initial_energy = 0.;
    s.allies[0].actions[0].effects.extend([
        Effect::Energy {
            target: Target::AllAllies,
            amount: 100.,
        },
        Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some("strike".into()),
            target: Target::SelfUnit,
        },
    ]);
    s.mechanics.uninterruptible_extra_turns.insert(UnitId(0));
    s
}

fn register_before_setup(
    s: &Scenario,
    point: DecisionPoint,
    target: Option<UnitId>,
) -> BattleSession<'_> {
    let mut player = BattleSession::new_player(s, 42).unwrap();
    if point == DecisionPoint::NormalTurn {
        leave_insert(&mut player);
    }
    let turn = decision(&mut player, point);
    player.submit(turn.id, Some(turn.legal[0].clone())).unwrap();
    let recharge = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&recharge), [1]);
    assert_eq!(
        recharge.observation.ally_skill_points,
        s.ally_skill_points.initial
    );
    let op = recharge.legal[0].clone();
    if let Some(enemy) = target {
        player.submit_targeted(recharge.id, op, enemy).unwrap();
    } else {
        player.submit(recharge.id, Some(op)).unwrap();
    }
    player
}

#[test]
fn recharge_ahead_of_a_priority_turn_keeps_the_preparation_panel() {
    let point = DecisionPoint::NormalTurn;
    let mut s = priority_strike(point);
    s.mechanics.set_insert_action_priority(
        UnitId(0),
        RequestKind::ExtraTurn,
        "strike",
        InsertActionPriority::Chain,
    );
    s.mechanics
        .action_input_permissions
        .entry(UnitId(0))
        .or_default()
        .insert("strike".into(), InputPermission::Exclusive);
    let mut player = register_before_setup(&s, point, None);
    let r = match player.advance().unwrap() {
        BattleStep::Finished(r) => r,
        BattleStep::Decision(d) => panic!("unexpected {:?} for {:?}", d.point, actor_ids(d)),
    };
    assert_eq!((r.actions, r.ally_skill_points), (2, 0));
    close(state(r, UnitId(1)).energy, 0.);
    close(state(r, UnitId(2)).energy, 100.);
    close(state(r, UnitId(3)).hp, 860.);
}

#[test]
fn a_recharge_tied_with_a_priority_turn_obeys_the_revival_deadline() {
    let point = DecisionPoint::NormalTurn;
    for first in [false, true] {
        let mut s = priority_strike(point);
        s.max_av = 150.;
        s.max_actions = 1;
        s.mechanics.unit_before_cycle = first;
        s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        s.waves[0][0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 50.,
        });
        s.allies[0].actions[0]
            .effects
            .push(damage(1000., Target::AllEnemies));
        let mut player = register_before_setup(&s, point, None);
        let BattleStep::Finished(r) = player.advance().unwrap() else {
            panic!("unexpected registration at the deadline");
        };
        close(r.penalty_av, 50.);
        close(state(r, UnitId(2)).energy, 100.);
        if first {
            assert_eq!((r.actions, r.ally_skill_points), (1, 1));
            close(state(r, UnitId(1)).energy, 0.);
            close(state(r, UnitId(3)).hp, 900.);
        } else {
            assert_eq!(r.termination, Termination::AvBudgetExhausted);
            assert_eq!((r.actions, r.ally_skill_points), (0, 0));
            close(state(r, UnitId(1)).energy, 100.);
            close(state(r, UnitId(3)).hp, 1000.);
        }
    }
}

#[test]
fn an_earlier_ultimate_cannot_interrupt_an_affordable_prepared_turn() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        let mut s = priority_strike(point);
        s.ally_skill_points.initial = 2;
        s.max_actions = 1;
        let mut player = register_before_setup(&s, point, None);
        let turn = decision(&mut player, point);
        assert_eq!(actor_ids(&turn), [0]);
        assert_eq!(turn.legal[0].action, 1);
        let r = finish(player);
        assert_eq!((r.actions, r.ally_skill_points), (1, 0));
        close(state(&r, UnitId(1)).energy, 100.);
        close(state(&r, UnitId(3)).hp, 960.);
    }
}

#[test]
fn priority_turn_opens_its_own_panel_then_restores_the_prepared_selection() {
    let point = DecisionPoint::NormalTurn;
    let mut s = priority_strike(point);
    s.ally_skill_points.initial = 2;
    s.max_actions = 3;
    s.mechanics.set_insert_action_priority(
        UnitId(1),
        RequestKind::Ultimate,
        "ult",
        InsertActionPriority::Chain,
    );
    let mut player = register_before_setup(&s, point, None);
    // 优先回合已开始，原回合隐藏的队员可以在这次施放前登记。
    let before = decision(&mut player, DecisionPoint::Insert);
    assert_eq!(actor_ids(&before), [2]);
    close(before.observation.units[3].hp, 1000.);
    assert_eq!(before.observation.ally_skill_points, 1);
    player.submit(before.id, None).unwrap();
    let resumed = loop {
        let BattleStep::Decision(d) = player.advance().unwrap() else {
            panic!("missing prepared selection");
        };
        if d.point == point {
            break d.clone();
        }
        assert_eq!(d.point, DecisionPoint::Insert);
        assert_eq!(actor_ids(d), [2]);
        let id = d.id;
        player.submit(id, None).unwrap();
    };
    assert_eq!(actor_ids(&resumed), [0]);
    assert_eq!(resumed.observation.ally_skill_points, 1);
    close(resumed.observation.units[3].hp, 860.);
    let r = finish(player);
    assert_eq!((r.actions, r.ally_skill_points), (3, 0));
    close(state(&r, UnitId(2)).energy, 100.);
    close(state(&r, UnitId(3)).hp, 820.);
}

#[test]
fn stale_recharge_keeps_the_free_ultimate_on_refill_and_clears_it_on_wave_change() {
    let point = DecisionPoint::NormalTurn;
    for wave in [false, true] {
        let mut s = priority_strike(point);
        s.max_actions = 1;
        s.max_av = 100.;
        s.mechanics.unit_before_cycle = true;
        s.mechanics.register_trigger(Trigger {
            subject: None,
            uses: 1,
            ..Trigger::new(
                UnitId(1),
                BattleEvent::SkillPointsSpent,
                vec![Effect::Request {
                    kind: RequestKind::FreeUltimate,
                    action: Some("ult".into()),
                    target: Target::SelfUnit,
                }],
            )
        });
        s.allies[0].actions[0]
            .effects
            .push(damage(1000., Target::AllEnemies));
        let next = unit(UnitId(4), 1.);
        if wave {
            s.waves.push(vec![next]);
        } else {
            s.mechanics.queue_capacity = Some(1);
            s.waves[0].push(next);
        }
        let mut player = register_before_setup(&s, point, Some(UnitId(3)));
        if wave {
            // 换波撤销两个终结技和优先额外回合，原队员仍能重新登记。
            let retry = decision(&mut player, DecisionPoint::Insert);
            assert_eq!(actor_ids(&retry), [1]);
            player
                .submit(retry.id, Some(retry.legal[0].clone()))
                .unwrap();
        }
        let BattleStep::Finished(r) = player.advance().unwrap() else {
            panic!("unexpected registration before recharge, wave={wave}");
        };
        assert_eq!((r.actions, r.ally_skill_points), (1, 1));
        close(r.elapsed_av, 100.);
        close(state(r, UnitId(1)).energy, if wave { 0. } else { 100. });
        close(state(r, UnitId(2)).energy, 100.);
        close(state(r, UnitId(4)).hp, 900.);
    }
}

fn recharge_on_setup(point: DecisionPoint) -> Scenario {
    let mut s = prepared_recharge(point, InputPermission::Open);
    s.allies.pop();
    number_enemies(&mut s);
    s.allies[1].initial_energy = 0.;
    s.allies[0].actions[0].effects.push(Effect::Energy {
        target: Target::AllAllies,
        amount: 100.,
    });
    s
}

#[test]
fn registered_ultimate_waits_for_an_affordable_prepared_skill() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        for automatic in [false, true] {
            let mut s = recharge_on_setup(point);
            s.max_actions = 1;
            s.ally_skill_points.initial = 2;
            if automatic {
                s.mechanics.automatic_allies.insert(UnitId(1));
            }
            let mut player = BattleSession::new_player(&s, 42).unwrap();
            let start = decision(&mut player, point);
            player
                .submit(start.id, Some(start.legal[0].clone()))
                .unwrap();
            if !automatic {
                let register = decision(&mut player, point);
                assert_eq!(actor_ids(&register), [0, 1]);
                player
                    .submit(register.id, Some(register.legal[1].clone()))
                    .unwrap();
            }
            let turn = decision(&mut player, point);
            assert_eq!(actor_ids(&turn), [0]);
            close(turn.observation.units[2].hp, 1000.);
            #[cfg(feature = "diagnostics")]
            assert_eq!(
                player
                    .interval_events()
                    .unwrap()
                    .iter()
                    .filter(|event| event.kind == "request_queued")
                    .count(),
                1
            );
            let r = finish(player);
            assert_eq!((r.actions, r.ally_skill_points), (1, 0));
            close(state(&r, UnitId(1)).energy, 100.);
            close(state(&r, UnitId(2)).hp, 960.);
        }
    }
}

#[test]
fn a_lone_automatic_recharge_rechecks_the_cost_after_preparation() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        for (cost, actions, remaining, hp) in [(1, 2, 0, 860.), (2, 1, 1, 900.)] {
            let mut s = recharge_on_setup(point);
            s.allies[0].actions[1].sp_cost = cost;
            s.mechanics.automatic_allies.insert(UnitId(1));
            let r = finish(BattleSession::new_player(&s, 42).unwrap());
            assert_eq!((r.actions, r.ally_skill_points), (actions, remaining));
            close(state(&r, UnitId(1)).energy, 0.);
            close(state(&r, UnitId(2)).hp, hp);
        }
    }
}

#[test]
fn the_only_recharge_can_be_declined_or_cancelled_before_payment() {
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        let mut s = recharge_on_setup(point);
        if point == DecisionPoint::NormalTurn {
            s.max_av = 100.;
            s.mechanics.unit_before_cycle = true;
        }
        let mut player = BattleSession::new_player(&s, 42).unwrap();
        let turn = decision(&mut player, point);
        player.submit(turn.id, Some(turn.legal[0].clone())).unwrap();
        let insert = decision(&mut player, DecisionPoint::Insert);
        assert_eq!(actor_ids(&insert), [1]);
        let mut fork = player.fork().unwrap();
        player.submit(insert.id, None).unwrap();
        let BattleStep::Finished(declined) = player.advance().unwrap() else {
            panic!("repeated a declined recharge");
        };
        assert_eq!(declined.termination, Termination::AvBudgetExhausted);
        fork.submit(insert.id, Some(insert.legal[0].clone()))
            .unwrap();
        let BattleStep::Finished(cancelled) = fork.advance_cancellable(&mut || true).unwrap()
        else {
            panic!("expected cancellation before recharge");
        };
        assert_eq!(cancelled.termination, Termination::Cancelled);
        for r in [declined, cancelled] {
            assert_eq!((r.actions, r.ally_skill_points), (0, 0));
            close(state(r, UnitId(1)).energy, 100.);
            close(state(r, UnitId(2)).hp, 1000.);
        }
    }
}

#[test]
fn retargeted_recharge_keeps_the_turn_owner_across_an_extra_turn() {
    use DecisionPoint::{ExtraTurn, Insert, NormalTurn};
    for point in [NormalTurn, ExtraTurn] {
        for interrupt in [false, true] {
            let mut s = recharge_on_setup(point);
            s.max_actions = 3;
            s.waves[0].push(unit(UnitId(3), 1.));
            s.allies[0].actions[0]
                .effects
                .push(damage(1000., Target::AbilityTarget));
            s.allies[1].initial_energy = 100.;
            s.allies[1].actions[1].effects.push(Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: Target::SelfUnit,
            });
            if interrupt {
                s.mechanics.uninterruptible_extra_turns.insert(UnitId(1));
            }
            let mut player = BattleSession::new_player(&s, 42).unwrap();
            leave_insert(&mut player);
            let turn = decision(&mut player, point);
            player
                .submit_targeted(turn.id, turn.legal[0].clone(), UnitId(2))
                .unwrap();
            // 准备击倒首个目标，原登记作废后仍可在同一面板改选。
            for target in [UnitId(2), UnitId(3)] {
                let d = decision(&mut player, Insert);
                assert_eq!(actor_ids(&d), [1]);
                close(d.observation.units[1].energy, 100.);
                player
                    .submit_targeted(d.id, d.legal[0].clone(), target)
                    .unwrap();
            }
            let mut turns = [(point, 0), (ExtraTurn, 1)];
            if interrupt {
                turns.reverse();
            }
            for (expected, actor) in turns {
                let d = decision(&mut player, expected);
                assert_eq!(actor_ids(&d), [actor], "{point:?} interrupt={interrupt}");
                player.submit(d.id, Some(d.legal[0].clone())).unwrap();
            }
            let r = finish(player);
            assert_eq!((r.actions, r.ally_skill_points), (3, 0));
            close(state(&r, UnitId(3)).hp, 860.);
        }
    }
}

fn assist_scene(point: DecisionPoint, panel: InputPermission, skill: InputPermission) -> Scenario {
    let mut s = preparation(point, panel);
    s.ally_skill_points.initial = 2;
    s.allies.extend(table().allies.into_iter().skip(1));
    number_enemies(&mut s);
    s.allies[1].actions.push(Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action("assist", vec![damage(10., Target::AllEnemies)])
    });
    s.mechanics.assist_skills.insert(
        UnitId(1),
        AssistSkill {
            action: "assist".into(),
            charges: "charges".into(),
            flag_turns: "flag".into(),
            self_use: "self".into(),
            partner_index: "partner".into(),
            partners: vec![UnitId(0)],
            user_energy: 4.,
            ..Default::default()
        },
    );
    s.mechanics
        .dynamic_values
        .insert(UnitId(1), [("charges".into(), 1.)].into());
    s.mechanics
        .action_input_permissions
        .entry(UnitId(1))
        .or_default()
        .insert("assist".into(), skill);
    s
}

#[test]
fn assist_registration_respects_both_the_users_preparation_and_the_casters_skill() {
    use InputPermission::{Exclusive, HideCustom, Open};
    let caster = HideCustom {
        registrant: Some(UnitId(1)),
    };
    let teammate = HideCustom {
        registrant: Some(UnitId(2)),
    };
    for point in [DecisionPoint::NormalTurn, DecisionPoint::ExtraTurn] {
        for (panel, skill, expected) in [
            (Open, Open, &[1, 2][..]),
            (Exclusive, Open, &[]),
            (caster, Open, &[1]),
            (Open, Exclusive, &[]),
            (Open, teammate, &[2]),
            (caster, teammate, &[]),
            (teammate, teammate, &[2]),
        ] {
            let s = assist_scene(point, panel, skill);
            let mut player = BattleSession::new_player(&s, 42).unwrap();
            leave_insert(&mut player);
            let turn = decision(&mut player, point);
            let setup = turn.legal.iter().find(|op| op.actor == 0 && op.action == 0);
            player.submit(turn.id, setup.cloned()).unwrap();
            let resumed = loop {
                let BattleStep::Decision(d) = player.advance().unwrap() else {
                    panic!("missing {point:?} after preparation");
                };
                if d.point != DecisionPoint::Insert {
                    assert_eq!(d.point, point);
                    break d.clone();
                }
                let id = d.id;
                player.submit(id, None).unwrap();
            };
            let assist = resumed
                .legal
                .iter()
                .find(|op| op.actor == 1 && op.action == 2);
            player.submit(resumed.id, assist.cloned()).unwrap();
            if !expected.is_empty() {
                let before = decision(&mut player, DecisionPoint::Insert);
                assert_eq!(
                    actor_ids(&before),
                    expected,
                    "{point:?} {panel:?} {skill:?}"
                );
                close(before.observation.units[3].hp, 1000.);
                player.submit(before.id, None).unwrap();
            }
            let after = decision(&mut player, DecisionPoint::Insert);
            close(after.observation.units[3].hp, 990.);
            assert_eq!(actor_ids(&after), [1, 2]);
            let r = finish(player);
            assert_eq!((r.actions, r.ally_skill_points), (1, 0));
            close(state(&r, UnitId(0)).energy, 11.);
        }
    }
}
