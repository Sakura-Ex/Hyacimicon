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
