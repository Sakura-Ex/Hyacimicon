//! 阿哈时刻按每次独立提前的结果参与同刻排序。
use super::*;

fn moment_team() -> Scenario {
    let mut s = team();
    s.max_actions = 1;
    s.allies[1].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("perform", vec![damage(25., Target::AllEnemies)])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 100.,
        base_damage: 1.,
        performers: vec![AhaPerformer {
            owner: UnitId(1),
            number: 1,
            action: "perform".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    s
}

fn moment() -> EventId {
    EventId::Axis("elation/aha_moment".into())
}

fn advance(fraction: f64) -> Effect {
    Effect::AdvanceMoment { fraction }
}

#[test]
fn last_positive_advance_wins_even_when_the_moment_was_ready() {
    for (previous, last) in [(0., 1.), (0.5, 0.5), (1., 0.5)] {
        let mut s = moment_team();
        start(&mut s, 2, advance(previous));
        start(&mut s, 0, pull(Target::AllAllies, 1.));
        start(&mut s, 2, advance(last));
        let [a, b, c] = [1, 2, 0].map(|i| EventId::Unit(UnitId(i)));
        let r = check_axes(&s, 42, &[moment(), a, b, c], []);
        close(state(&r, UnitId(3)).hp, 975.);
        s.allies[0].actions.pop();
        let auto = battle_core::engine::simulate(&s, 42).unwrap();
        close(state(&auto, UnitId(3)).hp, 975.);
    }
}

#[test]
fn zero_fraction_does_not_reorder_and_partial_advance_preserves_the_remaining_wait() {
    let mut s = moment_team();
    start(&mut s, 2, advance(1.));
    start(&mut s, 2, Effect::ActImmediately);
    start(&mut s, 2, advance(0.));
    let r = check_axes(&s, 42, &[EventId::Unit(UnitId(2)), moment()], [2]);
    close(state(&r, UnitId(3)).hp, 1000.);

    let mut s = moment_team();
    s.max_actions = 2;
    start(&mut s, 2, Effect::ActImmediately);
    start(&mut s, 2, advance(0.75));
    let r = check(&s, &[2], [2]);
    close(r.elapsed_av, 25.);
    close(state(&r, UnitId(3)).hp, 975.);
}

#[test]
fn after_callback_pulls_the_moment_ahead_of_the_registered_group() {
    let mut s = moment_team();
    indexed_marker(&mut s, None);
    start(
        &mut s,
        0,
        selected(
            TargetSelection::new(TargetSide::Friendly),
            marked(Target::ContextTarget),
        ),
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(UnitId(0), BattleEvent::BuffApplied, vec![advance(1.)])
    });
    let [a, b, c] = [1, 2, 0].map(|i| EventId::Unit(UnitId(i)));
    let r = check_axes(&s, 42, &[moment(), a, b, c], []);
    close(state(&r, UnitId(3)).hp, 975.);
}

#[test]
fn natural_ties_after_a_moment_use_registration_order_again() {
    let mut s = moment_team();
    s.max_actions = 3;
    s.allies[0].stats.speed = 100.;
    s.allies[1].stats.speed = 100.;
    start(&mut s, 2, advance(1.));
    let r = check_axes(&s, 42, &[moment()], [0, 1]);
    close(r.elapsed_av, 100.);
    close(state(&r, UnitId(3)).hp, 975.);
}
