//! 4.8 第七批，检验规则绑定、变换、闭关、经济分支和战斗参数。
use super::*;
use crate::spotlight::{BattleSpotlight, SpotlightError, SpotlightImplant};

#[test]
fn gravity_and_action_effects_use_per_attempt_counts() {
    for n in [100900, 110301, 110302, 110303] {
        let (mut g, [one, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, n, one);
        let first = start(&mut g);
        let roster = g.session().battle_roster(first.id).unwrap();
        let m = &roster.members[0];
        let light = m.spotlight.unwrap();
        assert_eq!(m.spotlight_id.unwrap().number(), n);
        assert!(roster.members[1].spotlight.is_none());
        match n {
            100900 => {
                assert_eq!(
                    [0, 1, 2, 3, 4].map(|cast| light.ultimate_extension(cast)),
                    [0, 10, 10, 10, 0]
                );
                let ActionResult::Battle(again) = submit(&mut g, Action::Restart) else {
                    panic!()
                };
                assert_eq!(
                    g.session().battle_roster(again.id).unwrap().members[0]
                        .spotlight
                        .unwrap()
                        .ultimate_extension(1),
                    10
                );
            }
            110301 => assert_eq!(
                [0, 6, 7, 8, 14].map(|x| light.advance_after_action(x)),
                [0, 0, 100, 0, 100]
            ),
            110302 => {
                assert_eq!((m.investment.power, m.investment.damage), (70, 35));
                assert_eq!(light, BattleSpotlight::NoEnergyRecovery);
            }
            _ => {
                assert_eq!(m.investment.speed, 20);
                assert_eq!(
                    [0, 1, 98, 99, 100].map(|x| light.team_damage_after_actions(x)),
                    [0, 3, 294, 297, 297]
                );
            }
        }
    }
}
#[test]
fn even_formation_counts_actual_two_cost_members_and_stars() {
    let (mut g, [one, two, ..]) = setup();
    let mut other = g.clone();
    choose(&mut other, SpotlightMode::Boss, 110001, one);
    assert_eq!(bonus(&other, one), MemberBonuses::ZERO);
    choose(&mut g, SpotlightMode::Boss, 110001, two);
    assert_eq!((bonus(&g, two).damage, bonus(&g, two).power), (30, 40));
    assert_eq!(bonus(&g, one).power, 0);
    let b = start(&mut g);
    assert_eq!(
        g.session().battle_roster(b.id).unwrap().members[1]
            .investment
            .power,
        40
    );
}
#[test]
fn legacy_validates_first_and_binds_the_result_without_selling_the_original() {
    let (mut g, [_, two, three, _, five]) = setup();
    let option = SpotlightOption::s2(110002).unwrap();
    assert_eq!(
        g.session.run.validate_spotlight_pick(option, five),
        Err(SpotlightError::InvalidTarget)
    );
    assert_eq!(
        g.session.run.validate_spotlight_pick(option, two),
        Err(SpotlightError::InvalidTarget)
    );
    submit(&mut g, Action::Swap(Position::Field(2), Position::Bench(0)));
    let r = &mut g.session.run;
    let old = r.unit(two).character;
    let new = r.unit(three).character;
    let item = r.add_equipment(350202);
    assert!(r.equip_from_bag(item, two));
    let before = r.coins();
    let count = |run: &crate::RunState, ch| run.card_pool().unwrap().remaining(ch);
    let (a, b) = (count(r, old), count(r, new));
    choose(&mut g, SpotlightMode::Boss, 110002, two);
    let r = &g.session.run;
    assert_eq!(r.field()[1], Some(two));
    assert_eq!(
        *r.unit(two),
        Unit {
            character: new,
            stars: 2
        }
    );
    assert_eq!(
        r.owned_spotlights().next().unwrap().target,
        crate::MemberTarget::Character(new)
    );
    assert_eq!((count(r, old), count(r, new)), (a + 3, b.saturating_sub(3)));
    assert_eq!(r.coins(), before);
    assert_eq!(r.battle_equipment(two)[0].instance_id, item);
    assert_eq!(r.spotlight_difficulty(), 3);
}

#[test]
fn dream_counts_settled_interest_only_and_combines_with_other_sources() {
    use crate::effect::{Effect, Modifier};
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 110101, one);
    assert_eq!(bonus(&g, one).power, 100);
    g.session.run.set_coins(17);
    assert_eq!(bonus(&g, one).power, 17);
    let r = &mut g.session.run;
    let node = crate::CompletedNode::TeaBreak;
    assert_eq!(r.interest_cap(), 8);
    assert_eq!(r.preview_node(node, 120).gold.interest, 8);
    assert!(!r.has_pending_shop_rewards());
    assert_eq!(r.settle_node(node, 120).gold.interest, 8);
    let mut fork = r.clone();
    let mut rolls = [14, 15, 99, 0, 13, 16, 85, 30].into_iter();
    r.resolve_shop_rewards(|n| {
        assert_eq!(n, 100);
        rolls.next().unwrap()
    });
    assert_eq!(rolls.len(), 0);
    assert_eq!(r.free_shop_refreshes(), 3);
    r.resolve_shop_rewards(|_| panic!("already paid"));
    fork.resolve_shop_rewards(|_| 99);
    assert_eq!(fork.free_shop_refreshes(), 0);
    let high = r.bind_effects(
        crate::EffectSource::Equipment(2),
        &[Effect::Modify(Modifier::InterestCap(10))],
    );
    assert_eq!(r.interest_cap(), 10);
    let no = r.bind_effects(
        crate::EffectSource::Equipment(3),
        &[Effect::Replace(crate::effect::Replacement::DisableInterest)],
    );
    assert_eq!(r.interest_cap(), 0);
    r.settle_node(node, 120);
    r.resolve_shop_rewards(|_| panic!("disabled interest"));
    assert!(r.set_effect_active(no, false) && r.set_effect_active(high, false));
    assert_eq!(r.interest_cap(), 8);
    let h = r.spotlight_history()[0].handle;
    assert!(r.set_effect_active(h, false));
    assert_eq!(r.interest_cap(), 5);
    r.settle_node(node, 100);
    r.resolve_shop_rewards(|_| panic!("inactive spotlight"));
}

