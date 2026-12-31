use super::*;
use crate::{
    companion::{CompanionEffectId, CompanionRoll, TeaOption::*},
    opponents::Plan,
    route::NodeId,
    simulation::s2_fixture,
};

fn tea(effect: u32) -> DecisionSession {
    let mut run = s2_fixture();
    let mut route = RouteProgress {
        index: 7,
        ..Default::default()
    };
    let mut plan = Plan::draw(false, |_| 0);
    plan.companion = CompanionRoll::fixture(effect);
    route.reveal_opponents(&mut run, plan.into());
    route.sync_version(&run);
    run.enter_companion(route.current(), &mut |_| 0);
    MatchSession::new(run, route).unwrap().into_decisions(|_| 0)
}

#[test]
fn portrait_promotion_keeps_the_next_choice_without_reopening_tea() {
    use crate::{Position, Unit, spotlight::SpotlightRules};

    let mut g = tea(112001);
    g.session.route.index = 8;
    let run = &mut g.session.run;
    run.enable_spotlights(SpotlightRules::default());
    let character = run.catalog().character_id(2, 0);
    let lead = run.insert_unit(Unit {
        character,
        stars: 2,
    });
    run.set_position(Position::Field(0), Some(lead)).unwrap();
    for (i, stars) in [2, 1, 1].into_iter().enumerate() {
        let unit = run.insert_unit(Unit { character, stars });
        run.set_position(Position::Bench(i), Some(unit)).unwrap();
    }
    submit(
        &mut g,
        Action::OfferSpotlights {
            mode: SpotlightMode::Boss,
            options: [100002, 100900].map(|id| SpotlightOption::s2(id).unwrap()),
        },
    );
    submit(
        &mut g,
        Action::ChooseSpotlight {
            index: 0,
            unit: lead,
        },
    );
    g.session.route.index = 14;
    let route = &mut g.session.route;
    route.sync_version(&g.session.run);
    g.session.run.enter_companion(route.current(), &mut |_| 0);
    assert!(route.tea_due());
    let step = g.decision().0;
    let mut drops = vec![crate::CrystalDrop {
        quality: crate::CrystalQuality::White,
        contents: Box::new([CrystalReward::Coins(2)]),
    }];
    g.check_command(Action::TeaBreak(&mut drops)).unwrap();
    assert_eq!(g.session().run().unit(lead).stars, 2);
    assert_eq!(drops.len(), 1);
    let result = g.step(step, Action::TeaBreak(&mut drops), |_| 0).unwrap();
    assert!(matches!(result, ActionResult::Settlement(_)));
    assert!(drops.is_empty());
    let run = g.session().run();
    assert_eq!(run.unit(lead).stars, 3);
    assert!(run.bench().iter().all(Option::is_none));
    assert_eq!(run.pending_crystals().len(), 1);
    assert_eq!(g.session().route().current().key, NodeId(2, 7));
    let next = g.decision().0;
    assert_ne!(step, next);
    assert!(matches!(
        g.decision().1,
        Decision::NeedSpotlightReselection(_)
    ));
    assert!(
        g.step(step, Action::TeaBreak(&mut drops), |_| panic!())
            .is_err()
    );
    assert_eq!(g.decision().0, next);
    assert_eq!(g.session().run().pending_crystals().len(), 1);
}

#[test]
fn coffee_coins_count_towards_the_same_settlements_interest() {
    let mut g = tea(104001);
    g.session.run.set_coins(9);
    let node = g.session.route.current();
    g.session.run.enter_companion(node, &mut |n| n - 1);
    assert!(g.session().run().tea_options().contains(&Coins));
    let ActionResult::Settlement(settlement) =
        submit(&mut g, Action::TeaOption(Coins, &mut vec![]))
    else {
        panic!()
    };
    assert_eq!(settlement.gold.interest, 1);
}

#[test]
fn morph_can_unlock_bubble_waves_without_changing_the_original_companion() {
    for (choice, active) in [(Event, true), (Heal, false)] {
        let mut g = tea(107001);
        let step = g.decision().0;
        g.step(step, Action::RevealMimic, |n| {
            assert_eq!(n, 7);
            6
        })
        .unwrap();
        let r = g.session().run();
        assert_eq!(r.tea_mimic(), Some(CompanionEffectId(111003)));
        assert_eq!(r.chosen_tea_event(), None);
        assert_eq!(r.tea_options(), [Event, Heal]);
        submit(&mut g, Action::TeaOption(choice, &mut vec![]));
        let mut r = g.session().run().clone();
        assert_eq!(r.tea_mimic(), None);
        assert_eq!(r.companion.effect(), 107001);
        assert_eq!(
            r.chosen_tea_event(),
            active.then_some(CompanionEffectId(111003))
        );
        for node in crate::route::ROUTE.into_iter().skip(8) {
            r.enter_companion(node, &mut |_| 0);
            assert_eq!(
                r.companion.hacked_trotter,
                active
                    && matches!(
                        node.kind,
                        crate::route::NodeKind::Battle | crate::route::NodeKind::Encounter
                    )
            );
        }
    }
}

