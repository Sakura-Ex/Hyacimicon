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