#[test]
fn retreat_locks_one_card_and_the_field_name_until_real_entries() {
    let (mut g, [one, two, ..]) = setup();
    assert_eq!(
        g.session
            .run
            .validate_spotlight_pick(SpotlightOption::s2(110102).unwrap(), one),
        Err(SpotlightError::InvalidTarget)
    );
    let ch = g.session.run.unit(two).character;
    choose(&mut g, SpotlightMode::Boss, 110102, two);
    assert_eq!(g.session.run.retreat_remaining(two), Some(5));
    let rev = g.decision().0;
    assert!(matches!(
        g.step(rev, Action::Sell(two), |_| 0),
        Err(crate::session::ActionError::InvalidUnit)
    ));
    assert_eq!(g.decision().0, rev);
    let mut fork = g.clone();
    let r = &mut g.session.run;
    assert_eq!(r.field()[1], None);
    assert_eq!(r.bench()[0].unwrap().unit(), Some(two));
    let mut turbulent = r.clone();
    turbulent
        .companion
        .init(crate::companion::CompanionRoll::fixture(105002).select(false));
    turbulent.start_welt(&mut |_| 0);
    turbulent.enter_companion(crate::route::ROUTE[1], &mut |_| 0);
    assert_eq!(turbulent.bench()[0].unwrap().unit(), Some(two));
    assert_eq!(turbulent.retreat_remaining(two), Some(5));
    assert_eq!(turbulent.unit(two).character, ch);
    assert_eq!(r.sell_unit(two), 0);
    let other = r.insert_unit(Unit {
        character: ch,
        stars: 1,
    });
    r.set_position(Position::Bench(1), Some(other)).unwrap();
    for slot in 0..2 {
        assert_eq!(
            r.swap_positions(Position::Bench(slot), Position::Field(1)),
            Err(crate::PositionError::WaitingForDebut)
        );
    }
    assert!(r.can_sell_unit(other));
    assert_eq!(r.positioned_copies(ch, 2).count(), 0);
    let stock = r.card_pool().unwrap().remaining(ch);
    for wait in [4, 3, 2, 1] {
        r.enter_member_node();
        assert_eq!(r.retreat_remaining(two), Some(wait));
        assert_eq!(r.unit(two).stars, 2);
    }
    r.enter_member_node();
    assert_eq!(r.retreat_remaining(two), None);
    let handle = r.spotlight_history()[0].handle;
    assert_eq!(r.effect_status(handle), Some(crate::EffectStatus::Expired));
    assert_eq!(r.owned_spotlights().count(), 1);
    assert!(!r.set_effect_active(handle, true));
    assert_eq!(r.unit(two).stars, 3);
    assert_eq!(
        r.card_pool().unwrap().remaining(ch),
        stock.saturating_sub(6)
    );
    assert!(r.can_sell_unit(two));
    r.swap_positions(Position::Bench(0), Position::Field(1))
        .unwrap();
    r.enter_member_node();
    assert_eq!(
        r.card_pool().unwrap().remaining(ch),
        stock.saturating_sub(6)
    );
    g.session.route.index = 15;
    let mode = SpotlightMode::Reselect(handle);
    assert!(g.can_offer_spotlights(mode));
    choose(&mut g, mode, 100400, one);
    assert_eq!(
        g.session.run.effect_status(handle),
        Some(crate::EffectStatus::Retired)
    );
    assert_eq!(g.session.run.unit(two).stars, 3);

    fork.session.route.index = 15;
    let h = fork.session.run.spotlight_history()[0].handle;
    choose(&mut fork, SpotlightMode::Reselect(h), 100400, one);
    assert_eq!(
        fork.session.run.effect_status(h),
        Some(crate::EffectStatus::Retired)
    );
    assert!(fork.session.run.can_sell_unit(two));
    assert!(fork.session.run.card_pool().unwrap().drawable(ch) > 0);
    fork.session
        .run
        .refresh_shop_at_cost(crate::CharacterCost::TWO, |_| 0);
    assert_eq!(fork.session.run.offers()[0], Some(ch));
    for _ in 0..6 {
        fork.session.run.enter_member_node();
    }
    assert_eq!(fork.session.run.unit(two).stars, 2);
}

