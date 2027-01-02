use super::*;

#[test]
fn ticket_prizes_and_gold_follow_only_the_final_attempt() {
    use crate::spotlight::TicketPrize::*;
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100300, one);
    let first = start(&mut g);
    assert!(first.required_stats.ticket_gold);
    let rule = g.session().battle_roster(first.id).unwrap().members[0]
        .spotlight
        .unwrap();
    for roll in 0..100 {
        assert_eq!(
            rule.ticket_prize(roll),
            Some(match roll {
                0..=69 => BasicAndSkillDamage(8),
                70..=91 => BasicAndSkillDamage(20),
                92..=97 => ExtraTurns {
                    points: 2,
                    turns: 1
                },
                _ => Gold(1),
            })
        );
    }
    assert_eq!(rule.ticket_prize(100), None);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    let mut fork = g.clone();
    let finish = |game: &mut DecisionSession, attempt, ticket_gold| {
        game.step(
            game.decision().0,
            Action::Finish {
                attempt,
                result: NodeResult::Win,
                progress: 100.0,
                report: BattleReport {
                    stats: Some(crate::route::session::BattleStats {
                        ticket_gold,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                drops: &mut vec![],
            },
            |_| 0,
        )
    };
    assert!(finish(&mut g, first.id, 8).is_err());
    assert!(
        g.step(g.decision().0, win(retry.id, &mut vec![]), |_| 0)
            .is_err()
    );
    let ActionResult::Settlement(payout) = finish(&mut g, retry.id, 3).unwrap() else {
        panic!()
    };
    assert_eq!(payout.gold.ticket_gold, 3);
    finish(&mut fork, retry.id, 0).unwrap();
    assert_eq!(
        g.session.run.economy.coins(),
        fork.session.run.economy.coins() + 3
    );
    assert!(finish(&mut g, retry.id, 3).is_err());
}

#[test]
fn unrelated_battles_cannot_claim_ticket_gold() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100301, one);
    let b = start(&mut g);
    assert!(!b.required_stats.ticket_gold);
    let ActionResult::Settlement(payout) = submit(
        &mut g,
        Action::Finish {
            attempt: b.id,
            result: NodeResult::Win,
            progress: 100.0,
            report: BattleReport {
                stats: Some(crate::route::session::BattleStats {
                    ticket_gold: 12,
                    ..Default::default()
                }),
                ..Default::default()
            },
            drops: &mut vec![],
        },
    ) else {
        panic!()
    };
    assert_eq!(payout.gold.ticket_gold, 0);
}

#[test]
fn salary_pays_once_per_participation() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100200, one);
    let r = &mut g.session.run;
    r.finish_member_battle(false, true, &mut |_| 0);
    r.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    let balance = r.economy.coins();
    r.enter_member_node();
    assert_eq!(r.economy.coins(), balance + 2);
    r.finish_member_battle(true, false, &mut |_| 0);
    r.enter_member_node();
    assert_eq!(r.economy.coins(), balance + 2);
}

#[test]
fn alchemy_rejects_unaffordable_choice_then_pays_once_unless_replaced() {
    let (mut g, [one, ..]) = setup();
    g.session.run.set_coins(19);
    submit(
        &mut g,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options: [100111, 100112].map(|id| SpotlightOption::s2(id).unwrap()),
        }),
    );
    let revision = g.decision().0;
    assert!(matches!(
        g.step(
            revision,
            Action::ChooseSpotlight {
                index: 0,
                unit: one
            },
            |_| 0
        ),
        Err(crate::route::session::ActionError::Spotlight(
            crate::spotlight::SpotlightError::InsufficientCoins
        ))
    ));
    assert_eq!(g.decision().0, revision);
    assert_eq!(g.session.run.economy.coins(), 19);
    assert!(g.session.run.spotlights.history().is_empty());
    g.session.run.set_coins(20);
    submit(
        &mut g,
        Action::ChooseSpotlight {
            index: 0,
            unit: one,
        },
    );
    assert_eq!(g.session.run.economy.coins(), 0);
    for _ in 0..2 {
        g.session.run.enter_member_node();
    }
    assert_eq!(g.session.run.economy.coins(), 0);
    assert_eq!(bonus(&g, one).power, 0);
    let mut fork = g.clone();
    fork.session.route.index = 12;
    let handle = fork.session.run.spotlights.history()[0].handle;
    choose(&mut fork, SpotlightMode::Reselect(handle), 100004, one);
    fork.session.run.enter_member_node();
    assert_eq!(fork.session.run.economy.coins(), 0);
    assert_eq!(bonus(&fork, one).power, 0);
    g.session.run.enter_member_node();
    assert_eq!(bonus(&g, one).power, 80);
    assert_eq!(g.session.run.economy.coins(), 40);
    g.session.run.enter_member_node();
    assert_eq!(g.session.run.economy.coins(), 40);
}

