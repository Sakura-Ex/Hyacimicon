use super::*;

#[test]
fn deferred_choices_keep_their_quality_and_lock_refresh() {
    for number in [205301, 305001] {
        let (mut run, mut route) = selected(number);
        use InvestmentQuality::{Gold, Prismatic};
        let (nodes, quality, coins) = if number == 205301 {
            (5, Gold, 100)
        } else {
            (4, Prismatic, 103)
        };
        assert_eq!(run.economy.coins(), coins);
        assert_eq!(route.scheduled_choices.len(), 1);
        assert_eq!(
            route.scheduled_choices[0].due,
            route.entered_nodes() + nodes
        );
        route.entered_nodes += nodes;
        route.resolve_choices(&mut run, RouteStage::NodeEntered, |_| 0);
        assert!(route.investment_refresh_locked());
        assert_eq!(
            route.investment_requirements().unwrap().qualities,
            [quality; 3]
        );
    }
}

#[test]
fn spotlight_changes_and_free_rerolls_are_independent() {
    let (run, _) = selected(205001);
    assert_eq!(
        (
            run.spotlights.extra_changes(),
            run.spotlights.free_refreshes()
        ),
        (1, 10)
    );
}

#[test]
fn free_refreshes_cover_the_selected_planes() {
    for number in [205101, 205102] {
        let id = InvestmentId::from_id(number).unwrap();
        let plane = first_plane(id);
        let (run, mut route) = selected(number);
        use crate::{
            route::session::{Decision, MatchSession},
            spotlight::{Round, SpotlightMode, SpotlightOption},
        };
        let n = if plane == 1 { 3 } else { 6 };
        assert_eq!(run.spotlights.free_refreshes(), n);
        let option = |id| SpotlightOption {
            id,
            difficulty: 0,
            bonuses: Default::default(),
        };
        route.index = 8;
        let mut session = MatchSession::new(run, route).unwrap();
        let mut round =
            Round::open(&mut session, SpotlightMode::Boss, [option(1), option(2)]).unwrap();
        assert!(
            round
                .refresh(session.preparation().unwrap(), 0, option(2))
                .is_err()
        );
        for i in 0..=n {
            let Decision::Spotlights { price, .. } = round.decision() else {
                unreachable!()
            };
            assert_eq!(price, u32::from(i == n));
            round
                .refresh(session.preparation().unwrap(), 0, option(3 + i))
                .unwrap();
        }
        let r = session.run();
        assert_eq!(
            (
                r.economy.coins(),
                r.spotlights.free_refreshes(),
                r.free_shop_refreshes()
            ),
            (99, 0, n + 1)
        );
    }
}

#[test]
fn retiring_both_spotlights_reopens_the_slots() {
    let (mut run, route) = selected(104101);
    use crate::{
        route::session::MatchSession,
        spotlight::{Round, SpotlightMode, SpotlightOption},
    };
    assert_eq!(
        (
            run.spotlights.owned().count(),
            run.spotlight_difficulty(),
            run.spotlights.vacancies(),
            run.spotlights.extra_changes()
        ),
        (0, 0, 2, 2)
    );
    assert_eq!(run.spotlights.history().len(), 2);
    for i in 0..2 {
        let h = run.spotlights.history()[i].handle;
        assert!(!run.set_effect_active(h, true));
    }
    let target = run.board.front()[0].unwrap();
    let mut session = MatchSession::new(run, route).unwrap();
    let options = [1, 2].map(|id| SpotlightOption {
        id,
        difficulty: 1,
        bonuses: Default::default(),
    });
    let choose = |session: &mut MatchSession, mode| {
        Round::open(session, mode, options)
            .unwrap()
            .choose(session.preparation().unwrap(), 2, 0, target, &mut |_| 0)
            .unwrap();
    };
    // 放弃首轮只消耗第二位面的账号机会，空位留到真正选入时填补。
    Round::open(&mut session, SpotlightMode::Recast, options).unwrap();
    assert_eq!(session.run().spotlights.extra_changes(), 2);
    assert_eq!(session.run().spotlights.vacancies(), 2);
    choose(&mut session, SpotlightMode::Recast);
    let handle = session.run().spotlights.owned().next().unwrap().handle;
    choose(&mut session, SpotlightMode::Reselect(handle));
    assert_eq!(session.run().spotlights.extra_changes(), 0);
    assert_eq!(session.run().spotlights.vacancies(), 1);
    assert!(!session.can_offer_spotlights(SpotlightMode::Recast));

    session
        .preparation()
        .unwrap()
        .spotlights
        .grant_credits(1, 10);
    choose(&mut session, SpotlightMode::Recast);
    assert_eq!(session.run().spotlight_difficulty(), 2);
    assert_eq!(session.run().spotlights.vacancies(), 0);
    assert!(!session.can_offer_spotlights(SpotlightMode::Recast));
}