#[test]
fn morph_keeps_rewards_until_second_action_and_uses_the_offered_tier() {
    for (i, effect) in [104001, 104002, 104003, 104004, 108004, 108005]
        .into_iter()
        .enumerate()
    {
        let mut g = tea(107001);
        let mut drops = vec![crate::CrystalDrop {
            quality: crate::CrystalQuality::White,
            contents: Box::new([CrystalReward::Coins(2)]),
        }];
        let id = g.decision().0;
        assert_eq!(g.session().run().tea_options(), [Event, Heal]);
        assert_eq!(g.session().run().tea_mimic(), None);
        assert!(
            g.step(id, Action::TeaBreak(&mut drops), |_| panic!())
                .is_err()
        );
        assert_eq!(drops.len(), 1);
        assert!(g.check_command(Action::RevealMimic).is_ok());
        let mut pick = [i, 1, 0].into_iter();
        let out = g
            .step(id, Action::RevealMimic, |n| pick.next().unwrap_or(0) % n)
            .unwrap();
        assert!(matches!(out, ActionResult::Applied));
        assert_eq!(g.session().route().current().key, NodeId(1, 8));
        assert_eq!(
            g.session().run().tea_mimic(),
            Some(CompanionEffectId(effect))
        );
        let options = g.session().run().tea_options();
        assert_eq!(options.len(), 2);
        assert_eq!(g.session().run().pending_crystals().len(), 0);
        assert_eq!(g.session().run().coins(), 0);
        let step = g.decision().0;
        for action in [Action::RevealMimic, Action::TeaOption(Heal, &mut drops)] {
            assert!(g.step(step, action, |_| panic!()).is_err());
        }
        assert_eq!(options, g.session().run().tea_options());
        assert!(matches!(
            submit(&mut g, Action::TeaBreak(&mut drops)),
            ActionResult::Settlement(_)
        ));
        assert!(drops.is_empty());
        assert_eq!(g.session().route().current().key, NodeId(1, 9));
        let run = g.session().run();
        assert_eq!(run.pending_crystals().len(), 1);
        assert_eq!(run.tea_mimic(), None);
        assert_eq!(run.companion.effect(), 107001);
        match effect {
            104001 | 104002 => {
                assert_eq!(options, [Recruits, Skates]);
                let tier = if i == 0 { 4 } else { 5 };
                assert_eq!(run.health.current, 99 - u32::from(tier));
                let units: Vec<_> = run
                    .bench()
                    .iter()
                    .filter_map(|b| b.and_then(|b| b.unit()))
                    .collect();
                assert_eq!(units.len(), 2);
                assert!(
                    units
                        .into_iter()
                        .all(|u| run.actual_cost(run.unit(u).character).number() == tier)
                );
            }
            104003 | 104004 => assert_eq!(options, [FullHeal, Boots]),
            _ => assert_eq!(run.companion_contract().unwrap().id.number() / 100, effect),
        }
    }
}

#[test]
fn boss_supply_clears_the_previous_tea_or_market_before_showing_its_own_menu() {
    for effect in [107001, 107002] {
        let mut game = tea(effect);
        game.session.route.environment = crate::route::EnvironmentRoute::SupplyBeforeBoss;
        if effect == 107001 {
            submit(&mut game, Action::RevealMimic);
            assert!(game.session().run().tea_mimic().is_some());
            submit(&mut game, Action::TeaBreak(&mut vec![]));
        } else {
            assert!(game.session().run().market_refreshes().is_some());
            game.session
                .route
                .complete_node(&mut game.session.run, |_| 0)
                .unwrap();
        }
        assert_eq!(
            game.session().route().stage(),
            crate::route::RouteStage::SupplyChoice
        );
        assert_eq!(game.session().run().market_refreshes(), None);
        assert_eq!(game.session().run().tea_mimic(), None);
    }
}

#[test]
fn ordinary_coffee_offers_one_recipe_and_one_fallback_while_healing_skips_mimic() {
    let mut direct = tea(104001);
    assert_eq!(direct.session().run().tea_options(), [Emblem, Skates, Heal]);
    let step = direct.decision().0;
    assert!(
        direct
            .step(step, Action::TeaOption(Coins, &mut vec![]), |_| panic!())
            .is_err()
    );
    let mut g = tea(107001);
    submit(&mut g, Action::TeaOption(Heal, &mut vec![]));
    assert_eq!(g.session().run().tea_mimic(), None);
    assert_eq!(g.session().route().current().key, NodeId(1, 9));
}

#[test]
fn market_blocks_manual_rerolls_until_expiry_or_leaving_the_node() {
    let mut g = tea(107002);
    assert!(g.check_command(Action::RefreshShop).is_err());
    submit(&mut g, Action::Wait(27_999));
    assert_eq!(g.session().run().market_refreshes().unwrap().remaining, 1);
    assert!(g.check_command(Action::RefreshShop).is_err());
    submit(&mut g, Action::Wait(1));
    assert_eq!(g.session().run().market_refreshes(), None);
    assert!(matches!(
        g.check_command(Action::RefreshShop),
        Err(ActionError::Purchase(
            crate::PurchaseError::InsufficientCoins
        ))
    ));
}