#[test]
fn retreat_blocks_new_shop_draws_without_consuming_stock() {
    let (mut g, [_, two, ..]) = setup();
    let ch = g.session.run.unit(two).character;
    let before = g.session.run.card_pool().unwrap().remaining(ch);
    choose(&mut g, SpotlightMode::Boss, 110102, two);
    let r = &mut g.session.run;
    assert_eq!(r.card_pool().unwrap().drawable(ch), 0);
    r.refresh_shop_at_cost(crate::CharacterCost::TWO, |_| 0);
    assert!(!r.offers().contains(&Some(ch)));
    r.refresh_shop(|_| 0);
    assert!(!r.offers().contains(&Some(ch)));
    assert_eq!(r.card_pool().unwrap().remaining(ch), before);
    for _ in 0..5 {
        r.enter_member_node();
    }
    assert_eq!(r.card_pool().unwrap().drawable(ch), 0);
    assert!(r.sell_unit(two) > 0);
    assert!(r.card_pool().unwrap().drawable(ch) > 0);
}

#[test]
fn social_guarantee_uses_the_shop_tier_but_charges_the_seven_cost_form() {
    for light in [100101, 120102] {
        let (mut g, [one, two, _, hero, five]) = setup_with_first(1);
        let r = &mut g.session.run;
        let aha = r.unit(hero).character;
        let holder = r.unit(one).character;
        let mut rules = crate::MoonLordRules::new(
            aha,
            r.catalog.s2_trait(200202).unwrap(),
            r.catalog.s2_trait(100502).unwrap(),
        );
        rules.moon_required = 1;
        assert!(r.enable_moon_lord(rules));
        for _ in 0..4 {
            r.grant_reward_character(aha);
        }
        assert_eq!(r.character_cost(aha), 7);
        for id in [two, five] {
            let ch = r.unit(id).character;
            r.pool.as_mut().unwrap().set_role_locked(ch, true);
        }
        choose(&mut g, SpotlightMode::Boss, light, one);
        let r = &mut g.session.run;
        let stock = r.card_pool().unwrap().remaining(aha);
        for (level, available) in [(5, false), (8, true)] {
            assert!(r.set_shop_progress(level, 0));
            assert_eq!(r.shop_cost_odds()[4] > 0, available);
            r.buy_shop_refresh(|_| 0).unwrap();
            assert_eq!(r.offers(), &[Some(holder)]);
            r.buy_shop_refresh(|_| 0).unwrap();
            assert_eq!(r.spotlight_history()[0].progress, 0);
            if available {
                assert_eq!(r.offers(), &[Some(aha)]);
                assert_eq!(r.shop_unit_price(0), Some(7));
                assert_eq!(r.card_pool().unwrap().remaining(aha), stock - 1);
            } else {
                assert_eq!(r.offers(), &[Some(holder)]);
                assert_eq!(r.card_pool().unwrap().remaining(aha), stock);
            }
        }
    }
}