#[test]
fn quality_choices_keep_their_schedule_after_an_extra_choice() {
    let (mut run, mut route) = selected(104201);
    use InvestmentQuality::*;
    route.environment =
        crate::route::EnvironmentRoute::Quality(crate::environment::QualityRule::Mixed);
    route.index = 9;
    route.advance(&mut run, |_| 0);
    let q = [Gold, Prismatic, Prismatic];
    assert_eq!(route.investment_requirements().unwrap().qualities, q);
    assert!(
        route
            .complete_quality_investment(&mut run, [Silver, Gold, Prismatic], 1, |_| 0)
            .is_err()
    );
    assert_eq!(route.investment_requirements().unwrap().qualities, q);
    route
        .complete_quality_investment(&mut run, q, 1, |_| 0)
        .unwrap();
    route.index = 16;
    route.advance(&mut run, |_| 0);
    assert_eq!(
        route.investment_requirements().unwrap().qualities,
        [Silver, Gold, Prismatic]
    );
}

#[test]
fn garden_converts_experience_to_energy() {
    let (mut run, _) = selected(240101);
    assert!(
        run.items
            .consumables()
            .iter()
            .any(|item| item.kind == crate::items::Consumable::ChimeraProjector)
    );
    let level = run.economy.level();
    run.add_shop_xp(30);
    let levels = u32::from(run.economy.level() - level);
    assert!(levels > 1);
    assert_eq!(
        (run.traits.garden().unwrap().energy(), run.economy.coins()),
        (2 * levels, 100 + 6 * levels)
    );
}

#[test]
fn fleet_and_trailblaze_rewards_use_the_active_trait_tier() {
    for number in [240201, 240401, 240402] {
        let (mut run, _) = selected(number);
        let fleet = number == 240201;
        assert!(run.set_shop_progress(4, 0));
        let trait_id = run
            .catalog()
            .s2_trait(if fleet { 100102 } else { 100502 })
            .unwrap();
        let first = run.board.front()[0].unwrap();
        run.add_extra_trait(run.unit(first).character, trait_id);
        let character = run.catalog().character_id(2, 1);
        run.add_extra_trait(character, trait_id);
        crate::tests::place_unit(&mut run, crate::Position::Field(1), character, 1);
        if fleet {
            let instance = run.add_equipment(350201);
            assert!(run.equip_from_bag(instance, first));
            let mut gear = Vec::new();
            run.prepare_battle_gear(&mut |_| 0, &mut gear);
            assert_eq!((gear.len(), gear[0].instance_id), (1, instance));
            assert_eq!(
                crate::generated_run_catalog::s2_privilege(35030104),
                Some(gear[0].definition_id)
            );
            assert_eq!(run.items.equipment()[0].definition_id, 350201);
        } else {
            let (amount, damage) = if number == 240401 {
                (60, 200.)
            } else {
                (80, 240.)
            };
            let traits = run.investment_bonuses().traits;
            assert_eq!(traits.train_damage(100.), damage);
            let train = run.traits.trailblaze_shop().unwrap().train().unwrap();
            assert_eq!(
                traits.train_multiplier(&train),
                if number == 240401 { 5. } else { 6. }
            );
            run.grant_plane_items(2, &mut |_| 0);
            assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 2 * amount);
            assert!(run.show_trailblaze_shop(&mut |_| 0));
            let offers = |r: &RunState| {
                r.traits
                    .trailblaze_shop()
                    .unwrap()
                    .offers()
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            };
            let indices = offers(&run);
            assert_eq!(indices.len(), 4);
            assert!(run.buy_trailblaze_offer_with(indices[0], |_| 0));
            let replenished = offers(&run);
            assert_eq!(replenished.len(), 4);
            assert_eq!(replenished[1..], indices[1..]);
            run.traits.close_trailblaze_shop();
            assert!(run.show_trailblaze_shop(&mut |_| panic!()));
            assert_eq!(offers(&run), replenished);
        }
    }
}

