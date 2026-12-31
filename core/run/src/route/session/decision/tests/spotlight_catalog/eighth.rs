//! 110801 至 120202。战果通过真实操作提交，覆盖重复签发、结算校验和持有者离场。
use super::*;
use crate::{BenchOccupant, EquipmentBoxKind, spotlight::BattleSpotlight};

#[test]
fn four_dimensional_bond_requires_cost_four_and_only_pays_once_per_entry() {
    let (mut g, [one, _, _, four, ..]) = setup();
    let opt = SpotlightOption::s2(110801).unwrap();
    assert_eq!(
        g.session.run.validate_spotlight_pick(opt, one),
        Err(SpotlightError::InvalidTarget)
    );
    choose(&mut g, SpotlightMode::Boss, opt.id, four);
    let b = bonus(&g, four);
    assert_eq!(
        (b.damage, b.speed, b.power, b.lucky_chance, b.lucky_damage),
        (15, 15, 15, 15, 15)
    );
    assert_eq!(bonus(&g, one), MemberBonuses::ZERO);
    let r = &mut g.session.run;
    let bond = r.catalog.s2_trait(400202).unwrap();
    assert_eq!(r.trait_status(bond).active_threshold, 1);
    r.enter_member_node();
    assert!(r.bench().iter().all(Option::is_none));
    r.add_extra_trait(r.unit(one).character, bond);
    assert_eq!(r.trait_status(bond).active_threshold, 2);
    r.enter_member_node();
    let books = |r: &crate::RunState| {
        r.bench().iter().flatten().filter(|slot|
        matches!(slot,BenchOccupant::Box(item) if item.kind==EquipmentBoxKind::Hiring(4))).count()
    };
    assert_eq!(books(r), 1);
    r.swap_positions(Position::Field(3), Position::Bench(2))
        .unwrap();
    r.enter_member_node();
    assert_eq!(books(r), 1);
    r.swap_positions(Position::Field(3), Position::Bench(2))
        .unwrap();
    r.enter_member_node();
    assert_eq!(books(r), 2);
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
    assert!(roster.members[3].trait_ids.contains(&400202));
}

#[test]
fn blue_star_spreads_from_pre_entry_snapshot_and_keeps_marks_on_repurchase() {
    let (mut g, [one, two, three, four, five]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 110901, one);
    assert_eq!((bonus(&g, one).power, bonus(&g, one).speed), (30, 10));
    assert_eq!(bonus(&g, two).power, 0);
    let b = start(&mut g);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    assert_ne!(b.id, retry.id);
    assert_eq!(bonus(&g, one).power, 30);
    submit(&mut g, win(retry.id, &mut vec![]));
    assert_eq!((bonus(&g, one).power, bonus(&g, two).speed), (45, 5));
    for x in [three, four, five] {
        assert_eq!(bonus(&g, x).power, 0);
    }
    let mut fork = g.clone();
    let mut draws = Vec::new();
    g.session.run.spread_blue_stars(&mut |n| {
        draws.push(n);
        0
    });
    assert_eq!(draws, [3, 2]);
    assert_eq!(bonus(&g, one).power, 75);
    assert_eq!(bonus(&fork, one).power, 45);
    let r = &mut fork.session.run;
    let ch = r.unit(two).character;
    assert!(r.sell_unit(two) > 0);
    assert_eq!(bonus(&fork, one).power, 30);
    let r = &mut fork.session.run;
    let other = r.insert_unit(Unit {
        character: ch,
        stars: 1,
    });
    r.set_position(Position::Field(1), Some(other)).unwrap();
    assert_eq!(bonus(&fork, other).power, 15);
    submit(
        &mut fork,
        Action::Swap(Position::Field(0), Position::Bench(0)),
    );
    assert_eq!(bonus(&fork, other).power, 0);
    fork.session
        .run
        .spread_blue_stars(&mut |_| panic!("benched source"));
    submit(
        &mut fork,
        Action::Swap(Position::Field(0), Position::Bench(0)),
    );
    assert_eq!(bonus(&fork, other).power, 15);
    let h = fork.session.run.spotlight_history()[0].handle;
    choose(&mut fork, SpotlightMode::Reselect(h), 110901, three);
    assert_eq!(bonus(&fork, other).power, 0);
    assert_eq!(bonus(&fork, three).power, 30);
}