#[test]
fn streak_halves_down_and_pauses_when_benched() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100112, one);
    for _ in 0..3 {
        g.session.run.finish_member_battle(true, false, &mut |_| 0);
    }
    assert_eq!((bonus(&g, one).power, bonus(&g, one).speed), (75, 15));
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    g.session.run.finish_member_battle(false, true, &mut |_| 0);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(bonus(&g, one).power, 75);
    g.session.run.finish_member_battle(false, false, &mut |_| 0);
    assert_eq!((bonus(&g, one).power, bonus(&g, one).speed), (25, 5));
    g.session.run.finish_member_battle(false, true, &mut |_| 0);
    assert_eq!(bonus(&g, one).power, 0);
}

#[test]
fn earned_reward_and_suppressed_stacks_survive_reselection_in_one_fork() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100106, one);
    submit(&mut g, Action::Shop(ShopAction::Refresh));
    g.session.run.finish_member_battle(true, false, &mut |_| 0);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100407, one);
    let old = g.session.run.spotlights.history()[1].handle;
    let mut fork = g.clone();
    submit(&mut fork, Action::Shop(ShopAction::Refresh));
    choose(&mut fork, SpotlightMode::Reselect(old), 100200, two);
    let r = &mut fork.session.run;
    r.enter_member_node();
    assert_eq!(r.free_shop_refreshes(), 1);
    assert_eq!(r.spotlights.history().len(), 3);
    assert_eq!(
        r.spotlights
            .owned()
            .map(|r| r.selected.id)
            .collect::<Vec<_>>(),
        [100106, 100200]
    );
    assert!(!r.set_effect_active(old, true));
    assert_eq!(bonus(&fork, two).power_basis_points, 50);
    assert_eq!(bonus(&g, two).power_basis_points, 0);
    assert_eq!(g.session.run.spotlights.history().len(), 2);
    assert_eq!(g.session.run.free_shop_refreshes(), 0);
}

#[test]
fn investment_promotion_stacks_with_spotlight_and_forked_disable() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100008, one);
    for id in [201601, 350301, 350701] {
        g.session
            .route
            .grant_investment(
                &mut g.session.run,
                InvestmentId::from_id(id).unwrap(),
                |_| 0,
            )
            .unwrap();
    }
    let mut fork = g.clone();
    let handle = fork.session.run.spotlights.history()[0].handle;
    assert!(fork.session.run.set_effect_active(handle, false));
    let a = start(&mut g);
    let b = start(&mut fork);
    let left = g.session().battle_roster(a.id).unwrap();
    let right = fork.session().battle_roster(b.id).unwrap();
    assert_eq!(left.members[0].stars, right.members[0].stars);
    assert_eq!(
        left.members[0].investment.power,
        right.members[0].investment.power + 70
    );
}

#[test]
fn temporary_stars_do_not_promote_cards_and_real_merge_earns_an_extra_choice() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100001, one);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100002, two);
    // 同一名一费主角同时获得两项投资和光环，升星取高，额外强度保留。
    let mut mixed = g.clone();
    for id in [201601, 350301, 350701] {
        mixed
            .session
            .route
            .grant_investment(
                &mut mixed.session.run,
                InvestmentId::from_id(id).unwrap(),
                |_| 0,
            )
            .unwrap();
    }
    let signed = start(&mut mixed);
    let members = mixed.session().battle_roster(signed.id).unwrap().members;
    assert_eq!(signed.temporary_stars.len(), 2);
    assert_eq!((members[0].stars, members[0].investment.power), (4, 5));
    assert_eq!(members[1].stars, 3);
    assert_eq!(signed.investment.entry.wind_arrows, 4 + 3 + 3 + 1 + 1 + 8);
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
    assert_eq!((roster.members[0].stars, roster.members[1].stars), (4, 3));
    assert_eq!(
        (
            g.session().run().unit(one).stars,
            g.session().run().unit(two).stars
        ),
        (3, 2)
    );
    submit(&mut g, win(battle.id, &mut vec![]));
    assert!(g.session().run().pending_spotlight_reselection().is_none());
    g.session.route.index = 12;
    let run = &mut g.session.run;
    let character = run.unit(two).character;
    for i in 0..2 {
        crate::tests::place_unit(run, Position::Bench(i), character, 2);
    }
    let implant = run.add_equipment(352601);
    assert!(run.equip_from_bag(implant, two));
    run.finish_promotion((Position::Field(1), two), character);
    assert_eq!(
        run.items.equipped_implant(two).unwrap().instance_id,
        implant
    );
    let Decision::NeedSpotlightReselection(h) = g.decision().1 else {
        panic!()
    };
    let mut fork = g.clone();
    choose(&mut g, SpotlightMode::Promotion(h), 100004, one);
    assert_eq!(bonus(&g, one).lucky_damage, 30);
    let active = g
        .session()
        .run()
        .spotlights
        .history()
        .last()
        .unwrap()
        .handle;
    assert!(g.can_offer_spotlights(SpotlightMode::Reselect(active)));
    choose(&mut g, SpotlightMode::Reselect(active), 100003, two);
    assert_eq!(
        g.session()
            .run()
            .combat_stars(&g.session().run().spotlight_promotions(), one),
        4
    );
    assert_eq!(g.session().run().spotlights.owned().count(), 2);
    assert_eq!(fork.decision().1, Decision::NeedSpotlightReselection(h));
    choose(&mut fork, SpotlightMode::Promotion(h), 100008, two);
    assert_eq!(bonus(&fork, two).power, 70);
}

