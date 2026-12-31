use super::*;
use crate::{
    EquipmentBoxKind, GrantedCrystalReward as R, MoonRoute, RunState, Unit,
    route::RouteProgress,
    session::Action,
    spotlight::{SpotlightMode, SpotlightOption},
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
    assert_eq!(run.wish_progress().unwrap().level, 5);
    assert_eq!(run.pending_crystals().len(), 4);
    for _ in 0..6 {
        run.settle_wish(true);
    }
    assert_eq!(run.wish_progress().unwrap().points, 180);
    assert_eq!(run.wish_progress().unwrap().required(), Some(240));
    run.settle_wish(false);
    assert_eq!(run.wish_progress().unwrap().required(), None);
    run.settle_wish(true);
    let ids: Vec<_> = run.pending_crystals().map(|(id, _)| id).collect();
    assert_eq!(ids.len(), 10);
    assert_eq!(run.extra_spotlight_changes(), 0);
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
            run.extra_spotlight_changes(),
            run.free_spotlight_refreshes()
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
    let unit = run.field()[2].unwrap();
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    game.step(
        game.decision().0,
        Action::OfferSpotlights {
            mode: SpotlightMode::Moon,
            options: [100100, 100400].map(|id| SpotlightOption::s2(id).unwrap()),
        },
        |_| 0,
    )
    .unwrap();
    game.step(
        game.decision().0,
        Action::ChooseSpotlight { index: 0, unit },
        |_| 0,
    )
    .unwrap();
    let crate::session::ActionResult::Battle(b) = game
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
    assert_eq!(run.wish_progress().unwrap().points, 4);
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    run.settle_wish(true);
    assert_eq!(run.wish_progress().unwrap().points, 4);
}

#[test]
fn experience_grants_entry_xp_and_ascends_only_once() {
    let mut run = moon(MoonRoute::Experience, 7);
    run.set_shop_progress(7, 0);
    run.enter_moon_node();
    assert_eq!(run.shop_experience(), 4);
    run.set_shop_progress(10, 0);
    for i in 7..10 {
        let ch = run.catalog().character_id(1, i);
        run.add_extra_trait(ch, run.catalog().s2_trait(100302).unwrap());
        field(&mut run, i, ch, 1);
    }
    run.sync_moon_game();
    assert_eq!(
        (run.shop_level(), run.coins(), run.shop_experience()),
        (11, 99, 0)
    );
    assert_eq!(run.shop_cost_odds(), &[3, 7, 15, 45, 30]);
    assert_eq!((run.shop_level_cap(), run.population_limit()), (11, 11));
    for _ in 0..2 {
        run.swap_positions(Position::Field(9), Position::Bench(0))
            .unwrap();
        run.sync_moon_game();
    }
    assert_eq!(run.coins(), 99);
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let battle = game.start_battle(|| 0).unwrap();
    let roster = game.battle_roster(battle.id).unwrap();
    assert!(roster.moon_game.unwrap().ascended);
    assert!(roster.members.iter().all(|m| m.trait_bonuses.power >= 376));
}

fn calling_with_light(id: u32) -> (crate::session::DecisionSession, crate::UnitId) {
    let run = moon(MoonRoute::Calling, 5);
    let unit = run.field()[0].unwrap();
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let offer = Action::OfferSpotlights {
        mode: SpotlightMode::Moon,
        options: [id, 100400].map(|n| SpotlightOption::s2(n).unwrap()),
    };
    game.step(game.decision().0, offer, |_| 0).unwrap();
    game.step(
        game.decision().0,
        Action::ChooseSpotlight { index: 0, unit },
        |_| 0,
    )
    .unwrap();
    (game, unit)
}

// 升级抽到第三张二星卡，把备战席星徽转给上阵实例。
fn stage_emblem_promotion(r: &mut RunState, role: u32, slot: usize, level: u8) -> crate::UnitId {
    use crate::{
        EffectSource, InvestmentId,
        effect::{Effect, Trigger},
    };
    let character = r.catalog().s2_character(role).unwrap();
    let holder = field(r, slot, character, 2);
    let reserve = r.insert_unit(Unit {
        character,
        stars: 2,
    });
    r.set_position(Position::Bench(0), Some(reserve)).unwrap();
    let emblem = r.add_equipment(355100302);
    assert!(r.equip_from_bag(emblem, reserve));
    r.set_coins(50);
    assert!(r.set_shop_progress(level, 0));
    assert!(r.set_shop_progress(level, r.shop_xp_to_next().unwrap() - 1));
    r.bind_effects(
        EffectSource::Investment(InvestmentId::from_id(301101).unwrap()),
        &[Effect::On(Trigger::LevelRecruit {
            gold: 1,
            offset: 4,
            stars: 2,
        })],
    );
    holder
}