#[test]
fn blue_star_also_marks_the_second_current_protagonist() {
    let (mut g, [one, two, three, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 110901, one);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100900, two);
    assert_eq!(bonus(&g, one).power, 45);
    assert_eq!(bonus(&g, two).power, 15);
    let h = g.session.run.spotlight_history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(h), 100900, three);
    assert_eq!(bonus(&g, two).power, 0);
    assert_eq!(bonus(&g, three).power, 15);
    let b = start(&mut g);
    submit(&mut g, win(b.id, &mut vec![]));
    assert_eq!(bonus(&g, one).power, 75);
}

fn loss(attempt: AttemptId, progress: f64, drops: &mut Vec<CrystalDrop>) -> Action<'_> {
    Action::Finish {
        attempt,
        result: NodeResult::Loss,
        progress,
        report: BattleReport::default(),
        drops,
    }
}

#[test]
fn wish_uses_the_fighting_lineup_before_scapegoat_is_sold() {
    let mut catalog =
        CharacterCatalog::new([2, 1, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[150102, 150302, 150502]).unwrap();
    let moon = catalog
        .define_s2_trait(100302, TraitKind::Faction, [3, 5, 7, 9])
        .unwrap();
    let roles = [150102, 150302, 150502].map(|id| catalog.s2_character(id).unwrap());
    for ch in roles {
        catalog.set_innate_traits(ch, [moon]);
    }
    let mut run = crate::RunState::empty(
        Layout {
            offers: 0,
            field: 5,
            bench: 2,
        },
        catalog.into(),
    );
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    assert!(run.set_shop_progress(3, 0));
    for (i, character) in roles.into_iter().enumerate() {
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Field(i), Some(unit)).unwrap();
    }
    run.enable_spotlights(SpotlightRules::default());
    assert!(run.enable_wish(moon, Default::default()));
    run.enable_moon_game(crate::MoonRoute::Wish);
    let source = run.field()[2].unwrap();
    let mut g = MatchSession::new(
        run,
        RouteProgress {
            index: 8,
            ..Default::default()
        },
    )
    .unwrap()
    .into_decisions(|_| 0);
    choose(&mut g, SpotlightMode::Boss, 110902, source);
    let first = start(&mut g);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    assert!(
        g.step(
            g.decision().0,
            loss(first.id, 0., &mut vec![]),
            |_| panic!()
        )
        .is_err()
    );
    assert_eq!(g.session().run().wish_progress().unwrap().points, 0);
    let mut won = g.clone();
    submit(&mut won, win(retry.id, &mut vec![]));
    assert_eq!(won.session().run().wish_progress().unwrap().points, 7);
    submit(&mut g, loss(retry.id, 0., &mut vec![]));
    let r = g.session().run();
    assert!(!r.has_unit(source));
    assert_eq!(r.trait_status(moon).members, 2);
    assert_eq!(r.wish_progress().unwrap().points, 4);
}

#[test]
fn scapegoat_only_sells_on_valid_final_defeat_and_reselects_for_free() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 110902, two);
    let r = &mut g.session.run;
    let gear = r.add_equipment(350201);
    assert!(r.equip_from_bag(gear, two));
    r.set_health(Health {
        current: 1,
        maximum: 100,
    });
    let before = r.coins();
    let sale = r.sale_price(two);
    let b = start(&mut g);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    let rev = g.decision().0;
    for (attempt, p, expected) in [
        (b.id, 0., FinishNodeError::StaleAttempt),
        (retry.id, f64::NAN, FinishNodeError::InvalidProgress),
    ] {
        assert_eq!(
            g.step(rev, loss(attempt, p, &mut vec![]), |_| panic!())
                .unwrap_err(),
            ActionError::Finish(expected)
        );
        assert_eq!(g.decision().0, rev);
        assert!(g.session.run.has_unit(two));
        assert_eq!(g.session.run.coins(), before);
        assert!(g.session.run.pending_spotlight_reselection().is_none());
    }
    let mut won = g.clone();
    submit(&mut won, win(retry.id, &mut vec![]));
    assert!(won.session.run.has_unit(two));
    let ActionResult::Settlement(paid) = submit(&mut g, loss(retry.id, 0., &mut vec![])) else {
        panic!()
    };
    let r = &g.session.run;
    assert_eq!(paid.gold.streak_after, 1);
    assert_eq!(r.health().current, 1);
    assert_eq!(r.coins(), before + sale + paid.gold.total());
    assert!(!r.has_unit(two));
    assert!(
        r.equipment()
            .iter()
            .any(|e| e.instance_id == gear && e.location == crate::EquipmentLocation::Bag)
    );
    let Decision::NeedSpotlightReselection(h) = g.decision().1 else {
        panic!("{:?}", g.decision().1)
    };
    assert!(!g.can_offer_spotlights(SpotlightMode::Promotion(h)));
    choose(&mut g, SpotlightMode::Defeat(h), 100900, one);
    let next = g.session.run.owned_spotlights().next().unwrap().handle;
    assert!(g.can_offer_spotlights(SpotlightMode::Reselect(next)));
    assert_eq!(g.session.run.spotlight_difficulty(), 0);
}

