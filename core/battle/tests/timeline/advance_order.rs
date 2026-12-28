//! 一批同时就绪的行动轴保留拉条前的排期，后一次操作排在前一批之前。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    engine::{BattleSession, BattleStep},
    model::*,
};

fn team() -> Scenario {
    // 行动顺序为 1、2、0，和登记顺序及其倒序都不同。
    let mut s = scenario(
        vec![
            unit(UnitId(0), 50.),
            unit(UnitId(1), 200.),
            unit(UnitId(2), 100.),
        ],
        vec![vec![unit(UnitId(3), 1.)]],
    );
    s.max_actions = 3;
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("window", vec![damage(1., Target::AllEnemies)])
    });
    s
}

fn start(s: &mut Scenario, actor: usize, effect: Effect) {
    s.mechanics.register_trigger(Trigger::new(
        UnitId(actor),
        BattleEvent::BattleStart,
        vec![effect],
    ));
}

fn pull(target: Target, fraction: f64) -> Effect {
    Effect::Advance { target, fraction }
}

fn with_summons(target: Target) -> Effect {
    Effect::AdvanceWithSummons {
        target,
        excluded: vec![],
        after: None,
    }
}

fn check(s: &Scenario, ready: &[usize], turns: [usize; 3]) {
    let mut session = BattleSession::new(s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("missing opening window")
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    let order: Vec<_> = d
        .observation
        .scheduled_axes()
        .take_while(|a| a.waiting_av == Some(0.))
        .map(|a| a.id.clone())
        .collect();
    assert_eq!(
        order,
        ready
            .iter()
            .map(|&i| EventId::Unit(UnitId(i)))
            .collect::<Vec<_>>()
    );
    let id = d.id;
    session.submit(id, None).unwrap();
    let mut actual = vec![];
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        let op = match d.point {
            DecisionPoint::NormalTurn => {
                actual.push(d.observation.units[d.legal[0].actor].id);
                Some(d.legal[0].clone())
            }
            DecisionPoint::Insert => None,
            point => panic!("unexpected window {point:?}"),
        };
        session.submit(id, op).unwrap();
    }
    assert_eq!(actual, turns.map(UnitId));
}

#[test]
fn simultaneous_advances_keep_the_previous_action_order() {
    for effect in [
        pull(Target::AllAllies, 1.),
        Effect::AdvanceByTurn {
            target: Target::AllAllies,
            fraction: 1.,
        },
        Effect::MakeTargetReady {
            target: Target::AllAllies,
        },
        Effect::AdvanceAxes {
            target: Target::AllAllies,
            fraction: 1.,
            scope: AxisScope::Primary,
        },
        with_summons(Target::AllAllies),
    ] {
        let mut s = team();
        start(&mut s, 0, effect);
        check(&s, &[1, 2, 0], [1, 2, 0]);
    }
}

#[test]
fn later_advance_precedes_the_ready_group_without_duplicating_an_axis() {
    let mut s = team();
    start(&mut s, 0, pull(Target::SelfUnit, 1.));
    start(
        &mut s,
        2,
        Effect::MakeTargetReady {
            target: Target::SelfUnit,
        },
    );
    start(&mut s, 1, pull(Target::SelfUnit, 1.));
    check(&s, &[1, 2, 0], [1, 2, 0]);
    start(&mut s, 2, pull(Target::SelfUnit, 1.));
    check(&s, &[2, 1, 0], [2, 1, 0]);
    start(&mut s, 0, pull(Target::AllAllies, 1.));
    check(&s, &[2, 1, 0], [2, 1, 0]);
}

#[test]
fn partial_advance_only_groups_axes_reaching_zero() {
    let mut s = team();
    start(&mut s, 0, pull(Target::SelfUnit, 0.75));
    start(&mut s, 1, pull(Target::SelfUnit, 0.6));
    // 1 号剩 20 AV，0 号剩 50 AV，2 号剩 100 AV。
    start(&mut s, 0, pull(Target::AllAllies, 0.6));
    check(&s, &[1, 0], [1, 0, 2]);
}

#[test]
fn delayed_member_leaves_the_ready_group_and_the_next_pull_creates_a_new_one() {
    let mut s = team();
    start(&mut s, 0, pull(Target::AllAllies, 1.));
    start(&mut s, 2, pull(Target::SelfUnit, -0.1));
    check(&s, &[1, 0], [1, 0, 2]);
    start(&mut s, 2, pull(Target::SelfUnit, 0.1));
    check(&s, &[2, 1, 0], [2, 1, 0]);
}

#[test]
fn next_action_selection_and_owner_groups_use_pre_advance_ranks() {
    for together in [false, true] {
        let mut s = team();
        // 召唤物原本最快。只有按主人组提前才跟在主人的后面。
        s.mechanics.traditional_summons.push(TraditionalSummon {
            id: "helper".into(),
            owner: UnitId(2),
            speed: 300.,
            action: Action {
                kind: ActionKind::FollowUp,
                ..idle()
            },
        });
        let advance = if together {
            with_summons(Target::AllAllies)
        } else {
            Effect::AdvanceAxes {
                target: Target::AllAllies,
                fraction: 1.,
                scope: AxisScope::All,
            }
        };
        start(&mut s, 0, advance);
        start(
            &mut s,
            0,
            Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::NextAction,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 7.,
                }],
            },
        );
        let mut session = BattleSession::new(&s, 42).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!()
        };
        let ready: Vec<_> = d
            .observation
            .scheduled_axes()
            .take_while(|a| a.waiting_av == Some(0.))
            .map(|a| a.id.clone())
            .collect();
        let mut expected = [1, 2, 0].map(|i| EventId::Unit(UnitId(i))).to_vec();
        expected.insert(if together { 2 } else { 0 }, EventId::Axis("helper".into()));
        assert_eq!(ready, expected);
        close(d.observation.units[1].energy, 7.);
    }
}

#[test]
fn ties_keep_the_prior_rank_and_a_later_batch_can_overtake_unselected_axes() {
    let mut s = team();
    s.allies[2].stats.speed = s.allies[1].stats.speed;
    start(&mut s, 0, Effect::ActImmediately);
    start(
        &mut s,
        1,
        Effect::AdvanceWithSummons {
            target: Target::AllAllies,
            excluded: vec![UnitId(0)],
            after: None,
        },
    );
    check(&s, &[1, 2, 0], [1, 2, 0]);
}

#[test]
fn one_advance_applied_to_a_selection_is_one_batch() {
    for effect in [
        Effect::MakeTargetReady {
            target: Target::ContextTarget,
        },
        pull(Target::ContextTarget, 1.),
        Effect::AdvanceByTurn {
            target: Target::ContextTarget,
            fraction: 1.,
        },
        Effect::AdvanceAxes {
            target: Target::ContextTarget,
            fraction: 1.,
            scope: AxisScope::Primary,
        },
        with_summons(Target::ContextTarget),
    ] {
        let mut s = team();
        start(
            &mut s,
            0,
            Effect::WithTargets {
                selection: TargetSelection {
                    exclude_self: true,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![effect],
            },
        );
        check(&s, &[1, 2], [1, 2, 1]);
    }
}