#[test]
fn scholar_credits_participation_once_and_scales_with_level() {
    for (id, amount) in [(100102, 2), (100103, 4)] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        assert_eq!(bonus(&g, two).power, 36);
        let r = &mut g.session.run;
        r.finish_member_battle(false, false, &mut |_| 0);
        r.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        r.enter_member_node();
        assert_eq!(r.economy.experience(), amount);
        r.finish_member_battle(false, false, &mut |_| 0);
        r.enter_member_node();
        assert_eq!(r.economy.experience(), amount);
        assert_eq!(bonus(&g, two).power, 0);
        assert!(g.session.run.set_shop_progress(7, 0));
        submit(
            &mut g,
            Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
        );
        assert_eq!(bonus(&g, one).power, 42);
    }
}

#[test]
fn copy_ticks_on_bench_and_restarts_after_grant() {
    let (mut g, [_, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100104, two);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(1), Position::Bench(0))),
    );
    let r = &mut g.session.run;
    r.enter_member_node();
    assert_eq!(r.spotlights.history()[0].progress, 1);
    r.enter_member_node();
    assert_eq!(r.spotlights.history()[0].progress, 0);
    assert_eq!(
        *r.unit(r.board.bench()[1].unwrap().unit().unwrap()),
        Unit {
            character: r.unit(two).character,
            stars: 1
        }
    );
}

#[test]
fn hunter_grants_two_same_cost_units_or_a_free_reselection() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100105, two);
    let b = start(&mut g);
    let mut fork = g.clone();
    submit(&mut g, win(b.id, &mut vec![]));
    let r = g.session().run();
    for slot in &r.board.bench()[..2] {
        assert_eq!(
            *r.unit(slot.unwrap().unit().unwrap()),
            Unit {
                character: r.unit(two).character,
                stars: 1
            }
        );
    }
    submit(
        &mut fork,
        Action::Finish {
            attempt: b.id,
            result: NodeResult::Loss,
            progress: 50.0,
            report: BattleReport::default(),
            drops: &mut vec![],
        },
    );
    let Decision::NeedSpotlightReselection(h) = fork.decision().1 else {
        panic!("{:?}", fork.decision().1)
    };
    assert!(!fork.can_offer_spotlights(SpotlightMode::Promotion(h)));
    choose(&mut fork, SpotlightMode::Defeat(h), 100004, one);
    let new = fork
        .session()
        .run()
        .spotlights
        .owned()
        .next()
        .unwrap()
        .handle;
    assert!(fork.can_offer_spotlights(SpotlightMode::Reselect(new)));
    assert_eq!(fork.session().run().spotlight_difficulty(), 0);
}

#[test]
fn race_remembers_loss_before_pick_and_before_healing() {
    let (mut g, [one, two, ..]) = setup();
    let r = &mut g.session.run;
    crate::effect::CombatHealth::preview(r, 19, 19, 0).commit(r);
    choose(&mut g, SpotlightMode::Boss, 100107, one);
    assert_eq!(bonus(&g, one).speed, 8);
    let r = &mut g.session.run;
    crate::effect::CombatHealth::preview(r, 1, 1, 0).commit(r);
    assert_eq!(r.health().current, 100);
    assert_eq!(bonus(&g, one).speed, 16);
    let b = bonus(&g, two);
    assert_eq!(
        (b.speed, b.damage, b.damage_reduction.percent()),
        (0, 8, 8.)
    );
}

#[test]
fn future_reserves_two_extra_copies_only_below_33_percent() {
    let (mut g, [one, ..]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 100109, one);
    let r = &mut g.session.run;
    let ch = r.unit(one).character;
    r.set_offer(0, None);
    let before = r.card_pool().unwrap().remaining(ch);
    for (roll, stars, copies) in [(32, 2, 3), (33, 1, 1)] {
        let mut sample = [0, 0, roll].into_iter();
        r.refresh_shop(|_| sample.next().unwrap());
        assert_eq!(r.shop.unit(0).unwrap().stars, stars);
        assert_eq!(r.card_pool().unwrap().remaining(ch), before - copies);
    }
}