#[test]
fn scapegoat_waits_for_an_eligible_replacement_when_alone() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 110902, one);
    for i in 1..5 {
        submit(&mut g, Action::Swap(Position::Field(i), Position::Bench(i)));
    }
    let b = start(&mut g);
    submit(&mut g, loss(b.id, 0., &mut vec![]));
    let h = g.session.run.pending_spotlight_reselection().unwrap();
    assert_eq!(g.decision().1, Decision::Preparation);
    assert!(!g.can_offer_spotlights(SpotlightMode::Defeat(h)));
    // 空场时可以整理阵容，但不能以免战、茶歇或直接领奖绕过这次重选。
    let mut pending = g.session.clone();
    pending.run.bind_effects(
        crate::EffectSource::Equipment(42),
        &[crate::effect::Effect::Replace(
            crate::effect::Replacement::SkipBattles(1),
        )],
    );
    use crate::route::StartBattleError::MissingSpotlight;
    assert!(!pending.can_skip_battle());
    assert_eq!(
        pending.skip_battle(|_| panic!()).unwrap_err(),
        MissingSpotlight
    );
    assert_eq!(pending.run.remaining_battle_skips(), 1);
    pending.route.index = 14; // 2-6
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: Box::new([CrystalReward::Coins(1)]),
    }];
    let expected = FinishNodeError::PendingPreparation(MissingSpotlight);
    assert_eq!(
        pending
            .claim_tea_break(&mut drops, |_| panic!())
            .unwrap_err(),
        expected
    );
    assert_eq!(
        pending
            .route
            .finish_reward_node(&mut pending.run, 0, &mut drops, |_| panic!())
            .unwrap_err(),
        expected
    );
    assert_eq!(drops.len(), 1);
    submit(&mut g, Action::Swap(Position::Bench(1), Position::Field(0)));
    assert_eq!(g.decision().1, Decision::NeedSpotlightReselection(h));
    choose(&mut g, SpotlightMode::Defeat(h), 100900, two);
    start(&mut g);
}

#[test]
fn rescue_is_not_a_perfect_victory_and_requires_participation() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 110902, one);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100112, two);
    let mut locked = g.clone();
    let r = &mut locked.session.run;
    r.bind_effects(
        crate::InvestmentId::from_id(253901).unwrap().into(),
        &[crate::effect::Effect::On(
            crate::effect::Trigger::RetainParticipants,
        )],
    );
    assert!(
        r.validate_spotlight_pick(SpotlightOption::s2(110902).unwrap(), one)
            .is_err()
    );
    assert!(r.can_sell_unit(one));
    let battle = start(&mut locked);
    submit(&mut locked, loss(battle.id, 0., &mut vec![]));
    let r = &locked.session.run;
    assert!(r.is_retained(one) && r.has_unit(one));
    assert!(r.health().current < 100);
    assert!(r.pending_spotlight_reselection().is_none());
    let mut benched = g.clone();
    submit(
        &mut benched,
        Action::Swap(Position::Field(0), Position::Bench(0)),
    );
    let b = start(&mut benched);
    submit(&mut benched, loss(b.id, 0., &mut vec![]));
    assert!(benched.session.run.has_unit(one));
    assert!(benched.session.run.health().current < 100);
    assert!(
        benched
            .session
            .run
            .pending_spotlight_reselection()
            .is_none()
    );
    let b = start(&mut g);
    submit(&mut g, loss(b.id, 100., &mut vec![]));
    assert_eq!(g.session.run.spotlight_history()[1].progress, 0);
    assert!(!g.session.run.has_unit(one));
}

