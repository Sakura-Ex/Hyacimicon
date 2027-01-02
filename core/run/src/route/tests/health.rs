use super::*;

#[test]
fn combat_writes_hp_and_ends_the_route_at_zero() {
    for (hp, progress, after) in [(12, 85.0, 5), (7, 85.01, 1), (7, 85.0, 0), (7, 100.0, 7)] {
        let mut run = crate::tests::state();
        run.set_health(crate::Health {
            current: hp,
            maximum: 100,
        });
        crate::tests::place_front(&mut run);
        let mut route = RouteProgress::default();
        route.complete_node(&mut run, |_| 0).unwrap();
        route.complete_node(&mut run, |_| 0).unwrap();
        route.complete_investment(&mut run, |_| 0).unwrap();
        route.start_battle(&run).unwrap();
        let (_, change) = route
            .finish_node(
                &mut run,
                NodeOutcome::Combat {
                    result: if progress == 100.0 {
                        NodeResult::Win
                    } else {
                        NodeResult::Loss
                    },
                    progress_percent: progress,
                },
                |_| 0,
            )
            .unwrap();
        assert_eq!(run.health().current, after);
        if after == 0 {
            assert_eq!(
                (change, route.stage()),
                (RouteChange::Finished, RouteStage::Finished)
            );
        } else {
            assert_eq!(change, RouteChange::Entered(ROUTE[3]));
        }
    }
}

#[test]
fn final_boss_recovery_needs_a_full_round_and_victory() {
    for (unlocked, av, result, expected) in [
        (true, 99, NodeResult::Win, 35),
        (true, 100, NodeResult::Win, 75),
        (true, 100, NodeResult::Loss, 35),
        (false, 100, NodeResult::Win, 35),
    ] {
        let mut run = crate::tests::state();
        run.account.great_victory = unlocked;
        run.set_health(crate::Health {
            current: 35,
            maximum: 100,
        });
        crate::tests::place_front(&mut run);
        let mut route = RouteProgress {
            index: ROUTE.len() - 1,
            ..Default::default()
        };
        assert_eq!(route.required_stats(&run).remaining_av, unlocked);
        route.start_battle(&run).unwrap();
        route
            .finish_node_with_stats(
                &mut run,
                NodeOutcome::Combat {
                    result,
                    progress_percent: 100.0,
                },
                session::BattleStats {
                    remaining_av: av,
                    ..Default::default()
                },
                |_| 0,
            )
            .unwrap();
        assert_eq!(run.health().current, expected);
    }
}

#[test]
fn claims_pay_once_on_crossing_before_healing() {
    let mut run = crate::tests::state();
    run.account.claims_business = true;
    run.set_health(crate::Health {
        current: 55,
        maximum: 100,
    });
    assert_eq!(
        crate::effect::CombatHealth::preview(&run, 5, 0, 0).commit(&mut run),
        0
    );
    assert_eq!(
        crate::effect::CombatHealth::preview(&run, 1, 5, 0).commit(&mut run),
        5
    );
    assert_eq!(run.health().current, 54);
    assert_eq!(
        crate::effect::CombatHealth::preview(&run, 6, 0, 0).commit(&mut run),
        0
    );
}

#[test]
fn insurance_is_spent_only_after_healing_and_only_once() {
    let mut run = crate::tests::state();
    run.set_health(crate::Health {
        current: 5,
        maximum: 10,
    });
    run.set_health_bonuses(true, true);
    run.set_investment_loss_multiplier(2);
    crate::effect::CombatHealth::preview(&run, 3, 0, 0).commit(&mut run);
    assert_eq!((run.health().current, run.insurance_available()), (1, true));
    crate::effect::CombatHealth::preview(&run, 3, 0, 0).commit(&mut run);
    assert_eq!(
        (run.health().current, run.insurance_available()),
        (1, false)
    );
    crate::effect::CombatHealth::preview(&run, 3, 0, 0).commit(&mut run);
    assert_eq!(run.health().current, 0);
}

#[test]
fn assassin_loss_is_flat_even_with_an_investment_and_precedes_healing_and_insurance() {
    let mut run = crate::simulation::s2_fixture();
    run.set_investment_loss_multiplier(2);
    run.set_health_bonuses(true, true);
    let _ = crate::effect::CombatHealth::preview(&run, 5, 0, 3).commit(&mut run);
    assert_eq!(run.health().current, 86);
    let _ = crate::effect::CombatHealth::preview(&run, 0, 0, 43).commit(&mut run);
    assert_eq!(run.health().current, 2);
    assert!(run.insurance_available());
    let _ = crate::effect::CombatHealth::preview(&run, 0, 0, 2).commit(&mut run);
    assert_eq!(run.health().current, 1);
    assert!(!run.insurance_available());
    let _ = crate::effect::CombatHealth::preview(&run, 0, 0, u32::MAX).commit(&mut run);
    assert_eq!(run.health().current, 0);
}

#[test]
fn plane_rates_and_special_node_thresholds_use_actual_progress() {
    use crate::Difficulty as D;
    assert_eq!(ROUTE[6].hp_loss(24.99, D::A3), 13);
    assert_eq!(ROUTE[6].hp_loss(24.99, D::A4), 26);
    assert_eq!(ROUTE[6].hp_loss(25.0, D::A4), 13);
    assert_eq!(ROUTE[8].hp_loss(32.99, D::A2), 17);
    assert_eq!(ROUTE[8].hp_loss(32.99, D::A3), 34);
    assert_eq!(ROUTE[8].hp_loss(33.0, D::A3), 17);
    assert_eq!(ROUTE[9].hp_loss(50.0, D::A5), 18);
    assert_eq!(ROUTE[15].hp_loss(50.0, D::A5), 23);
    assert_eq!(ROUTE[16].hp_loss(50.0, D::A5), 25);
}