fn promoted_calling(light: u32, slot: usize) -> (crate::session::DecisionSession, crate::UnitId) {
    let mut r = moon(MoonRoute::Calling, 5);
    let holder = stage_emblem_promotion(&mut r, 150202, 5, 6);
    let unit = r.field()[slot].unwrap();
    let mut g = MatchSession::new(r, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    for action in [
        Action::OfferSpotlights {
            mode: SpotlightMode::Moon,
            options: [light, 100400].map(|n| SpotlightOption::s2(n).unwrap()),
        },
        Action::ChooseSpotlight { index: 0, unit },
        Action::Swap(Position::Field(4), Position::Bench(1)),
    ] {
        g.step(g.decision().0, action, |_| 0).unwrap();
    }
    let handle = g.session().run().moon_spotlight().unwrap().handle;
    assert!(!g.session().run().effect_active(handle));
    g.step(
        g.decision().0,
        Action::BuyXp,
        |n| if n == 12 { 9 } else { 0 },
    )
    .unwrap();
    assert_eq!(g.session().run().unit(holder).stars, 3);
    (g, holder)
}

#[test]
fn promotion_from_a_shop_reward_resumes_calling_before_the_next_decision() {
    for slot in [0, 5] {
        let (g, _) = promoted_calling(100105, slot);
        let r = g.session().run();
        let id = r.catalog().s2_trait(100302).unwrap();
        assert_eq!(r.trait_status(id).members, 5);
        assert!(r.effect_active(r.moon_spotlight().unwrap().handle));
        assert_eq!(r.spotlight_difficulty(), 5);
    }
}

#[test]
fn calling_rechecks_the_suit_before_issuing_a_promoted_holder() {
    let (g, holder) = promoted_calling(100203, 5);
    let issued = |mut game: crate::session::DecisionSession| {
        let crate::session::ActionResult::Battle(battle) = game
            .step(game.decision().0, Action::Start { seed: 3 }, |_| 0)
            .unwrap()
        else {
            panic!()
        };
        game.session()
            .battle_roster(battle.id)
            .unwrap()
            .members
            .into_iter()
            .find(|m| m.unit == holder)
            .unwrap()
            .equipment
    };
    let mut same = g.clone();
    same.step(
        same.decision().0,
        Action::EnemyDifficulty(None),
        |_| unreachable!(),
    )
    .unwrap();
    let r = g.session().run();
    let id = r.catalog().s2_trait(100302).unwrap();
    assert_eq!(r.trait_status(id).members, 4);
    assert!(!r.effect_active(r.moon_spotlight().unwrap().handle));
    assert_eq!(r.spotlight_difficulty(), 0);
    assert!(
        r.equipment()
            .iter()
            .any(|item| item.definition_id == 355100302
                && item.location == crate::EquipmentLocation::Bag)
    );
    let direct = issued(g);
    assert_eq!(direct, issued(same));
    assert!(direct.is_empty());
}

#[test]
fn promotion_from_a_shop_reward_settles_the_last_level_recruit_immediately() {
    for resolved in [false, true] {
        let mut r = moon(MoonRoute::Experience, 9);
        assert!(r.set_extra_population(1));
        let holder = stage_emblem_promotion(&mut r, 100502, 9, 9);
        assert!(!r.moon_game().unwrap().ascended);
        let mut draws = 0;
        let mut draw = |_| {
            draws += 1;
            draws - 1
        };
        if resolved {
            r.buy_shop_xp_with(&mut draw).unwrap();
        } else {
            r.buy_shop_xp().unwrap();
        }
        let before = r.coins();
        assert_eq!(r.shop_level(), 10);
        assert_eq!(r.has_pending_shop_rewards(), !resolved);
        let g = MatchSession::new(r, RouteProgress::default())
            .unwrap()
            .into_decisions(draw);
        let r = g.session().run();
        assert_eq!(r.unit(holder).stars, 3);
        assert!(
            r.moon_game().unwrap().ascended,
            "already resolved: {resolved}"
        );
        assert_eq!(r.shop_level(), 11);
        assert_eq!(r.coins(), before + 99 + 1);
        assert!(!r.has_pending_shop_rewards());
        assert_eq!(draws, 2);
        let bonus = r.bench()[0].unwrap().unit().unwrap();
        assert_eq!(
            r.unit(bonus).character,
            r.catalog().s2_character(110702).unwrap()
        );
    }
}

#[test]
fn calling_qualification_does_not_oscillate_with_its_own_trait_changes() {
    for (id, members, difficulty) in [(120902, 4, 5), (130101, 6, 8)] {
        let (mut game, _) = calling_with_light(id);
        let run = game.session().run();
        let moon = run.catalog().s2_trait(100302).unwrap();
        let handle = run.moon_spotlight().unwrap().handle;
        for (swaps, active) in [(false, true), (true, false), (true, true)] {
            if swaps {
                game.step(
                    game.decision().0,
                    Action::Swap(Position::Field(4), Position::Bench(0)),
                    |_| 0,
                )
                .unwrap();
            }
            for _ in 0..3 {
                let run = game.session().run();
                assert_eq!(run.effect_active(handle), active);
                assert_eq!(
                    run.trait_status(moon).members,
                    if active { members } else { 4 }
                );
                assert_eq!(
                    run.spotlight_difficulty(),
                    if active { difficulty } else { 0 }
                );
                game.step(
                    game.decision().0,
                    Action::EnemyDifficulty(None),
                    |_| panic!(),
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn paused_calling_retreat_keeps_the_card_and_shop_locked_until_release() {
    let (game, unit) = calling_with_light(110102);
    let mut r = game.session().run().clone();
    let ch = r.unit(unit).character;
    let handle = r.moon_spotlight().unwrap().handle;
    assert!(!r.effect_active(handle));
    assert_eq!(r.retreat_remaining(unit), Some(2));
    assert_eq!(r.card_pool().unwrap().drawable(ch), 0);
    let mut dismissed = r.clone();
    dismissed.dismiss_spotlights();
    assert!(dismissed.can_sell_unit(unit));
    assert!(dismissed.card_pool().unwrap().drawable(ch) > 0);
    let copy = r.insert_unit(Unit {
        character: ch,
        stars: 1,
    });
    r.set_position(Position::Bench(1), Some(copy)).unwrap();
    for i in [0, 1] {
        assert_eq!(
            r.swap_positions(Position::Bench(i), Position::Field(0)),
            Err(crate::PositionError::WaitingForDebut)
        );
    }
    assert!(r.can_sell_unit(copy));
    assert_eq!(r.sell_unit(unit), 0);
    r.enter_member_node();
    assert_eq!(r.retreat_remaining(unit), Some(2));
    let other = r.catalog().s2_character(150102).unwrap();
    field(&mut r, 0, other, 1);
    r.sync_moon_game();
    assert!(r.effect_active(handle));
    r.enter_member_node();
    assert_eq!(r.retreat_remaining(unit), Some(1));
    r.enter_member_node();
    assert_eq!(r.retreat_remaining(unit), None);
    assert_eq!(r.unit(unit).stars, 3);
    // 三星满九张仍受常规持有上限限制，卖出后才可再次抽取。
    assert_eq!(r.card_pool().unwrap().drawable(ch), 0);
    assert!(r.can_sell_unit(unit));
    assert!(r.sell_unit(unit) > 0);
    assert!(r.card_pool().unwrap().drawable(ch) > 0);
}

#[test]
fn calling_uses_a_separate_slot_and_pauses_across_swaps() {
    let (mut game, _) = calling_with_light(100105);
    let handle = game.session().run().moon_spotlight().unwrap().handle;
    for enabled in [false, true, false, true] {
        game.step(
            game.decision().0,
            Action::Swap(Position::Field(4), Position::Bench(0)),
            |_| 0,
        )
        .unwrap();
        let run = game.session().run();
        assert_eq!(run.effect_active(handle), enabled);
        assert_eq!(run.spotlight_difficulty(), if enabled { 5 } else { 0 });
        assert_eq!(run.moon_spotlight().unwrap().handle, handle);
        assert!(!game.can_offer_spotlights(SpotlightMode::Moon));
    }
}