#[test]
fn overload_pays_the_completed_promotion_contract_in_the_purchase_step() {
    for roll in [29, 30] {
        let (mut g, [_, two, ..]) = setup();
        let r = &mut g.session.run;
        r.companion
            .init(crate::companion::CompanionRoll::fixture(108001).select(false));
        r.begin_contract(&mut |_| 0);
        let ch = r.unit(two).character;
        r.grant_reward_character(ch);
        r.set_offer(0, Some(ch));
        choose(&mut g, SpotlightMode::Boss, 120101, two);
        g.step(g.decision().0, Action::Buy(0), |n| {
            assert_eq!(n, 100);
            roll
        })
        .unwrap();
        let r = g.session().run();
        let hit = roll == 29;
        assert_eq!(r.positioned_copies(ch, 2).count(), 1 + usize::from(hit));
        let contract = r.companion_contract().unwrap();
        assert_eq!(contract.progress, u32::from(hit));
        assert_eq!(contract.complete, hit);
        let balance = if hit { 106 } else { 98 };
        assert_eq!(r.coins(), balance);
        submit(&mut g, Action::LockShop(true));
        assert_eq!(g.session().run().coins(), balance);
    }
}

#[test]
fn overload_checks_real_acquisitions_once_even_on_bench_and_in_forks() {
    let (mut g, [_, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 120101, two);
    submit(&mut g, Action::Swap(Position::Field(1), Position::Bench(0)));
    let r = &mut g.session.run;
    let ch = r.unit(two).character;
    let stock = r.card_pool().unwrap().remaining(ch);
    r.enter_member_node();
    assert!(!r.has_pending_shop_rewards());
    r.enter_member_node();
    assert!(r.has_pending_shop_rewards());
    let mut fork = r.clone();
    let mut rolls = 0;
    r.resolve_shop_rewards(|n| {
        assert_eq!(n, 100);
        rolls += 1;
        assert_eq!(rolls, 1);
        29
    });
    fork.resolve_shop_rewards(|_| 30);
    assert_eq!(r.positioned_copies(ch, 1).count(), 2);
    assert_eq!(fork.positioned_copies(ch, 1).count(), 1);
    assert_eq!(r.card_pool().unwrap().remaining(ch), stock - 2);
    assert_eq!(fork.card_pool().unwrap().remaining(ch), stock - 1);
    let h = r.spotlight_history()[0].handle;
    assert!(r.set_effect_active(h, false));
    r.grant_reward_character(ch);
    assert_eq!(r.positioned_copies(ch, 2).count(), 2);
    r.resolve_shop_rewards(|_| panic!("inactive source"));
}

#[test]
fn overload_and_projector_merge_and_account_for_the_full_bench() {
    let (mut g, [first, two, ..]) = setup_with_first(1);
    let r = &mut g.session.run;
    let ch = r.unit(first).character;
    r.grant_reward_character(ch);
    for i in 1..9 {
        let other = r.insert_unit(Unit {
            character: r.unit(two).character,
            stars: 1,
        });
        r.set_position(Position::Bench(i), Some(other)).unwrap();
    }
    r.grant_consumable(crate::Consumable::EmployeeProjector);
    r.set_offer(0, Some(ch));
    choose(&mut g, SpotlightMode::Boss, 120101, first);
    for action in [
        Action::Buy(0),
        Action::UseProjector {
            kind: crate::ProjectorKind::Employee,
            target: first,
        },
    ] {
        let mut game = g.clone();
        let mut draws = 0;
        game.step(game.decision().0, action, |n| {
            assert_eq!(n, 100);
            draws += 1;
            assert_eq!(draws, 1);
            0
        })
        .unwrap();
        let r = &game.session.run;
        assert_eq!(draws, 1);
        assert_eq!(r.unit(first).stars, 2);
        assert_eq!(r.positioned_copies(ch, 1).count(), 1);
        assert!(!r.has_pending_shop_rewards());
        assert!(!r.has_overflow_occupants());
    }
}

#[test]
fn social_master_shares_manual_guarantee_and_only_counts_each_unit_once() {
    let (mut g, [one, two, ..]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 120102, one);
    assert_eq!(bonus(&g, one).damage, 35);
    assert_eq!(bonus(&g, two).damage, 0);
    submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
    assert_eq!(bonus(&g, one).damage, 28);
    let r = &mut g.session.run;
    r.grant_free_refreshes(1);
    r.buy_shop_refresh(|_| 0).unwrap();
    r.auto_refresh_shop(|_| 0);
    assert_eq!(r.spotlight_history()[0].progress, 1);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.offers(), &[Some(r.unit(two).character)]);
    assert_eq!(r.spotlight_history()[0].progress, 0);
}

#[test]
fn lucky_hero_tracks_current_chance_not_only_its_passive() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 120201, one);
    let b = bonus(&g, one);
    assert_eq!((b.lucky_chance, b.lucky_damage), (20, 0));
    let signed = start(&mut g);
    let roster = g.session().battle_roster(signed.id).unwrap();
    let rule = roster.members[0].spotlight.unwrap();
    assert_eq!(rule, BattleSpotlight::LuckyHero);
    assert_eq!(rule.extra_lucky_damage(20.), 20.);
    assert_eq!(rule.extra_lucky_damage(83.5), 83.5);
    assert_eq!(BattleSpotlight::Turbo.extra_lucky_damage(45.), 0.);
}

