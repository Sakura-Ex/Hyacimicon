use super::*;
use crate::route::session::{LineupAction, Offer};
use crate::{
    RunState, Unit,
    items::{EquipmentBoxKind, GrantedCrystalReward as R},
    route::{RouteProgress, session::Action},
    spotlight::{SpotlightMode, SpotlightOption},
    traits::MoonRoute,
};

fn field(run: &mut RunState, slot: usize, ch: crate::CharacterId, stars: u8) -> crate::UnitId {
    let id = run.insert_unit(Unit {
        character: ch,
        stars,
    });
    run.set_position(Position::Field(slot), Some(id)).unwrap();
    id
}
fn moon(route: MoonRoute, count: usize) -> RunState {
    let mut run = fixture(if route == MoonRoute::Wish {
        &WISH_CATALOG
    } else {
        &CATALOG
    });
    run.enable_spotlights(SpotlightRules::default());
    let id = run.catalog().s2_trait(100302).unwrap();
    for slot in 0..count {
        let ch = run.catalog().character_id(1, slot);
        run.add_extra_trait(ch, id);
        field(&mut run, slot, ch, 1);
    }
    enable_moon(&mut run, route, &mut |_| 0);
    run
}

#[test]
fn wish_thresholds_are_cumulative_and_rewards_wait_in_ten_crystals() {
    let mut run = moon(MoonRoute::Wish, 9);
    assert_eq!(run.s2_tier(100302), 9);
    run.settle_wish(true);
    assert_eq!(run.traits.wish_progress().unwrap().level, 5);
    assert_eq!(run.crystals.pending().len(), 4);
    for _ in 0..6 {
        run.settle_wish(true);
    }
    assert_eq!(run.traits.wish_progress().unwrap().points, 180);
    assert_eq!(run.traits.wish_progress().unwrap().required(), Some(240));
    run.settle_wish(false);
    assert_eq!(run.traits.wish_progress().unwrap().required(), None);
    run.settle_wish(true);
    let ids: Vec<_> = run.crystals.pending().map(|(id, _)| id).collect();
    assert_eq!(ids.len(), 10);
    assert_eq!(run.spotlights.extra_changes(), 0);
    assert_eq!(
        run.open_crystal(ids[4]).unwrap().as_ref(),
        [R::Box(EquipmentBoxKind::Hiring(5)); 2]
    );
    let granted = run.open_crystal(ids[5]).unwrap();
    assert!(
        matches!(&*granted,[R::SpotlightCredits{changes:1,refreshes:8},R::Equipment(id)] if STAR_EMBLEMS.contains(id))
    );
    assert_eq!(
        (
            run.spotlights.extra_changes(),
            run.spotlights.free_refreshes()
        ),
        (1, 8)
    );
    assert!(run.open_crystal(ids[5]).is_none());
    let aha = run.catalog().s2_character(151112).unwrap();
    assert_eq!(
        run.open_crystal(ids[9]).unwrap().as_ref(),
        [
            R::Coins(99),
            R::Character(aha),
            R::Character(aha),
            R::Character(aha)
        ]
    );
}

#[test]
fn calling_counts_an_operational_spotlight_for_combat_bonuses() {
    let run = moon(MoonRoute::Calling, 7);
    let unit = run.board.field()[2].unwrap();
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    game.step(
        game.decision().0,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Moon,
            options: [100100, 100400].map(|id| SpotlightOption::s2(id).unwrap()),
        }),
        |_| 0,
    )
    .unwrap();
    game.step(
        game.decision().0,
        Action::ChooseSpotlight { index: 0, unit },
        |_| 0,
    )
    .unwrap();
    let crate::route::session::ActionResult::Battle(b) = game
        .step(game.decision().0, Action::Start { seed: 1 }, |_| 0)
        .unwrap()
    else {
        panic!()
    };
    let roster = game.session().battle_roster(b.id).unwrap();
    let hero = roster.members.iter().find(|m| m.unit == unit).unwrap();
    assert!(hero.trait_bonuses.speed >= 50);
    assert!(hero.trait_bonuses.power >= 130);
}

#[test]
fn adjudicator_keeps_personal_wish_below_three() {
    let mut run = moon(MoonRoute::Wish, 0);
    let ch = run.catalog().s2_character(150502).unwrap();
    field(&mut run, 0, ch, 3);
    run.settle_wish(true);
    assert_eq!(run.traits.wish_progress().unwrap().points, 4);
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    run.settle_wish(true);
    assert_eq!(run.traits.wish_progress().unwrap().points, 4);
}

#[test]
fn experience_grants_entry_xp_and_ascends_only_once() {
    let mut run = moon(MoonRoute::Experience, 7);
    run.set_shop_progress(7, 0);
    run.enter_moon_node();
    assert_eq!(run.economy.experience(), 4);
    run.set_shop_progress(10, 0);
    for i in 7..10 {
        let ch = run.catalog().character_id(1, i);
        run.add_extra_trait(ch, run.catalog().s2_trait(100302).unwrap());
        field(&mut run, i, ch, 1);
    }
    run.sync_moon_game();
    assert_eq!(
        (
            run.economy.level(),
            run.economy.coins(),
            run.economy.experience()
        ),
        (11, 99, 0)
    );
    assert_eq!(run.shop_cost_odds(), &[3, 7, 15, 45, 30]);
    assert_eq!((run.shop_level_cap(), run.population_limit()), (11, 11));
    for _ in 0..2 {
        run.swap_positions(Position::Field(9), Position::Bench(0))
            .unwrap();
        run.sync_moon_game();
    }
    assert_eq!(run.economy.coins(), 99);
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let battle = game.start_battle(|| 0).unwrap();
    let roster = game.battle_roster(battle.id).unwrap();
    assert!(roster.moon_game.unwrap().ascended);
    assert!(roster.members.iter().all(|m| m.trait_bonuses.power >= 376));
}

#[test]
fn calling_uses_a_separate_slot_and_pauses_across_swaps() {
    let run = moon(MoonRoute::Calling, 5);
    let unit = run.board.field()[0].unwrap();
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let offer = Action::Offer(Offer::Spotlights {
        mode: SpotlightMode::Moon,
        options: [100105, 100400].map(|id| SpotlightOption::s2(id).unwrap()),
    });
    game.step(game.decision().0, offer, |_| 0).unwrap();
    game.step(
        game.decision().0,
        Action::ChooseSpotlight { index: 0, unit },
        |_| 0,
    )
    .unwrap();
    let handle = game.session().run().spotlights.moon().unwrap().handle;
    for enabled in [false, true, false, true] {
        game.step(
            game.decision().0,
            Action::Lineup(LineupAction::Swap(Position::Field(4), Position::Bench(0))),
            |_| 0,
        )
        .unwrap();
        let run = game.session().run();
        assert_eq!(run.effects.active(handle), enabled);
        assert_eq!(run.spotlight_difficulty(), if enabled { 5 } else { 0 });
        assert_eq!(run.spotlights.moon().unwrap().handle, handle);
        assert!(!game.can_offer_spotlights(SpotlightMode::Moon));
    }
}