#[test]
fn seven_cost_aha_uses_twenty_entries_but_procures_five_cost_offers() {
    use crate::effect::{Effect, Trigger};
    let (mut g, [_, _, _, hero, _]) = setup();
    let r = &mut g.session.run;
    let aha = r.unit(hero).character;
    let mut rules = crate::MoonLordRules::new(
        aha,
        r.catalog.s2_trait(200202).unwrap(),
        r.catalog.s2_trait(100502).unwrap(),
    );
    rules.moon_required = 1;
    assert!(r.enable_moon_lord(rules));
    for _ in 0..4 {
        r.grant_reward_character(aha);
    }
    assert_eq!(r.character_cost(aha), 7);
    let form = r.character_form(aha);
    assert_eq!(form.character.pool_entry(), aha.pool_entry());
    assert_eq!(form.cost, crate::CharacterCost::SEVEN);
    assert_eq!(form.cost.shop_tier(), crate::ShopTier::FIVE);
    let mut exact = r.clone();
    exact.refresh_shop_at_cost(crate::CharacterCost::SEVEN, |_| 0);
    assert_eq!(exact.offers()[0], Some(aha));
    assert_eq!(exact.shop_unit_price(0), Some(7));
    assert!(!r.characters_at_cost(4).any(|ch| ch == aha));
    assert!(!r.characters_at_cost(5).any(|ch| ch == aha));
    assert!(r.characters_at_cost(7).eq([aha]));
    let mut shopper = r.clone();
    shopper
        .swap_positions(Position::Field(3), Position::Bench(0))
        .unwrap();
    shopper.bind_effects(
        crate::EffectSource::Equipment(42),
        &[Effect::On(Trigger::RefreshTier {
            every: 5,
            first: false,
            cost: None,
        })],
    );
    for _ in 0..4 {
        shopper.refresh_shop(|_| 0);
        assert_ne!(
            shopper.offers()[0],
            Some(shopper.catalog.character_id(5, 0))
        );
    }
    // 七费没有同费候选，乱流保留原来的阿哈。
    let mut turbulent = shopper.clone();
    turbulent
        .companion
        .init(crate::companion::CompanionRoll::fixture(105002).select(false));
    turbulent.start_welt(&mut |_| 0);
    turbulent.enter_companion(crate::route::ROUTE[1], &mut |_| 0);
    assert_eq!(turbulent.bench()[0].unwrap().unit(), Some(hero));
    assert_eq!(turbulent.unit(hero).character, aha);
    assert_eq!(turbulent.character_cost(aha), 7);
    // 相同的第五次刷新，区间首张是普通五费，末张是七费阿哈。
    let mut five_first = shopper.clone();
    five_first
        .swap_positions(Position::Field(4), Position::Bench(0))
        .unwrap();
    five_first.refresh_shop(|n| n - 1);
    assert_eq!(five_first.offers()[0], Some(aha));

    let mut last = shopper.clone();
    let before = last.card_pool().unwrap().remaining(aha);
    last.refresh_shop(|n| n - 1);
    assert_eq!(last.offers()[0], Some(aha));
    assert_eq!(last.shop_unit_price(0), Some(7));
    assert_eq!(last.card_pool().unwrap().remaining(aha), before - 1);
    last.refresh_shop_at_cost(crate::CharacterCost::FIVE, |n| n - 1);
    assert_eq!(last.offers()[0], Some(last.catalog.character_id(5, 0)));
    assert_eq!(last.card_pool().unwrap().remaining(aha), before);
    shopper.refresh_shop(|_| 0);
    assert_eq!(
        shopper.offers()[0],
        Some(shopper.catalog.character_id(5, 0))
    );
    assert_eq!(shopper.character_cost(aha), 7);
    choose(&mut g, SpotlightMode::Boss, 110102, hero);
    let r = &mut g.session.run;
    assert_eq!(r.retreat_remaining(hero), Some(20));
    assert_eq!(r.card_pool().unwrap().drawable(aha), 0);
    for _ in 0..19 {
        r.enter_member_node();
    }
    assert_eq!(r.retreat_remaining(hero), Some(1));
    r.enter_member_node();
    assert_eq!(r.retreat_remaining(hero), None);
    assert_eq!(r.unit(hero).stars, 3);
}