#[test]
fn armed_entry_and_treasure_copy_nested_drops_with_independent_ids() {
    let (mut g, [hero, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 120202, hero);
    g.session.route.index = 2;
    g.session.route.stage = crate::route::RouteStage::InvestmentChoice;
    g.session
        .route
        .grant_investment(
            &mut g.session.run,
            crate::InvestmentId::from_id(302001).unwrap(),
            |_| 0,
        )
        .unwrap();
    g.session.route.index = 6;
    let start = g.session.start_branch(Some(1), || 7).unwrap();
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: Box::new([
            CrystalReward::Coins(2),
            CrystalReward::Crystal(CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: Box::new([CrystalReward::Coins(7)]),
            }),
        ]),
    }];
    submit(&mut g, win(start.id, &mut drops));
    assert!(drops.is_empty());
    let r = &mut g.session.run;
    let coins = r.coins();
    let parents = r.pending_crystals().collect::<Vec<_>>();
    assert_eq!(parents.len(), 4);
    let mut children = Vec::new();
    for (i, &(parent, color)) in parents.iter().enumerate() {
        assert_eq!(color, CrystalQuality::Blue);
        let receipt = r.open_crystal(parent).unwrap();
        let [CrystalReward::Coins(2), CrystalReward::Crystal(child)] = *receipt else {
            panic!()
        };
        assert!(!children.contains(&child));
        assert!(r.open_crystal(parent).is_none());
        children.push(child);
        assert!(
            r.pending_crystals()
                .take(3 - i)
                .eq(parents[i + 1..].iter().copied())
        );
        assert_eq!(r.pending_crystals().len(), 4);
    }
    assert_eq!(r.coins(), coins + 8);
    for child in children {
        assert_eq!(&*r.open_crystal(child).unwrap(), &[CrystalReward::Coins(7)]);
    }
    assert_eq!(r.coins(), coins + 36);
    assert_eq!(r.pending_crystals().len(), 0);
}

#[test]
fn treasure_multiplies_each_original_encounter_drop_with_investment() {
    use crate::effect::{Effect, Modifier};
    let (mut base, [one, ..]) = setup();
    choose(&mut base, SpotlightMode::Boss, 120202, one);
    let b = bonus(&base, one);
    assert_eq!((b.healing, b.shield), (20, 20));
    for (index, field, investment, expected) in [
        (6, true, false, 2),
        (6, true, true, 4),
        (6, false, true, 2),
        (6, false, false, 1),
        (8, true, true, 1),
    ] {
        let mut g = base.clone();
        if !field {
            submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
        }
        if investment {
            g.session.run.bind_effects(
                crate::EffectSource::Equipment(42),
                &[Effect::Modify(Modifier::EncounterRewards(2))],
            );
        }
        g.session.route.index = index;
        let old = g
            .session
            .start_branch((index == 6).then_some(1), || 7)
            .unwrap();
        let ActionResult::Battle(b) = submit(&mut g, Action::Restart) else {
            panic!()
        };
        let before = g.session.run.pending_crystals().len();
        let mut drops = vec![
            CrystalDrop {
                quality: CrystalQuality::White,
                contents: Box::new([CrystalReward::Coins(2)]),
            },
            CrystalDrop {
                quality: CrystalQuality::Blue,
                contents: Box::new([CrystalReward::Coins(1)]),
            },
        ];
        assert_eq!(
            g.step(g.decision().0, win(old.id, &mut drops), |_| panic!())
                .unwrap_err(),
            ActionError::Finish(FinishNodeError::StaleAttempt)
        );
        assert_eq!(drops.len(), 2);
        submit(&mut g, win(b.id, &mut drops));
        assert!(drops.is_empty());
        let run = &mut g.session.run;
        let awarded: Vec<_> = run.pending_crystals().skip(before).collect();
        assert_eq!(awarded.len(), 2 * expected);
        for (i, (id, quality)) in awarded.into_iter().enumerate() {
            let (color, gold) = if i < expected {
                (CrystalQuality::White, 2)
            } else {
                (CrystalQuality::Blue, 1)
            };
            assert_eq!(quality, color);
            assert_eq!(
                &*run.open_crystal(id).unwrap(),
                &[CrystalReward::Coins(gold)]
            );
        }
    }
}