#[test]
fn skips_leave_supply_choices_and_stop_before_the_next_battle() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(151301).unwrap();
    let (mut run, mut route) = select_first(baseline.clone(), id);
    use crate::route::StartBattleError;
    let mut expected = baseline.clone();
    expected.add_shop_xp(30);
    assert_eq!(
        (run.economy.level(), run.economy.experience()),
        (expected.economy.level(), expected.economy.experience())
    );
    let before = (
        run.economy.coins(),
        run.win_streak(),
        run.economy.level(),
        run.economy.experience(),
    );
    for (idx, remaining) in [("2-2", 1), ("2-4", 0)] {
        assert_eq!(route.current().id, idx);
        assert_eq!(
            route.start_battle(&run),
            Err(StartBattleError::SkipRequired)
        );
        route.skip_battle(&mut run, |_| 0).unwrap();
        assert_eq!(
            before,
            (
                run.economy.coins(),
                run.win_streak(),
                run.economy.level(),
                run.economy.experience()
            )
        );
        assert_eq!(run.effects.remaining_battle_skips(), remaining);
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
    }
    assert_eq!(route.current().id, "2-5");
    assert!(!route.can_skip_battle(&run));
}

#[test]
fn extended_supply_grants_the_full_budget() {
    let (run, _) = selected(331701);
    assert_eq!(run.effects.remaining_full_supplies(), 99);
}

#[test]
fn extreme_encounters_offer_only_the_lowest_and_highest_difficulties() {
    let (run, _) = selected(103802);
    use crate::route::session::EncounterPool::*;
    assert_eq!(
        (
            run.health().current,
            run.health().maximum,
            run.economy.coins()
        ),
        (100, 110, 106)
    );
    for (pool, high) in [(Standard, 3), (RiskHedge, 4), (AllFour, 4)] {
        assert!(pool.pairs_for(&run, 2, None).eq([[1, high]]));
        assert_eq!(pool.pairs_for(&run, 2, Some([1, high])).count(), 0);
    }
}

#[test]
fn encounter_choices_keep_the_revealed_battle_difficulty() {
    let (run, mut route) = selected(103901);
    use crate::route::session::{Action, ActionResult, EncounterPool, MatchSession};
    route.index = 6;
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    game.step(
        game.decision().0,
        Action::Offer(Offer::Encounters {
            options: [1, 4],
            pool: EncounterPool::AllFour,
            refreshable: false,
        }),
        |_| 0,
    )
    .unwrap();
    let ActionResult::Battle(start) = game
        .step(
            game.decision().0,
            Action::ChooseEncounter { index: 1, seed: 1 },
            |_| 0,
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        (start.encounter_difficulty, start.encounter_reward_level),
        (Some(4), Some(5))
    );
}

#[test]
fn lucky_tokens_follow_the_entry_schedule() {
    for number in [130901, 231501, 331601] {
        let (mut run, _) = selected(number);
        for entry in 0..=8 {
            if entry != 0 {
                run.enter_investment_node(&mut |_| panic!());
            }
            let expected = match number {
                130901 => u32::from(entry >= 6),
                231501 => 1,
                _ => 1 + entry / 4,
            };
            assert_eq!(run.items.lucky_tokens(), expected);
        }
        assert_eq!(
            run.economy.coins(),
            if number == 231501 { 103 } else { 100 }
        );
    }
}