#[test]
fn retreat_uses_formal_entries_from_first_to_last_boss() {
    for (i, wait) in [2, 5, 8, 11, 14].into_iter().enumerate() {
        let (mut g, ids) = setup_with_first(1);
        let hero = ids[i];
        if i == 2 {
            g.session.run.unit_mut(hero).stars = 2;
        }
        choose(&mut g, SpotlightMode::Boss, 110102, hero);
        let r = &mut g.session.run;
        assert_eq!(r.retreat_remaining(hero), Some(wait));
        if i == 4 {
            let route = &mut g.session.route;
            for _ in 0..14 {
                route.advance(r, |_| 0);
            }
            assert_eq!(route.current().id, "3-7");
            assert_eq!(r.retreat_remaining(hero), Some(2));
        }
    }
}

#[test]
fn retreat_reselection_can_displace_only_the_released_copy() {
    let (mut g, [_, two, _, four, ..]) = setup();
    g.session.run.board.resize_bench(1);
    choose(&mut g, SpotlightMode::Boss, 110102, two);
    g.session.route.index = 15;
    let r = g.session().run();
    let mode = SpotlightMode::Reselect(r.spotlight_history()[0].handle);
    let option = SpotlightOption::s2(110102).unwrap();
    assert_eq!(
        r.validate_spotlight_pick(option, four),
        Err(SpotlightError::InvalidTarget)
    );
    assert!(r.validate_spotlight_pick_in(mode, option, four).is_ok());
    choose(&mut g, mode, 110102, four);
    let r = g.session().run();
    assert_eq!(r.retreat_remaining(two), None);
    assert_eq!(r.retreat_remaining(four), Some(11));
    assert_eq!(r.overflow()[0].unwrap().unit(), Some(two));
    assert_eq!(r.bench()[0].unwrap().unit(), Some(four));
    assert!(r.can_sell_unit(two));
    assert!(!r.can_sell_unit(four));
}

#[test]
fn retreat_makes_room_on_a_full_bench_and_survives_rotations() {
    let (mut g, [one, _, _, four, ..]) = setup();
    let r = &mut g.session.run;
    for i in 0..r.bench().len() {
        let id = r.insert_unit(Unit {
            character: r.unit(one).character,
            stars: 1,
        });
        r.set_position(Position::Bench(i), Some(id)).unwrap();
    }
    choose(&mut g, SpotlightMode::Boss, 110102, four);
    let r = &mut g.session.run;
    assert_eq!(r.retreat_remaining(four), Some(11));
    assert_eq!(r.bench()[0].unwrap().unit(), Some(four));
    let displaced = r.overflow()[0].unwrap().unit().unwrap();
    assert!(r.sell_unit(displaced) > 0);
    r.swap_positions(Position::Bench(0), Position::Bench(8))
        .unwrap();
    let ch = r.unit(four).character;
    r.reroll_bench(6..9, |_| 0);
    assert_eq!(r.unit(four).character, ch);
    assert!(!r.can_sell_unit(four));
}

#[test]
fn usurper_bonuses_depend_on_issued_node_kind() {
    for (index, expected) in [(3, 35), (6, 70), (8, 70), (7, 35)] {
        let (mut g, [one, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, 110201, one);
        assert_eq!(bonus(&g, one).lucky_damage, 35);
        g.session.route.index = index;
        let signed = g
            .session
            .start_branch((index == 6).then_some(1), || 7)
            .unwrap();
        assert_eq!(
            g.session().battle_roster(signed.id).unwrap().members[0]
                .investment
                .lucky_damage,
            expected
        );
    }
}

#[test]
fn boots_replace_ordinary_implant_and_count_owned_materials_on_field() {
    let (mut g, [one, two, _, _, five]) = setup();
    let r = &mut g.session.run;
    let plain = r.add_equipment(352601);
    assert!(r.equip_from_bag(plain, one));
    for (id, item) in [(one, 350201), (two, 47030101), (five, 350201)] {
        let instance = r.add_equipment(item);
        assert!(r.equip_from_bag(instance, id));
    }
    choose(&mut g, SpotlightMode::Boss, 110202, one);
    assert_eq!(bonus(&g, one).speed, 45);
    assert!(g.session.run.equipped_implant(one).is_none());
    assert!(!g.session.run.equip_from_bag(plain, one));
    assert_eq!(
        g.session.run.spotlight_implant(one),
        Some(SpotlightImplant::AntiGravityBoots)
    );
    submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
    assert_eq!(bonus(&g, one).speed, 40);
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
    assert_eq!(
        roster.members[0].spotlight,
        Some(BattleSpotlight::Boots {
            implant: SpotlightImplant::AntiGravityBoots,
            speed_per_turn: 12
        })
    );
}
