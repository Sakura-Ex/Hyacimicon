use super::*;
use crate::{SupplyOption, route::NodeKind, tests::state};
#[test]
fn only_the_three_regular_investments_raise_difficulty() {
    use crate::{Difficulty, environment::QualityRule, route::EnvironmentRoute};
    use InvestmentQuality::{Gold, Prismatic, Silver};
    for (difficulty, rate) in [
        (Difficulty::A0, 0),
        (Difficulty::A1, 1),
        (Difficulty::A6, 1),
        (Difficulty::A7, 3),
        (Difficulty::A8, 3),
    ] {
        let mut run = state();
        assert!(run.set_difficulty(difficulty));
        for (index, q, total) in [(2, Gold, 1), (10, Prismatic, 3), (17, Silver, 3)] {
            let mut route = RouteProgress {
                index,
                stage: RouteStage::QualityInvestmentChoice,
                environment: EnvironmentRoute::Quality(QualityRule::Always(q)),
                ..Default::default()
            };
            route.sync_version(&run);
            assert!(
                route
                    .complete_quality_investment(&mut run, [q; 3], 3, |_| 0)
                    .is_err()
            );
            route
                .complete_quality_investment(&mut run, [q; 3], 0, |_| 0)
                .unwrap();
            assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), rate * total);
        }
        for index in [14, 20] {
            let mut route = RouteProgress {
                index,
                stage: RouteStage::QualityInvestmentChoice,
                environment: EnvironmentRoute::Quality(QualityRule::Always(Prismatic)),
                ..Default::default()
            };
            route.sync_version(&run);
            route
                .complete_quality_investment(&mut run, [Prismatic; 3], 0, |_| 0)
                .unwrap();
            assert_eq!(run.enemy_difficulty_delta(NodeKind::Encounter), rate * 3);
        }
    }
}

fn pick(run: &mut RunState, index: usize, ids: [u32; 3]) -> RouteProgress {
    let mut route = RouteProgress {
        index,
        stage: RouteStage::InvestmentChoice,
        ..RouteProgress::default()
    };
    route.sync_version(run);
    let choices = ids.map(|id| InvestmentId::from_id(id).unwrap());
    route.take_investment(run, choices, 0, |_| 0).unwrap();
    assert_eq!(run.investments().last(), Some(&choices[0]));
    assert!(
        route
            .take_investment(run, choices, 0, |_| panic!())
            .is_err()
    );
    route
}
#[test]
fn extraction_values_retained_participants_without_selling_them() {
    let mut run = state();
    crate::tests::place_front(&mut run);
    let member = run.field()[0].unwrap();
    pick(&mut run, 2, [253901, 100101, 100201]);
    run.finish_member_battle(true, false, &mut |_| 0);
    assert!(run.is_retained(member));
    assert!(!run.can_sell_unit(member));
    pick(&mut run, 10, [303701, 100102, 100301]);
    let value = run.sale_price(member);
    assert!(value > 0);
    let boss = crate::CompletedNode::Boss(crate::NodeResult::Win);
    assert_eq!(run.preview_node(boss, 0).gold.investment_gold, value);
    assert_eq!(run.settle_node(boss, 0).gold.investment_gold, value);
    assert_eq!(run.settle_node(boss, 0).gold.investment_gold, 0);
    assert_eq!(run.field()[0], Some(member));
    assert!(run.is_retained(member));
}

#[test]
fn passive_income_tracks_the_same_aha_through_all_three_forms() {
    use crate::{
        CharacterCatalog, CharacterSpec, Layout, MoonLordRules, Position, TraitKind, Unit,
    };
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 1, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[151112]).unwrap();
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [1]);
    let moon = catalog.define_trait(TraitKind::Faction, [1]);
    catalog.set_innate_traits(aha, [elation]);
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 1,
            offers: 0,
        },
        catalog.into(),
    );
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.elation_required = 1;
    assert!(run.enable_moon_lord(rules));
    let id = run.insert_unit(Unit {
        character: aha,
        stars: 1,
    });
    run.set_position(Position::Bench(0), Some(id)).unwrap();
    let mut route = RouteProgress {
        index: 2,
        stage: RouteStage::InvestmentChoice,
        ..Default::default()
    };
    route.sync_version(&run);
    route
        .grant_investment(&mut run, InvestmentId::from_id(300601).unwrap(), |_| 0)
        .unwrap();
    let check = |run: &mut RunState, role, expected| {
        assert!(run.set_shop_progress(5, 0));
        assert_eq!(run.character_form(aha).role.unwrap().number(), role);
        run.enter_investment_node(&mut |_| unreachable!());
        assert_eq!(run.shop_experience(), expected);
    };
    check(&mut run, 151112, 4);
    for _ in 0..4 {
        run.grant_reward_character(aha);
    }
    check(&mut run, 151122, 5);
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    check(&mut run, 151132, 7);
    run.swap_positions(Position::Bench(0), Position::Field(0))
        .unwrap();
    route.sync_version(&run);
    let mut game = crate::session::MatchSession::new(run, route).unwrap();
    let start = game.start_battle(|| 23).unwrap();
    let input = game.battle_input(start.id).unwrap();
    let member = &input.roster.members[0];
    assert_eq!((member.role.number(), member.cost.number()), (151132, 7));
    assert_eq!(member.unit, id);
}

#[test]
fn rejected_selections_leave_draws_and_stale_routes_untouched() {
    use crate::{
        Layout,
        environment::InvestmentChoiceError,
        route::{FinishNodeError, WrongRouteStage},
    };
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 5,
            offers: 1,
        },
        crate::tests::catalog([2, 2, 0, 0, 0], 3),
    );
    let mut route = RouteProgress {
        index: 2,
        stage: RouteStage::InvestmentChoice,
        ..RouteProgress::default()
    };
    let mut draws = 0;
    let ids = [102401, 100101, 100201].map(|id| InvestmentId::from_id(id).unwrap());
    assert_eq!(
        route.take_investment(&mut run, ids, 0, |_| {
            draws += 1;
            0
        }),
        Err(InvestmentChoiceError::NoRecruit(3))
    );
    assert_eq!(draws, 0);
    assert!(run.investments().is_empty());

    let mut run = state();
    let mut route = RouteProgress::default();
    let mut old = route.clone();
    route
        .finish_reward_node(&mut run, 0, &mut vec![], |_| 0)
        .unwrap();
    assert!(matches!(
        old.finish_reward_node(&mut run, 0, &mut vec![], |_| 0),
        Err(FinishNodeError::WrongStage(WrongRouteStage {
            actual: RouteStage::Stale,
            ..
        }))
    ));
}

#[test]
fn futures_skip_supply_and_resume_the_original_choice() {
    let mut run = state();
    let mut route = pick(&mut run, 2, [101101, 100101, 100201]);
    for _ in 0..5 {
        assert!(!route.investment_refresh_locked());
        route.advance(&mut run, |_| 0);
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
    }
    assert_eq!(route.current().id, "1-9");
    assert!(route.investment_refresh_locked());
    let gold = [InvestmentQuality::Gold; 3];
    assert_eq!(route.investment_requirements().unwrap().qualities, gold);
    assert!(
        route
            .complete_quality_investment(&mut run, [InvestmentQuality::Silver; 3], 0, |_| 0)
            .is_err()
    );
    let entered = route.entered_nodes();
    route
        .complete_quality_investment(&mut run, gold, 0, |_| 0)
        .unwrap();
    assert_eq!(route.entered_nodes(), entered);
    assert!(!route.investment_refresh_locked());
    route.scheduled_choices.push(crate::route::ScheduledChoice {
        due: route.entered_nodes() + 2,
        quality: InvestmentQuality::Gold,
        refreshes: [crate::choice::RefreshBudget::new(0); 3],
    });
    for _ in 0..2 {
        route.advance(&mut run, |_| 0);
    }
    assert!(route.investment_refresh_locked());
    route
        .complete_quality_investment(&mut run, gold, 1, |_| 0)
        .unwrap();
    assert_eq!(route.stage(), RouteStage::InvestmentChoice);
}

#[test]
fn purchases_count_rebates_separately_from_owned_copies() {
    use crate::{Layout, ProjectorKind, Unit};
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 10,
            offers: 1,
        },
        crate::tests::catalog([0, 0, 0, 0, 1], 3),
    );
    let ch = run.catalog().character_id(5, 0);
    run.set_coins(30);
    pick(&mut run, 2, [101301, 100101, 100201]);
    pick(&mut run, 10, [101201, 101001, 100301]);
    for _ in 0..5 {
        run.grant_reward_unit(Unit {
            character: ch,
            stars: 1,
        });
    }
    for _ in 0..3 {
        run.set_offer(0, Some(ch));
        run.buy_shop_offer(0).unwrap();
    }
    assert_eq!(run.coins(), 18);
    assert_eq!(run.projector_uses(ProjectorKind::Perfect), 1);
    run.grant_reward_character(ch);
    assert_eq!(run.projector_uses(ProjectorKind::Perfect), 1);
}
#[test]
fn temporary_limits_preserve_reserves_and_expire_after_three_nodes() {
    use crate::{EquipmentCatalog, Layout, PurchaseError, ReforgePool, Unit};
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 5,
            offers: 1,
        },
        crate::tests::fixtures(),
    )
    .with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1, 2, 3], vec![], vec![], vec![], [10, 11]),
            Default::default(),
        )
        .into(),
    );
    for n in 0..4 {
        run.grant_reward_unit(Unit {
            character: run.catalog().character_id(1, n),
            stars: 1,
        });
    }
    pick(&mut run, 2, [101901, 102001, 101601]);
    assert_eq!(run.bench().len(), 3);
    assert!(run.has_overflow_occupants());
    let mut route = pick(&mut run, 2, [102001, 101601, 101401]);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::ShopBlocked));
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(PurchaseError::ShopBlocked)
    );
    for _ in 0..3 {
        route.advance(&mut run, |_| 0);
    }
    assert!(run.shop_actions_blocked());
    route.advance(&mut run, |_| 0);
    assert!(!run.shop_actions_blocked());
    assert_eq!(
        (
            run.bench().len(),
            run.units().count(),
            run.equipment().len(),
            run.coins()
        ),
        (5, 4, 3, 20)
    );
}

#[test]
fn market_counts_deals_and_fund_pays_once_on_level_crossing() {
    use crate::{CardPool, Layout};
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 4,
            offers: 3,
        },
        CardPool::new(crate::tests::catalog([4, 0, 4, 0, 0], 3)),
    );
    pick(&mut run, 2, [101701, 101601, 101401]);
    pick(&mut run, 10, [102201, 101501, 101602]);
    for cost in [3, 1, 1, 3] {
        assert!(
            run.offers()
                .iter()
                .all(|ch| run.character_cost(ch.unwrap()) == cost)
        );
        run.buy_shop_refresh(|_| 0).unwrap();
    }
    assert_eq!(run.free_shop_refreshes(), 1);
    run.add_shop_xp(u32::MAX);
    run.add_shop_xp(5);
    assert_eq!(run.coins(), 36);
}

#[test]
fn spending_and_entry_rewards_follow_node_transitions() {
    let mut run = state();
    run.set_coins(10);
    run.buy_shop_xp_at(1).unwrap();
    run.set_coins(10);
    let mut route = RouteProgress {
        index: 1,
        ..RouteProgress::default()
    };
    route.advance(&mut run, |_| 0);
    let options = [100501, 100101, 100201].map(|id| InvestmentId::from_id(id).unwrap());
    route.take_investment(&mut run, options, 0, |_| 0).unwrap();
    assert_eq!(run.free_shop_refreshes(), 0);
    run.buy_shop_xp_at(0).unwrap();
    route.advance(&mut run, |_| 0);
    assert_eq!(run.free_shop_refreshes(), 2);
    let mut route = pick(&mut run, 10, [100102, 100301, 100601]);
    route.index = 14;
    route.advance(&mut run, |_| 0);
    assert_eq!(run.coins(), 21);
    assert_eq!(route.current().kind, super::super::NodeKind::Boss);
}

#[test]
fn rewards_use_the_visible_supply_and_grant_before_entry() {
    let mut run = state();
    let mut route = pick(&mut run, 2, [100701, 100401, 100501]);
    route.index = 3;
    route.advance(&mut run, |_| 0);
    let options = [0, 1, 2].map(|i| SupplyOption {
        character: run.catalog().character_id(1, i),
        equipment: &[10, 11, 12][i..=i],
    });
    route.take_supply(&mut run, &options, 1, |n| n - 1).unwrap();
    assert_eq!(
        run.equipment()
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [11, 12]
    );
    let mut route = pick(&mut run, 10, [100601, 100102, 100301]);
    route.index = 17;
    let balance = run.coins();
    route.advance(&mut run, |_| 0);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    assert_eq!(run.coins(), balance + 30);

    let mut route = pick(&mut run, 10, [203501, 100102, 100301]);
    for expected in [&[11, 10, 12][..], &[11, 10, 12], &[11, 12]] {
        route.index = 10;
        route.advance(&mut run, |_| 0);
        let start = run.equipment().len();
        assert!(
            route
                .take_supply(&mut run, &[options[0]; 4], 0, |_| panic!())
                .is_err()
        );
        assert!(
            route
                .take_supply(&mut run, &options, 3, |_| panic!())
                .is_err()
        );
        route.take_supply(&mut run, &options, 1, |n| n - 1).unwrap();
        assert!(
            run.equipment()[start..]
                .iter()
                .map(|e| e.definition_id)
                .eq(expected.iter().copied())
        );
    }
}

#[test]
fn purchase_requires_payment_before_rebate_and_consumes_rewards_once() {
    use crate::{PurchaseError, effect::Trigger};
    let mut run = state();
    let ch = run.catalog().character_id(1, 0);
    run.bind_effects(
        InvestmentId::from_id(101201).unwrap().into(),
        &[crate::effect::Effect::On(Trigger::PurchaseRebate {
            cost: 1,
            every: 2,
            gold: 3,
        })],
    );
    run.set_coins(1);
    run.set_offer(0, Some(ch));
    run.buy_shop_offer(0).unwrap();
    run.bind_effects(
        InvestmentId::from_id(200201).unwrap().into(),
        &[crate::effect::Effect::On(Trigger::FirstPurchaseXp([1; 5]))],
    );
    run.set_offer(0, Some(ch));
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.offers()[0], Some(ch));
    assert_eq!(run.effects.purchase_rewards(1, 1), (3, 1));
    run.set_coins(u32::MAX);
    run.buy_shop_offer(0).unwrap();
    assert_eq!(run.coins(), u32::MAX);
    assert_eq!(run.effects.purchase_rewards(1, 1), (0, 0));
}

#[test]
fn branches_keep_purchase_counters_and_new_subscriptions_independent() {
    let mut first = state();
    pick(&mut first, 10, [101201, 100301, 101501]);
    first.pay_for_units(5, 2, 0).unwrap();
    let mut second = first.clone();
    pick(&mut second, 17, [101202, 101001, 100403]);
    second.pay_for_units(5, 1, 0).unwrap();
    assert_eq!((first.coins(), second.coins()), (0, 9));
    first.pay_for_units(5, 4, 0).unwrap();
    second.pay_for_units(5, 2, 0).unwrap();
    assert_eq!((first.coins(), second.coins()), (6, 12));
    assert_eq!(
        (first.investments().len(), second.investments().len()),
        (1, 2)
    );
}

#[test]
fn report_rewards_only_use_final_attempt_and_known_statistics() {
    use crate::session::{BattleReport, BattleStats, MatchSession};
    let mut run = state();
    crate::tests::place_front(&mut run);
    run.set_health(crate::Health {
        current: 100,
        maximum: 100,
    });
    for id in [102601, 103001] {
        pick(&mut run, 2, [id, 100101, 100201]);
    }
    let route = pick(&mut run, 2, [103201, 100101, 100201]);
    let mut game = MatchSession::new(run, route).unwrap();
    let old = game.start_battle(|| 5).unwrap();
    let last = game.restart_battle().unwrap();
    assert!(
        last.required_stats.kills
            && last.required_stats.zero_damage_members
            && last.required_stats.any_knockout
    );
    let report = BattleReport {
        stats: Some(BattleStats {
            kills: 2,
            zero_damage_members: 5,
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(
        game.finish_battle_with_report(
            old.id,
            crate::NodeResult::Win,
            100.,
            report,
            &mut vec![],
            |_| panic!()
        )
        .is_err()
    );
    let mut drops = vec![crate::CrystalDrop {
        quality: crate::CrystalQuality::Blue,
        contents: Box::default(),
    }];
    assert_eq!(
        game.finish_battle(
            last.id,
            crate::NodeResult::Win,
            100.,
            &mut drops,
            |_| unreachable!()
        ),
        Err(crate::route::FinishNodeError::MissingBattleStats(
            last.required_stats
        ))
    );
    assert_eq!(drops.len(), 1);
    assert_eq!(game.run().pending_loot(), 0);
    let (paid, _) = game
        .finish_battle_with_report(
            last.id,
            crate::NodeResult::Win,
            100.,
            report,
            &mut vec![],
            |_| 0,
        )
        .unwrap();
    assert_eq!(
        (
            paid.gold.investment_gold,
            paid.shop_xp,
            game.run().pending_loot()
        ),
        (1, 4, 2)
    );
    let loot = crate::CrystalDrop {
        quality: crate::CrystalQuality::Blue,
        contents: Box::new([crate::CrystalReward::Coins(1)]),
    };
    assert!(game.resolve_loot(loot).is_some());
    assert_eq!(game.run().pending_loot(), 1);
}

#[test]
fn hiring_books_require_four_distinct_roles_before_accepting_a_strategy() {
    use crate::{Layout, Position, environment::InvestmentChoiceError};
    for (id, cost, index, a, b) in [
        (103101, 3, 2, 100101, 100201),
        (103102, 4, 17, 100301, 100403),
        (203301, 5, 10, 100102, 100301),
        (203302, 5, 17, 100301, 100403),
    ] {
        let strategy = InvestmentId::from_id(id).unwrap();
        for size in [3, 4] {
            let mut counts = [5; 5];
            counts[usize::from(cost - 1)] = size;
            let mut run = RunState::empty(
                Layout {
                    offers: 0,
                    field: 1,
                    bench: 1,
                },
                crate::tests::catalog(counts, 3),
            );
            let mut route = RouteProgress {
                index,
                stage: RouteStage::InvestmentChoice,
                ..Default::default()
            };
            let candidates = run
                .investment_candidates(route.plane(), strategy.quality())
                .any(|option| option == strategy);
            let options = [id, a, b].map(|n| InvestmentId::from_id(n).unwrap());
            if size == 3 {
                assert_eq!(
                    route.take_investment(&mut run, options, 0, |_| panic!()),
                    Err(InvestmentChoiceError::NoRecruit(cost))
                );
                assert!(!candidates);
                assert!(run.investments().is_empty());
                assert_eq!(run.coins(), 0);
                assert!(!run.has_overflow_occupants());
                assert_eq!(run.bench(), &[None]);
                assert_eq!(route.stage(), RouteStage::InvestmentChoice);
            } else {
                assert!(candidates);
                route.take_investment(&mut run, options, 0, |_| 0).unwrap();
                for pos in [Position::Bench(0), Position::Overflow(0)] {
                    let roles = run.view_hiring(pos, |_| 0).unwrap();
                    for (i, role) in roles.iter().enumerate() {
                        assert_eq!(run.character_cost(*role), cost);
                        assert!(!roles[..i].contains(role));
                    }
                    assert_eq!(run.hire_character(pos, 0), Some(roles[0]));
                }
            }
        }
    }
}

#[test]
fn hiring_checks_current_cost_on_first_view_and_keeps_revealed_offers() {
    use crate::{
        CharacterCatalog, CharacterSpec, Layout, MoonLordRules, Position::Bench, TraitKind,
    };
    let mut catalog =
        CharacterCatalog::new([1, 1, 1, 4, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3]);
    let moon = catalog.define_trait(TraitKind::Faction, [3]);
    let mut run = RunState::empty(
        Layout {
            field: 1,
            bench: 3,
            offers: 0,
        },
        catalog.into(),
    );
    assert!(run.enable_moon_lord(MoonLordRules::new(aha, elation, moon)));
    for _ in 0..4 {
        run.grant_reward_character(aha);
    }
    assert_eq!(run.moon_lord_progress().unwrap().power, 4);
    let mut route = RouteProgress {
        index: 17,
        stage: RouteStage::InvestmentChoice,
        ..Default::default()
    };
    let options = [103102, 100301, 100403].map(|n| InvestmentId::from_id(n).unwrap());
    route.take_investment(&mut run, options, 0, |_| 0).unwrap();
    let first = run.view_hiring(Bench(1), |_| 0).unwrap();
    let choice = first.iter().position(|&ch| ch == aha).unwrap();
    let mut previewed = run.clone();
    let shown = previewed.view_hiring(Bench(2), |_| 0).unwrap();
    for game in [&mut run, &mut previewed] {
        assert_eq!(game.hire_character(Bench(1), choice), Some(aha));
        assert_eq!(game.character_cost(aha), 5);
    }
    // 自定义小目录中，首本领走阿哈后只剩三个四费候选。不能缩减候选或改写已查看的书。
    let book = run.bench()[2];
    assert!(matches!(book, Some(crate::BenchOccupant::Box(_))));
    assert_eq!(run.view_hiring(Bench(2), |_| unreachable!()), None);
    assert_eq!(run.bench()[2], book);
    assert_eq!(
        previewed.view_hiring(Bench(2), |_| unreachable!()),
        Some(shown)
    );
    let other = shown.iter().position(|&ch| ch != aha).unwrap();
    assert_eq!(
        previewed.hire_character(Bench(2), other),
        Some(shown[other])
    );
}

#[test]
fn recruitment_books_keep_candidates_and_field_promotions_preserve_instances() {
    use crate::{Layout, Position, Unit};
    let mut run = RunState::empty(
        Layout {
            field: 4,
            bench: 5,
            offers: 3,
        },
        crate::tests::catalog([2, 2, 5, 5, 5], 3),
    );
    let id = run.insert_unit(Unit {
        character: run.catalog().character_id(1, 0),
        stars: 2,
    });
    run.set_position(Position::Field(0), Some(id)).unwrap();
    pick(&mut run, 2, [103101, 102401, 100101]);
    let pos = Position::Bench(0);
    let offers = run.view_hiring(pos, |_| 0).unwrap();
    assert_eq!(run.view_hiring(pos, |_| panic!()), Some(offers));
    assert!(run.open_equipment_box(pos, 0).is_none());
    assert_eq!(run.hire_character(pos, 2), Some(offers[2]));
    pick(&mut run, 10, [102701, 102501, 100102]);
    assert_eq!(run.front()[0], Some(id));
    assert_eq!(
        (
            run.character_cost(run.unit(id).character),
            run.unit(id).stars
        ),
        (2, 2)
    );
}

#[test]
fn dice_follow_the_wearer_and_never_enter_the_bag_as_loot() {
    use crate::{EquipmentCatalog, ReforgePool, tests::place_front};
    let mut run = state().with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1], vec![8, 9], vec![12, 35040404], vec![], [10, 11]),
            [(35030404, 35040404)].into(),
        )
        .into(),
    );
    place_front(&mut run);
    let unit = run.field()[0].unwrap();
    pick(&mut run, 2, [130301, 100101, 100201]);
    let dice = run.equipment()[0].instance_id;
    let item = run.add_equipment(1);
    assert!(run.equip_from_bag(dice, unit));
    assert!(!run.equip_from_bag(item, unit));
    let gear = run.battle_equipment(unit);
    assert_eq!(gear.len(), 3);
    assert_eq!(gear[1].definition_id, 8);
    assert_eq!(gear, run.battle_equipment(unit));
    run.roll_dice_gear(|n| n - 1);
    assert_eq!(run.battle_equipment(unit)[1].definition_id, 9);
    run.grant_consumable(crate::Consumable::PrivilegeCard);
    assert!(run.use_privilege_card(run.consumables()[0].id, dice));
    assert!(run.equip_from_bag(dice, unit));
    run.prepare_battle_gear(&mut |n| n - 1, &mut vec![]);
    let gear = run.battle_equipment(unit);
    assert_eq!((gear.len(), gear[1].definition_id), (3, 12));
    assert_eq!(run.equipment().len(), 2);
}

#[test]
fn loss_threshold_and_reward_replacement_compose() {
    use crate::{BenchOccupant, EquipmentBoxKind, EquipmentCatalog, Health, ReforgePool};
    let mut run = state().with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1, 2, 3, 4], vec![], vec![], vec![], [10, 11]),
            Default::default(),
        )
        .into(),
    );
    run.set_health(Health {
        current: 60,
        maximum: 80,
    });
    pick(&mut run, 2, [130501, 100101, 100201]);
    // 还差 9 点才到 20 点失血门槛。先亏后盈在 9 点生命时实际只损失 8 点。
    let mut low = run.clone();
    low.set_health(Health {
        current: 9,
        maximum: 80,
    });
    low.set_health_bonuses(false, true);
    crate::tests::place_front(&mut low);
    low.apply_loss_rewards(11, &mut |_| panic!());
    let mut route = pick(&mut low, 2, [130701, 100101, 100201]);
    assert_eq!(
        (low.health().current, route.stage()),
        (1, RouteStage::NodeEntered)
    );
    assert!(low.insurance_available());
    assert_eq!((low.coins(), low.effects.loss_gold(1)), (0, 5));
    assert!(low.equipment().is_empty());
    for _ in 0..3 {
        assert!(low.bench().iter().all(Option::is_none));
        route.start_battle(&low).unwrap();
        route
            .finish_combat_node(&mut low, crate::NodeResult::Win, 100., &mut vec![], |_| 0)
            .unwrap();
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut low, |_| 0).unwrap();
        }
    }
    fn basic_box(slot: &Option<BenchOccupant>) -> bool {
        matches!(slot, Some(BenchOccupant::Box(b)) if b.kind == EquipmentBoxKind::Basic)
    }
    assert!(low.bench().iter().all(basic_box));

    pick(&mut run, 2, [130601, 100101, 100201]);
    run.apply_loss_rewards(11, &mut |_| panic!());
    let before = run.coins();
    pick(&mut run, 2, [130701, 100101, 100201]);
    assert_eq!(run.health().current, 50);
    assert_eq!(run.coins(), before + 5);
    assert!(run.equipment().is_empty());
    assert!(run.bench().iter().all(basic_box));
    assert_eq!(run.effects.loss_gold(19), 5);
}

#[test]
fn battle_power_tracks_progress_and_current_damage_leader() {
    let mut run = state();
    pick(&mut run, 10, [150501, 100102, 100301]);
    pick(&mut run, 10, [150801, 100102, 100301]);
    let b = run.investment_bonuses();
    assert_eq!(b.power_at(49.99, true), 65);
    assert_eq!(b.power_at(50.0, true), 25);
    assert_eq!(b.power_at(50.0, false), 0);
}

#[test]
fn persistent_difficulty_and_recurring_grants_follow_the_node_kind() {
    let mut run = state();
    pick(&mut run, 2, [151001, 100101, 100201]);
    pick(&mut run, 2, [151101, 100101, 100201]);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), -3);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Encounter), -7);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Boss), -7);
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Supply), 0);
    let before = run.coins();
    pick(&mut run, 2, [200101, 100101, 100201]);
    assert_eq!(run.coins(), before + 4);
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.coins(), before + 6);
}

#[test]
fn shop_star_rolls_reserve_and_return_extra_copies_once() {
    use crate::{CardPool, Layout};
    let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3));
    let ch = pool.character_id(1, 0);
    let stock = pool.remaining(ch);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 2,
            offers: 1,
        },
        pool,
    );
    pick(&mut run, 2, [200801, 100101, 100201]);
    assert_eq!(run.shop_unit(0).unwrap().stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(ch), stock - 3);
    run.set_shop_locked(true);
    run.auto_refresh_shop(|_| panic!());
    run.refresh_shop(|n| n - 1);
    run.set_offer(0, None);
    assert_eq!(run.card_pool().unwrap().remaining(ch), stock);
}

#[test]
fn timed_refresh_stops_after_seven_and_failed_purchases_keep_promotion() {
    use crate::{CardPool, Layout, session::MatchSession};
    let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 1, 0], 3));
    let four = pool.character_id(4, 0);
    let stock = pool.remaining(four);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 2,
            offers: 1,
        },
        pool,
    );
    pick(&mut run, 17, [202201, 100301, 100403]);
    run.set_offer(0, Some(four));
    run.set_coins(0);
    assert!(run.buy_shop_offer(0).is_err());
    run.set_coins(4);
    let unit = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(unit).stars, 2);
    assert_eq!(run.card_pool().unwrap().remaining(four), stock - 3);
    run.sell_unit(unit);
    assert_eq!(run.card_pool().unwrap().remaining(four), stock);
    let mut route = pick(&mut run, 2, [201901, 100101, 100201]);
    route.index = 7;
    let mut session = MatchSession::new(run, route).unwrap();
    assert_eq!(session.advance_preparation_time(3999, |_| panic!()), Ok(0));
    assert_eq!(session.advance_preparation_time(1, |_| 0), Ok(1));
    assert_eq!(session.advance_preparation_time(u32::MAX, |_| 0), Ok(6));
    assert_eq!(session.advance_preparation_time(4000, |_| panic!()), Ok(0));
}

#[test]
fn golden_investment_overrides_prismatic_environment_for_both_bonus_choices() {
    use crate::environment::QualityRule;
    use crate::route::EnvironmentRoute;
    let mut run = state();
    let mut route = RouteProgress {
        index: 2,
        stage: RouteStage::QualityInvestmentChoice,
        environment: EnvironmentRoute::Quality(QualityRule::Always(InvestmentQuality::Prismatic)),
        ..Default::default()
    };
    let options = [302201, 300101, 300201].map(|id| InvestmentId::from_id(id).unwrap());
    route.take_investment(&mut run, options, 0, |_| 0).unwrap();
    for round in 0..2 {
        assert_eq!(
            route.investment_requirements().unwrap().qualities,
            [InvestmentQuality::Gold; 3]
        );
        route
            .complete_quality_investment(&mut run, [InvestmentQuality::Gold; 3], 0, |_| 0)
            .unwrap();
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), 2);
        if round == 0 {
            for _ in 0..3 {
                route.advance(&mut run, |_| 0);
                if route.stage() == RouteStage::SupplyChoice {
                    route.complete_supply(&mut run, |_| 0).unwrap();
                }
            }
        }
    }
}

#[test]
fn repeated_choices_have_independent_refresh_budgets_and_resume_the_node() {
    let mut run = state();
    let mut route = pick(&mut run, 2, [203201, 100101, 100201]);
    for round in 0..2 {
        assert_eq!(route.stage(), RouteStage::QualityInvestmentChoice);
        let required = route.investment_requirements().unwrap();
        assert_eq!(required.qualities, [InvestmentQuality::Silver; 3]);
        assert_eq!(route.fixed_investment_refreshes(), Some([3; 3]));
        assert!(!route.spend_investment_refresh(3));
        for index in 0..3 {
            assert!(!route.investment_refresh_locked());
            for _ in 0..3 {
                assert!(route.spend_investment_refresh(index));
            }
            assert!(!route.spend_investment_refresh(index));
        }
        assert!(route.investment_refresh_locked());
        let before = route.entered_nodes();
        route
            .complete_quality_investment(&mut run, required.qualities, 0, |_| 0)
            .unwrap();
        assert_eq!(route.entered_nodes(), before);
        assert_eq!(run.enemy_difficulty_delta(NodeKind::Battle), 1);
        if round == 0 {
            for _ in 0..3 {
                route.advance(&mut run, |_| 0);
                if route.stage() == RouteStage::SupplyChoice {
                    route.complete_supply(&mut run, |_| 0).unwrap();
                }
            }
            assert_eq!(route.entered_nodes(), before + 3);
        }
    }
    assert_eq!(route.stage(), RouteStage::NodeEntered);
}

#[test]
fn deferred_principal_and_capped_stats_are_applied_once() {
    let mut run = state();
    run.set_coins(500);
    let mut route = pick(&mut run, 10, [202501, 100102, 100301]);
    assert_eq!(run.coins(), 0);
    for _ in 0..5 {
        route.advance(&mut run, |_| 0);
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
    }
    assert_eq!(run.coins(), 570);
    pick(&mut run, 2, [202801, 100101, 100201]);
    pick(&mut run, 2, [203001, 100101, 100201]);
    let stats = crate::session::BattleStats {
        peak_power: 500,
        remaining_av: 150,
        ..Default::default()
    };
    assert!(run.required_battle_stats().peak_power);
    assert_eq!(run.effects.stats_rewards(stats).gold, 34);
    run.effects.commit_stats(stats);
    assert!(!run.required_battle_stats().peak_power);
    assert!(run.required_battle_stats().remaining_av);
    assert_eq!(run.effects.stats_rewards(stats).gold, 4);
}

fn investment_run() -> RunState {
    use crate::{CardPool, EquipmentCatalog, Health, Layout, ReforgePool};
    let roles = crate::generated_run_catalog::ROLES_BY_COST;
    let mut catalog = crate::tests::catalog(roles.map(<[u32]>::len), 4);
    let definitions = std::sync::Arc::get_mut(&mut catalog).unwrap();
    definitions.bind_s2_roles(&roles.concat()).unwrap();
    definitions
        .define_s2_trait(100402, crate::TraitKind::Faction, [1, 4, 5])
        .unwrap();
    use crate::{ChimeraKind::Exclusive, TraitKind::Faction};
    let garden = definitions
        .define_s2_trait(100202, Faction, [3, 5, 7, 10])
        .unwrap();
    assert!(definitions.set_garden(garden, &[Exclusive; 3], &[]));
    definitions
        .define_s2_trait(100102, Faction, [2, 4, 6, 9])
        .unwrap();
    definitions
        .define_s2_trait(100502, Faction, [2, 4, 6, 8, 10])
        .unwrap();
    for &(id, tiers) in crate::generated_run_catalog::TRAIT_LAYERS {
        if matches!(id, 200602 | 200802 | 200902) {
            definitions
                .define_s2_trait(id, crate::TraitKind::Style, tiers)
                .unwrap();
        }
    }
    let pool = CardPool::new(catalog);
    let mut baseline = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        pool,
    )
    .with_equipment_catalog(
        EquipmentCatalog::s2(
            ReforgePool::new(
                vec![350201, 350202, 350203, 350204],
                vec![35030104, 35030203, 35030204, 35030304],
                vec![21, 22, 23, 24],
                vec![31, 32, 33, 34],
                [41, 42],
            ),
            Default::default(),
        )
        .into(),
    );
    baseline.set_health(Health {
        current: 90,
        maximum: 100,
    });
    baseline.set_coins(100);
    crate::tests::place_front(&mut baseline);
    baseline
}

#[test]
fn trait_investments_use_actual_members_and_per_battle_counts() {
    use crate::{
        Position::Field,
        Unit,
        session::{MatchSession, TraitRules},
    };
    let mut run = investment_run();
    assert!(run.set_shop_progress(8, 0));
    pick(&mut run, 10, [240601, 100102, 100301]);
    pick(&mut run, 10, [240701, 100102, 100301]);
    let mut route = pick(&mut run, 10, [240801, 100102, 100301]);
    assert_eq!(run.investment_bonuses().traits, TraitRules::default());

    for (i, slot) in [1, 4, 5, 6].into_iter().enumerate() {
        let character = run.catalog().character_id(1, i);
        let id = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(slot), Some(id)).unwrap();
    }
    for (group, count) in [(200602, 4), (200802, 4), (200902, 3)] {
        let group = run.catalog().s2_trait(group).unwrap();
        for slot in [0, 1, 4, 5].into_iter().take(count) {
            let ch = run.unit(run.field()[slot].unwrap()).character;
            run.add_extra_trait(ch, group);
        }
    }
    let king = run.field()[1].unwrap();
    let piece = run.add_equipment(350201);
    assert!(run.equip_from_bag(piece, king));
    route.sync_version(&run);
    let mut game = MatchSession::new(run, route).unwrap();
    let start = game.start_battle(|| 11).unwrap();
    let roster = game.battle_roster(start.id).unwrap();
    let input = game.battle_input(start.id).unwrap();
    let team = &input.roster;
    assert_eq!(team.summon_power(&input.rules.traits, 2), 5);
    assert_eq!(team.counter_king.unwrap().unit, king);
    let active = team.energy.unwrap();
    let targets = active
        .activation_after(10, &input.rules.traits)
        .unwrap()
        .select(&team.members, |_| 0);
    assert_eq!(targets, [team.members[0].unit, king]);
    assert_eq!(active.damage_for(&team.members[1], 10), 25);
    assert_eq!(active.damage_for(&team.members[3], 10), 0);
    assert_eq!(
        (team.members[1].bonuses.hp, team.members[1].bonuses.damage),
        (40, 70)
    );
    let rules = &start.investment.traits;
    assert_eq!(roster.summon_power(rules, 2), 5); // 四召唤、佩佩、两名战斗内成员。
    let counter = roster.counter_king.unwrap();
    assert_eq!(counter.unit, king);
    assert_eq!(counter.reflection_multiplier(rules, 1), 8.05);
    assert_eq!(counter.reflection_multiplier(rules, u32::MAX), 12.95);
    let stats = roster.members[1].trait_bonuses;
    assert_eq!((stats.hp, stats.damage), (40, 70));
    let energy = roster.energy.unwrap();
    for n in [5, 10] {
        let targets = energy
            .activation_after(n, rules)
            .unwrap()
            .select(&roster.members, |_| 0);
        assert_eq!(targets, [roster.members[0].unit, king]);
        assert_eq!(energy.damage_for(&roster.members[1], n), 25);
        assert_eq!(energy.damage_for(&roster.members[3], n), 0);
    }
    for n in [0, 4, 6, 15] {
        assert_eq!(energy.activation_after(n, rules), None);
    }
    assert_eq!(energy.activation_after(10, &TraitRules::default()), None);
}

#[test]
fn every_registered_strategy_can_be_selected_on_its_first_eligible_plane() {
    let mut baseline = investment_run();
    baseline.add_npc(1, [None; 3]);
    assert_eq!(CATALOG.len(), 298);
    for index in 0..CATALOG.len() {
        let id = InvestmentId(index as u16);
        let plane = (1..=3).find(|&plane| id.available_in(plane)).unwrap();
        let mut others = (0..CATALOG.len())
            .map(|i| InvestmentId(i as u16))
            .filter(|&other| other != id && other.available_in(plane));
        let options = [id, others.next().unwrap(), others.next().unwrap()];
        let mut run = baseline.clone();
        if id.id() == 104101 {
            use crate::{
                session::MatchSession,
                spotlight::{Round, SpotlightMode, SpotlightOption, SpotlightRules},
            };
            assert!(
                !run.investment_candidates(2, id.quality())
                    .any(|candidate| candidate == id)
            );
            run.enable_spotlights(SpotlightRules {
                reselection: true,
                ..Default::default()
            });
            let target = run.front()[0].unwrap();
            for (index, plane) in [(8, 1), (15, 2)] {
                let mut session = MatchSession::new(
                    run,
                    RouteProgress {
                        index,
                        ..Default::default()
                    },
                )
                .unwrap();
                let options = [1, 2].map(|id| SpotlightOption {
                    id,
                    difficulty: 3,
                    bonuses: Default::default(),
                });
                let round = Round::open(&mut session, SpotlightMode::Boss, options).unwrap();
                round
                    .choose(session.preparation().unwrap(), plane, 0, target, &mut |_| 0)
                    .unwrap();
                run = session.run().clone();
                assert_eq!(run.spotlight_vacancies(), 0);
            }
            assert_eq!(run.spotlight_difficulty(), 6);
        }
        if matches!(id.id(), 240401 | 240402) {
            run.enable_s2_trailblaze_shop();
        }
        if id.id() == 103701 {
            assert!(run.set_shop_progress(7, 0));
        }
        if id.id() == 330301 {
            run.add_npc(4, [Some(355100402), None, None]);
        }
        let mut route = RouteProgress {
            index: [2, 10, 17][usize::from(plane - 1)],
            stage: RouteStage::InvestmentChoice,
            ..Default::default()
        };
        route
            .take_investment(&mut run, options, 0, |_| 0)
            .unwrap_or_else(|err| panic!("{} {err:?}", id.id()));
        if id.id() == 303601 {
            assert_eq!(run.investments()[0], id);
            assert_eq!(run.investments().len(), 2);
            assert_eq!(run.investments()[1].quality(), InvestmentQuality::Gold);
            let difficulty = run.battle_effects.quality_increase;
            route.index = 13;
            route.environment =
                crate::route::EnvironmentRoute::ExtraInvestment(crate::route::NodeId(2, 6));
            route.scheduled_choices.push(crate::route::ScheduledChoice {
                due: route.entered_nodes() + 1,
                quality: InvestmentQuality::Silver,
                refreshes: [crate::choice::RefreshBudget::new(1); 3],
            });
            route.advance(&mut run, |_| 0);
            assert_eq!(route.fixed_investment_refreshes(), Some([1; 3]));
            assert_eq!(run.investments().len(), 2);
            route
                .complete_quality_investment(&mut run, [InvestmentQuality::Silver; 3], 0, |_| 0)
                .unwrap();
            assert_eq!(run.investments()[2].quality(), InvestmentQuality::Prismatic);
            route.index = 16;
            route.advance(&mut run, |_| 0);
            assert_eq!(run.investments()[3].quality(), InvestmentQuality::Prismatic);
            assert_eq!(run.battle_effects.quality_increase, difficulty);
        } else {
            assert_eq!(run.investments(), &[id]);
        }
        match id.id() {
            253901 => {
                use crate::{
                    Position::{Bench, Field},
                    PositionError::MovementLocked,
                };
                let first = run.front()[0].unwrap();
                let ch = run.unit(first).character;
                assert!(run.can_sell_unit(first));
                run.finish_member_battle(true, false, &mut |_| 0);
                assert!(run.is_retained(first));
                assert_eq!(run.sell_unit(first), 0);
                assert_eq!(run.set_position(Field(0), None), Err(MovementLocked));
                assert_eq!(run.swap_positions(Bench(0), Field(0)), Err(MovementLocked));
                run.swap_positions(Field(0), Field(1)).unwrap();
                run.grant_reward_character(ch);
                let copy = run.bench()[0].unwrap().unit().unwrap();
                assert!(run.can_sell_unit(copy));
                assert_eq!(run.swap_positions(Field(1), Bench(0)), Err(MovementLocked));
                run.grant_reward_character(ch);
                assert_eq!(run.unit(first).stars, 2);
                assert!(!run.can_sell_unit(first));
                for expected in [0, 5, 10] {
                    let bonus = run.investment_bonuses();
                    assert_eq!((bonus.hp, bonus.team_power), (expected, expected));
                    run.enter_investment_node(&mut |_| 0);
                }
            }
            205301 | 305001 => {
                use InvestmentQuality::{Gold, Prismatic};
                let (nodes, quality, coins) = if id.id() == 205301 {
                    (5, Gold, 100)
                } else {
                    (4, Prismatic, 103)
                };
                assert_eq!(run.coins(), coins);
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
            305101 => {
                let copies = |run: &RunState| {
                    run.units()
                        .filter(|(_, u)| run.character_cost(u.character) == 4)
                        .map(|(_, u)| u.copies())
                        .sum::<u32>()
                };
                assert_eq!(copies(&run), 3);
                run.enter_investment_node(&mut |_| 0);
                assert_eq!(copies(&run), 3);
                route.index = crate::route::ROUTE.len() - 1;
                route.apply_entry(&mut run, |_| 0);
                assert_eq!(copies(&run), 9);
            }
            104301 | 254001 => {
                use crate::{Position::Field, ProjectorKind::Intern};
                let interns = id.id() == 104301;
                let cost = if interns { 1 } else { 5 };
                assert!(run.set_shop_progress(5, 0));
                let ch = run.catalog().character_id(cost, 0);
                let unit = run.insert_unit(crate::Unit {
                    character: ch,
                    stars: 1,
                });
                run.set_position(Field(1), Some(unit)).unwrap();
                let b = run.member_investment_bonuses(unit).unwrap();
                assert_eq!((b.power, b.damage), if interns { (8, 0) } else { (15, 15) });
                assert_eq!(
                    run.member_investment_bonuses(run.front()[0].unwrap())
                        .unwrap()
                        .power,
                    0
                );
                for _ in 0..4 {
                    assert_eq!(run.projector_uses(Intern), u32::from(interns));
                    run.enter_investment_node(&mut |_| 0);
                }
                assert_eq!(
                    (run.projector_uses(Intern), run.shop_experience()),
                    if interns { (3, 0) } else { (0, 8) }
                );
            }
            340401 => {
                let unit = run.front()[0].unwrap();
                let recruits: std::collections::HashSet<_> = run
                    .units()
                    .filter(|(id, _)| *id != unit)
                    .map(|(_, u)| u.character)
                    .collect();
                assert_eq!(recruits.len(), 3);
                let item = run.add_aha_equipment(35030104).unwrap();
                assert!(run.equip_aha_on_character(item, unit));
                assert!(!run.equip_aha_on_character(item, unit));
                assert!(run.aha_bag().is_empty());
                assert!(run.equipment()[0].worn_by(unit));
                run.items.return_to_bag(unit);
                assert!(run.equipment().is_empty());
                assert_eq!(run.aha_bag()[0].instance_id, item);
                let handle = run.effect_records().last().unwrap().handle;
                assert!(run.set_effect_active(handle, false));
                assert!(!run.equip_aha_on_character(item, unit));
                assert_eq!(run.aha_bag()[0].instance_id, item);
                assert!(run.set_effect_active(handle, true));
                let basic = run.add_aha_equipment(350201).unwrap();
                assert!(run.equip_aha_on_character(basic, unit));
                let normal = run.add_equipment(350204);
                assert!(run.equip_from_bag(normal, unit));
                run.sell_unit(unit);
                assert_eq!(run.equipment()[0].definition_id, 35030104);
                assert_eq!(run.aha_bag().len(), 1);
            }
            254101 => {
                let b = run.investment_bonuses();
                assert_eq!(b.lucky_chance, 12);
                assert_eq!(b.excess_lucky_damage(100.), 0.);
                assert_eq!(b.excess_lucky_damage(112.5), 37.5);
            }
            352101 | 352102 => {
                let (gold, rolls) = if id.id() == 352101 { (10, 5) } else { (14, 7) };
                assert_eq!(
                    (run.coins(), run.free_shop_refreshes()),
                    (100 + gold, rolls)
                );
                let original = run.catalog().character_id(2, 1);
                let a = run.grant_reward_unit(crate::Unit {
                    character: original,
                    stars: 2,
                });
                let b = run.grant_reward_unit(crate::Unit {
                    character: original,
                    stars: 2,
                });
                run.swap_positions(crate::Position::Bench(1), crate::Position::Bench(6))
                    .unwrap();
                run.enter_investment_node(&mut |_| 0);
                assert_ne!(run.unit(a).character, original);
                assert_eq!(
                    (run.character_cost(run.unit(a).character), run.unit(a).stars),
                    (2, 2)
                );
                assert_eq!(run.unit(b).character, original);
            }
            104001 => {
                assert_eq!(run.employee_projector_uses(), 1);
                let character = run.catalog().character_id(2, 1);
                for stars in [3, 3, 2, 2, 2] {
                    run.grant_reward_unit(crate::Unit { character, stars });
                }
                assert_eq!(run.coins(), 105);
                assert!(
                    run.units()
                        .any(|(_, u)| u.character == character && u.stars == 4)
                );
            }
            204701 => assert_eq!(run.equipment().len(), 2),
            204801..=204803 => {
                let value = |r: &RunState| {
                    r.units()
                        .map(|(_, u)| u.copies() * u32::from(r.character_cost(u.character)))
                        .sum::<u32>()
                };
                assert_eq!(
                    value(&run) - value(&baseline),
                    [12, 18, 26][usize::from(plane - 1)]
                );
            }
            204901 => {
                for (roll, expected) in [(0, 2), (1, 1)] {
                    let mut r = run.clone();
                    let mut bounds = Vec::new();
                    r.recruit_after_battle(&mut |bound| {
                        bounds.push(bound);
                        roll
                    });
                    assert_eq!(bounds, [2, run.recruitable(expected, 1).count()]);
                    let id = r.bench()[0].unwrap().unit().unwrap();
                    assert_eq!(r.character_cost(r.unit(id).character), expected);
                }
            }
            205001 => assert_eq!(
                (
                    run.extra_spotlight_changes(),
                    run.free_spotlight_refreshes()
                ),
                (1, 10)
            ),
            205101 | 205102 => {
                use crate::{
                    session::{Decision, MatchSession},
                    spotlight::{Round, SpotlightMode, SpotlightOption},
                };
                let n = if plane == 1 { 3 } else { 6 };
                assert_eq!(run.free_spotlight_refreshes(), n);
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
                        r.coins(),
                        r.free_spotlight_refreshes(),
                        r.free_shop_refreshes()
                    ),
                    (99, 0, n + 1)
                );
            }
            304701 | 304702 => {
                assert_eq!(
                    run.bench().iter().flatten().count(),
                    if plane == 1 { 2 } else { 3 }
                );
                run.grant_plane_items(2, &mut |_| 0);
                let basic = run.equipment()[0].instance_id;
                assert_eq!(run.equipment_sale_price(basic), Some(7));
                let unit = run.field()[0].unwrap();
                assert!(run.equip_from_bag(basic, unit));
                assert_eq!(run.sell_equipment(basic), None);
                let before = run.coins();
                let price = baseline.sale_price(unit);
                assert_eq!(run.sell_unit(unit), price);
                assert_eq!(run.coins(), before + price);
                assert_eq!(run.equipment_sale_price(basic), Some(7));
                for (definition, price) in [
                    (350208, 7),
                    (35030104, 14),
                    (355100202, 14),
                    (35040104, 28),
                    (350701, 28),
                ] {
                    let item = run.add_equipment(definition);
                    let before = run.coins();
                    assert_eq!(run.equipment_sale_price(item), Some(price));
                    assert_eq!(run.sell_equipment(item), Some(price));
                    assert_eq!(run.coins(), before + price);
                    assert_eq!(run.sell_equipment(item), None);
                }
                for definition in [350601, 352101, 352201, 353001, 353101, 353201, 353301] {
                    let item = run.add_equipment(definition);
                    let before = run.coins();
                    assert_eq!(run.equipment_sale_price(item), None);
                    assert_eq!(run.sell_equipment(item), None);
                    assert_eq!(run.coins(), before);
                }
                assert_eq!(run.population_limit(), baseline.population_limit());
            }
            104101 => {
                use crate::{
                    session::MatchSession,
                    spotlight::{Round, SpotlightMode, SpotlightOption},
                };
                assert_eq!(
                    (
                        run.owned_spotlights().count(),
                        run.spotlight_difficulty(),
                        run.spotlight_vacancies(),
                        run.extra_spotlight_changes()
                    ),
                    (0, 0, 2, 2)
                );
                assert_eq!(run.spotlight_history().len(), 2);
                for i in 0..2 {
                    let h = run.spotlight_history()[i].handle;
                    assert!(!run.set_effect_active(h, true));
                }
                let target = run.front()[0].unwrap();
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
                assert_eq!(session.run().extra_spotlight_changes(), 2);
                assert_eq!(session.run().spotlight_vacancies(), 2);
                choose(&mut session, SpotlightMode::Recast);
                let handle = session.run().owned_spotlights().next().unwrap().handle;
                choose(&mut session, SpotlightMode::Reselect(handle));
                assert_eq!(session.run().extra_spotlight_changes(), 0);
                assert_eq!(session.run().spotlight_vacancies(), 1);
                assert!(!session.can_offer_spotlights(SpotlightMode::Recast));

                session
                    .preparation()
                    .unwrap()
                    .grant_spotlight_credits(1, 10);
                choose(&mut session, SpotlightMode::Recast);
                assert_eq!(session.run().spotlight_difficulty(), 2);
                assert_eq!(session.run().spotlight_vacancies(), 0);
                assert!(!session.can_offer_spotlights(SpotlightMode::Recast));
            }
            352901 => {
                assert_eq!(run.population_limit(), baseline.population_limit() + 2);
                assert_eq!(run.field_slot_limit(), baseline.field_slot_limit() + 2);
                assert_eq!(run.preview_combat_health(10, 0, 0).remaining, 70);
                assert!((run.investment_bonuses().damage_reduction.percent() - 4.).abs() < 1e-5);
                let handle = run.effect_records().last().unwrap().handle;
                assert!(run.set_effect_active(handle, false));
                assert_eq!(run.population_limit(), baseline.population_limit());
                assert!(run.field_slots().eq(baseline.field_slots()));
            }
            340301 => {
                assert!(run.set_shop_progress(4, 0));
                let first = run.unit(run.front()[0].unwrap()).character;
                let other = run.catalog().character_id(2, 1);
                let unit = run.insert_unit(crate::Unit {
                    character: other,
                    stars: 1,
                });
                run.set_position(crate::Position::Field(1), Some(unit))
                    .unwrap();
                for number in [100102, 100402, 100502] {
                    let group = run.catalog().s2_trait(number).unwrap();
                    for ch in [first, other] {
                        run.add_extra_trait(ch, group);
                    }
                }
                assert_eq!(run.network_progress(), Some((3, 2)));
                run.record_battle_goals(&mut |_| 0);
                assert_eq!(run.network_progress(), Some((3, 3)));
                assert_eq!(run.next_investment_crystal().unwrap().orb_id, Some(121012));
            }
            104201 => {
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
            240101 => {
                assert!(
                    run.consumables()
                        .iter()
                        .any(|item| item.kind == crate::Consumable::ChimeraProjector)
                );
                let level = run.shop_level();
                run.add_shop_xp(30);
                let levels = u32::from(run.shop_level() - level);
                assert!(levels > 1);
                assert_eq!(
                    (run.garden().unwrap().energy(), run.coins()),
                    (2 * levels, 100 + 6 * levels)
                );
            }
            240201 | 240401 | 240402 => {
                let fleet = id.id() == 240201;
                assert!(run.set_shop_progress(4, 0));
                let trait_id = run
                    .catalog()
                    .s2_trait(if fleet { 100102 } else { 100502 })
                    .unwrap();
                let first = run.front()[0].unwrap();
                run.add_extra_trait(run.unit(first).character, trait_id);
                let character = run.catalog().character_id(2, 1);
                run.add_extra_trait(character, trait_id);
                let unit = run.insert_unit(crate::Unit {
                    character,
                    stars: 1,
                });
                run.set_position(crate::Position::Field(1), Some(unit))
                    .unwrap();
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
                    assert_eq!(run.equipment()[0].definition_id, 350201);
                } else {
                    let (amount, damage) = if id.id() == 240401 {
                        (60, 200.)
                    } else {
                        (80, 240.)
                    };
                    let traits = run.investment_bonuses().traits;
                    assert_eq!(traits.train_damage(100.), damage);
                    let train = run.trailblaze_shop().unwrap().train().unwrap();
                    assert_eq!(
                        traits.train_multiplier(&train),
                        if id.id() == 240401 { 5. } else { 6. }
                    );
                    run.grant_plane_items(2, &mut |_| 0);
                    assert_eq!(run.trailblaze_shop().unwrap().power(), 2 * amount);
                    assert!(run.show_trailblaze_shop(&mut |_| 0));
                    let offers = |r: &RunState| {
                        r.trailblaze_shop()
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
                    run.close_trailblaze_shop();
                    assert!(run.show_trailblaze_shop(&mut |_| panic!()));
                    assert_eq!(offers(&run), replenished);
                }
            }
            240301 => {
                let before = baseline.units().count();
                assert_eq!(run.units().count(), before + 3);
                for _ in 0..3 {
                    run.enter_investment_node(&mut |_| 0);
                }
                assert_eq!(run.units().count(), before + 7);
            }
            304901 => {
                run.enter_investment_node(&mut |_| 0);
                assert_eq!(
                    run.units()
                        .filter(|(_, u)| run.character_cost(u.character) == 3)
                        .count(),
                    2
                );
            }
            151301 => {
                use crate::route::StartBattleError;
                let mut expected = baseline.clone();
                expected.add_shop_xp(30);
                assert_eq!(
                    (run.shop_level(), run.shop_experience()),
                    (expected.shop_level(), expected.shop_experience())
                );
                let before = (
                    run.coins(),
                    run.win_streak(),
                    run.shop_level(),
                    run.shop_experience(),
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
                            run.coins(),
                            run.win_streak(),
                            run.shop_level(),
                            run.shop_experience()
                        )
                    );
                    assert_eq!(run.remaining_battle_skips(), remaining);
                    if route.stage() == RouteStage::SupplyChoice {
                        route.complete_supply(&mut run, |_| 0).unwrap();
                    }
                }
                assert_eq!(route.current().id, "2-5");
                assert!(!route.can_skip_battle(&run));
            }
            203601 => {
                let mut recruited = run
                    .bench()
                    .iter()
                    .chain(run.overflow())
                    .flatten()
                    .filter_map(|v| v.unit())
                    .map(|unit| run.unit(unit).character)
                    .collect::<Vec<_>>();
                for character in run.characters_at_cost(2) {
                    let index = recruited.iter().position(|&id| id == character).unwrap();
                    recruited.swap_remove(index);
                }
                assert!(recruited.is_empty());
            }
            231701 => {
                assert_eq!(run.coins(), 115);
                let card = crate::Consumable::PrivilegeCard;
                run.grant_consumable(card);
                let trash = run.add_equipment(352101);
                assert!(run.use_privilege_card(run.consumables()[0].id, trash));
                assert_eq!(run.coins(), 130);
                run.remove_equipment(0);
                run.grant_equipment(352201);
                assert_eq!(run.coins(), 478);
                run.grant_equipment(352201);
                assert_eq!(run.coins(), 493);
            }
            260601 => {
                assert_eq!(run.coins(), 108);
                assert_eq!(
                    run.enemy_difficulty_delta(NodeKind::Battle),
                    run.difficulty().investment_difficulty_rate() - 5
                );
            }
            303501 => {
                let boss = crate::CompletedNode::Boss(crate::NodeResult::Win);
                run.settle_node(boss, 0);
                run.settle_node(boss, 0);
                assert!(
                    run.equipment()
                        .iter()
                        .map(|gear| gear.definition_id)
                        .eq(crate::generated_run_catalog::BASIC_EQUIPMENT)
                );
            }
            303701 => {
                let character = run.catalog().character_id(5, 1);
                let extra = run.grant_reward_unit(crate::Unit {
                    character,
                    stars: 4,
                });
                let value = run.sale_price(run.field()[0].unwrap()) + run.sale_price(extra);
                let boss = crate::CompletedNode::Boss(crate::NodeResult::Win);
                assert_eq!(run.preview_node(boss, 0).gold.investment_gold, value);
                assert_eq!(run.settle_node(boss, 0).gold.investment_gold, value);
                assert_eq!(run.settle_node(boss, 0).gold.investment_gold, 0);
                assert!(run.has_unit(extra));
                let before = run.free_shop_refreshes();
                run.enter_investment_node(&mut |_| 0);
                assert_eq!(run.free_shop_refreshes(), before + 1);
            }
            303801 => {
                assert_eq!((run.coins(), run.health().current), (90, 100));
                for (balance, expected) in [(0, 1), (23, 23), (u32::MAX, 100)] {
                    let mut r = baseline.clone();
                    r.set_coins(balance);
                    pick(&mut r, 2, [303801, 100101, 100201]);
                    assert_eq!((r.coins(), r.health().current), (90, expected));
                }
            }
            332401 => {
                assert_eq!(run.coins(), 568);
                let npc = run.npcs().last().unwrap();
                assert_eq!((npc.npc_id, npc.equipment), (903, [Some(352201); 3]));
                assert!(
                    run.equipment()
                        .iter()
                        .map(|e| e.definition_id)
                        .eq([352201; 6])
                );
            }
            253301 => {
                let b = run.investment_bonuses();
                assert!(b.should_execute(159, 1000));
                assert!(!b.should_execute(160, 1000) && !b.should_execute(0, 1000));
                let max = u64::MAX / 100 * 100;
                assert!(!b.should_execute(max / 100 * 16, max));
                assert!(b.should_execute(max / 100 * 16 - 1, max));
            }
            331701 => assert_eq!(run.remaining_full_supplies(), 99),
            351901 => {
                use crate::session::WaveTarget;
                let b = run.investment_bonuses();
                let normal = WaveTarget {
                    current_hp: 30.,
                    max_hp: 500.,
                    boss: false,
                };
                let boss = WaveTarget {
                    current_hp: 60.,
                    max_hp: 100.,
                    boss: true,
                };
                assert_eq!(b.hammer_strike(100., &[normal, boss]), Some((1, 50.)));
                assert_eq!(b.hammer_strike(100., &[normal]), Some((0, 999999.)));
            }
            103701 => {
                assert_eq!((run.shop_level(), run.shop_experience()), (7, 4));
                for (level, coins) in [(7, 4), (8, 3), (9, 3)] {
                    assert!(run.set_shop_progress(level, 0));
                    assert_eq!(run.shop_xp_price(), crate::ShopXpPrice::Coins(coins));
                }
            }
            103802 => {
                use crate::session::EncounterPool::*;
                assert_eq!(
                    (run.health().current, run.health().maximum, run.coins()),
                    (100, 110, 106)
                );
                for (pool, high) in [(Standard, 3), (RiskHedge, 4), (AllFour, 4)] {
                    assert!(pool.pairs_for(&run, 2, None).eq([[1, high]]));
                    assert_eq!(pool.pairs_for(&run, 2, Some([1, high])).count(), 0);
                }
            }
            103901 => {
                use crate::session::{Action, ActionResult, EncounterPool, MatchSession};
                route.index = 6;
                let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
                game.step(
                    game.decision().0,
                    Action::OfferEncounters {
                        options: [1, 4],
                        pool: EncounterPool::AllFour,
                        refreshable: false,
                    },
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
            131201 => {
                assert_eq!(
                    (run.coins(), run.equipment()[0].definition_id),
                    (108, 352101)
                );
                let owner = run.field()[0].unwrap();
                assert!(run.equip_from_bag(run.equipment()[0].instance_id, owner));
                let mut game = crate::session::MatchSession::new(run, route).unwrap();
                let b = game.start_battle(|| 1).unwrap();
                let gear = game.battle_roster(b.id).unwrap().members[0].trash_bonuses();
                assert_eq!((gear.front_power, gear.speed, gear.lucky_damage), (3, 3, 3));
            }
            331501 => {
                let unit = run.field()[0].unwrap();
                let dice = run.equipment()[0];
                assert_eq!(dice.definition_id, 35040404);
                assert!(run.equip_from_bag(dice.instance_id, unit));
                run.roll_dice_gear(|n| n - 1);
                let gear = run.battle_equipment(unit);
                assert_eq!((gear[1].definition_id, gear[2].definition_id), (24, 24));
                assert!(run.use_wrench(unit));
                assert_eq!(run.equipment().len(), 1);
            }
            303201 => {
                let npc = run.npcs()[1];
                assert_eq!((npc.npc_id, npc.equipment), (901, [None; 3]));
                assert_eq!(npc.field, run.field().len() - 1);
                assert_eq!(run.coins(), 300);
                run.enter_investment_node(&mut |_| panic!());
                assert_eq!(run.coins(), 500);
            }
            130901 | 231501 | 331601 => {
                for entry in 0..=8 {
                    if entry != 0 {
                        run.enter_investment_node(&mut |_| panic!());
                    }
                    let expected = match id.id() {
                        130901 => u32::from(entry >= 6),
                        231501 => 1,
                        _ => 1 + entry / 4,
                    };
                    assert_eq!(run.lucky_tokens(), expected);
                }
                assert_eq!(run.coins(), if id.id() == 231501 { 103 } else { 100 });
            }
            253101 => {
                use crate::Position::Field;
                let unit = run.field()[0].unwrap();
                let front = run.member_investment_bonuses(unit).unwrap();
                assert_eq!(
                    (front.effective_eidolon(3), front.effective_eidolon(6)),
                    (4, 6)
                );
                run.swap_positions(Field(0), Field(4)).unwrap();
                assert_eq!(
                    run.member_investment_bonuses(unit).unwrap().eidolon_bonus,
                    0
                );
                assert_eq!(run.unit(unit).stars, 1);
            }
            131001 | 203501 => {
                assert_eq!(
                    (run.supply_group_count(false), run.supply_group_count(true)),
                    (2, 3)
                );
                let rounds = if id.id() == 131001 { 1 } else { 2 };
                for remaining in (1..=rounds).rev() {
                    assert_eq!(run.remaining_full_supplies(), remaining);
                    run.finish_supply();
                }
                assert_eq!(run.remaining_full_supplies(), 0);
                assert_eq!(run.supply_group_count(true), 3);
            }
            151201 => {
                let b = run.investment_bonuses();
                assert_eq!(b.lucky_damage_on_entry(Default::default(), 0.), 25);
            }
            351101 => {
                let b = run.investment_bonuses();
                let (target, boost) = b
                    .next_speed_boost(0., &[90., 110.], &[], |_| panic!())
                    .unwrap();
                assert_eq!(
                    (
                        target,
                        boost.speed,
                        boost.lucky_chance,
                        b.entry.boost_interval
                    ),
                    (1, 8, 12, 20)
                );
            }
            351301 => {
                assert_eq!(run.investment_bonuses().team_power, 15);
                run.enter_investment_node(&mut |_| panic!());
                assert_eq!(run.investment_bonuses().team_power, 19);
            }
            351601 => {
                let b = run.investment_bonuses();
                assert_eq!(b.damage_reduction.percent(), 33.);
                assert_eq!(b.damage_with_reduction(0., 48.5), 48.5);
            }
            351701 => {
                let b = run.investment_bonuses();
                assert_eq!(b.lucky_chance, 25);
                assert_eq!(b.damage_after_lucky_dodge(500., 25., || 0.074), 1.);
                assert_eq!(b.damage_after_lucky_dodge(500., 25., || 0.075), 500.);
            }
            351801 => {
                run.add_npc(4, [Some(355100402), None, None]);
                let b = run.investment_bonuses();
                assert_eq!((b.damage, b.damage_reduction.percent()), (5, 3.));
            }
            231201 | 231301 => {
                let expected = if id.id() == 231201 { 350601 } else { 350602 };
                assert_eq!(run.equipment()[0].definition_id, expected);
                for boxes in [0, 0, 1, 1] {
                    run.enter_investment_node(&mut |_| panic!());
                    assert_eq!(run.bench().iter().flatten().count(), boxes);
                }
            }
            130801 | 231401 => {
                use crate::{Consumable, CrystalReward};
                let gold = id.id() == 231401;
                assert_eq!(run.furnace_uses(), u32::from(gold));
                assert_eq!(run.equipment().len(), 1 + usize::from(gold));
                let unit = run.field()[0].unwrap();
                assert!(run.equip_from_bag(run.equipment()[0].instance_id, unit));
                assert!(run.use_wrench(unit));
                assert_eq!(run.consumables()[0].kind, Consumable::PrecisionWrench);
                let rewards =
                    run.grant_bundle(Box::new([CrystalReward::Item(Consumable::RemovalWrench)]));
                assert_eq!(&*rewards, &[CrystalReward::Coins(1)]);
                assert_eq!((run.coins(), run.removal_wrench_uses()), (101, 0));
            }
            350101 => {
                let bonus = run.investment_bonuses();
                let member = crate::session::MemberBonuses {
                    lucky_chance: 5,
                    ..Default::default()
                };
                assert_eq!(bonus.lucky_chance, 25);
                assert_eq!(bonus.lucky_damage_on_entry(member, 69.9), 0);
                assert_eq!(bonus.lucky_damage_on_entry(member, 70.), 60);
            }
            350401..=350403 => {
                use crate::{
                    BenchOccupant,
                    EquipmentBoxKind::{Advanced, Basic},
                };
                let bonus = run.investment_bonuses();
                assert_eq!(bonus.energy_on_kill(120., false), 30.);
                assert_eq!(bonus.energy_on_kill(120., true), 90.);
                let boxes = run.bench().iter().flatten().filter_map(|slot| match slot {
                    BenchOccupant::Box(b) => Some(b.kind),
                    _ => None,
                });
                let expected = match id.id() {
                    350402 => Some(Basic),
                    350403 => Some(Advanced),
                    _ => None,
                };
                assert!(boxes.eq(expected));
            }
            350501 => {
                let bonus = run.investment_bonuses();
                assert_eq!(bonus.power_at(100., true), 70);
                assert_eq!(bonus.leader_true_damage(true, 1200.), 0.);
                assert_eq!(bonus.leader_true_damage(false, 1200.), 12.);
            }
            350601 => {
                let pool = crate::generated_run_catalog::STAR_EMBLEMS;
                let peppy = &run.npcs()[1];
                assert_eq!(peppy.npc_id, 4);
                assert_eq!(peppy.equipment, [0, 1, 2].map(|i| Some(pool[i])));
                assert_eq!(run.coins(), 108);
            }
            330301 => assert_eq!(run.equipment()[0].definition_id, 355100402),
            330701 => {
                let unit = run.field()[0].unwrap();
                assert_eq!(run.equipment().len(), 5);
                assert!(run.equip_from_bag(run.equipment()[0].instance_id, unit));
                assert_eq!(run.member_investment_bonuses(unit).unwrap().lucky_chance, 5);
            }
            302601 => {
                let recruit = run.recurring_recruits()[0];
                assert_eq!(run.character_cost(recruit), 2);
                let copies = |run: &RunState| {
                    run.units()
                        .filter(|(_, u)| u.character == recruit)
                        .map(|(_, u)| u.copies())
                        .sum::<u32>()
                };
                let before = copies(&baseline);
                assert_eq!(copies(&run), before + 3);
                let handle = run.effect_records().last().unwrap().handle;
                assert!(run.set_effect_active(handle, false));
                run.finish_supply();
                run.grant_entry_recruits();
                assert_eq!(copies(&run), before + 3);
                assert!(run.recurring_recruits().is_empty());
                assert!(run.set_effect_active(handle, true));
                assert_eq!(run.recurring_recruits(), &[recruit]);
                assert_eq!(copies(&run), before + 3);
                run.finish_supply();
                run.grant_entry_recruits();
                assert_eq!(copies(&run), before + 6);
            }
            302701 => {
                assert_eq!(
                    run.next_investment_crystal(),
                    Some(crate::InvestmentCrystal {
                        quality: crate::CrystalQuality::Rainbow,
                        orb_id: Some(121011)
                    })
                );
            }
            303101 => {
                let ch = run.catalog().character_id(2, 1);
                run.grant_reward_character(ch);
                for _ in 0..3 {
                    run.refresh_shop(|_| 0);
                }
                assert!(
                    run.offers()
                        .iter()
                        .flatten()
                        .all(|&ch| run.character_cost(ch) == 1)
                );
                run.refresh_shop(|_| 0);
                assert_eq!(run.offers().iter().flatten().count(), 5);
                assert!(
                    run.offers()
                        .iter()
                        .flatten()
                        .all(|&ch| run.character_cost(ch) == 2)
                );
            }
            305201 => {
                let npc = run.npcs()[1];
                assert_eq!((npc.npc_id, npc.field), (902, run.field().len() - 1));
                assert_eq!(npc.equipment, [Some(350701); 3]);
                assert_eq!(run.population_limit(), baseline.population_limit() + 4);
                assert_eq!(run.equipment().len(), 9);
                assert!(
                    run.equipment()
                        .iter()
                        .all(|e| e.definition_id == crate::generated_run_catalog::STAR_EMBLEMS[0])
                );
                let coins = run.coins();
                run.advance_diamonds();
                assert_eq!(run.coins(), coins);
                run.advance_diamonds();
                assert_eq!(run.coins(), coins);
                run.advance_diamonds();
                assert_eq!(run.coins(), coins + 3);
            }
            211501..=222201 | 311501..=322201 => {
                let emblem = run.equipment()[0];
                let existing = baseline.units().next().unwrap().0;
                let mut recruits = run.units().filter(|(unit, _)| *unit != existing);
                let (_, recruit) = recruits.next().unwrap();
                assert!(recruits.next().is_none());
                assert_eq!(recruit.stars, 1);
                let role = run.catalog().s2_role(recruit.character).unwrap();
                let members = crate::generated_run_catalog::star_emblem(emblem.definition_id)
                    .unwrap()
                    .members;
                assert!(members.contains(&role));
                if id.quality() == InvestmentQuality::Gold {
                    assert_eq!(run.equipment().len(), 1);
                    continue;
                }
                assert_eq!(run.equipment().len(), 2);
                let rewards = (emblem.definition_id, role, run.equipment()[1].definition_id);
                match id.id() {
                    311501 => assert_eq!(rewards, (355100102, 121002, 47030108)),
                    311601 => assert_eq!(rewards, (355100202, 140502, 35030204)),
                    311801 => assert_eq!(rewards, (355100402, 122502, 35030707)),
                    312101 => assert_eq!(rewards, (355100802, 131002, 35030707)),
                    312201 => assert_eq!(rewards, (355100902, 141202, 35030206)),
                    312301 => assert_eq!(rewards, (355101002, 130702, 35030107)),
                    312401 => assert_eq!(rewards, (355101202, 140402, 47030101)),
                    321501 => assert_eq!(rewards, (355200402, 140502, 35030204)),
                    321601 => assert_eq!(rewards, (355200502, 122502, 35030707)),
                    322001 => assert_eq!(rewards, (355200902, 150502, 35030808)),
                    322101 => assert_eq!(rewards, (355201002, 122202, 35030505)),
                    322201 => assert_eq!(rewards, (355201102, 150302, 35030505)),
                    _ => {}
                }
            }
            330101 => {
                assert_eq!(run.consumables().len(), 1);
                assert_eq!(run.consumables()[0].kind, crate::Consumable::PrivilegeCard);
                let mut held = run.bench().iter().flatten();
                assert!(
                    matches!(held.next(), Some(crate::BenchOccupant::Box(b)) if b.kind == crate::EquipmentBoxKind::Basic)
                );
                assert!(held.next().is_none());
            }
            330201 => {
                let unit = run.field()[0].unwrap();
                let bonus = |state: &RunState| {
                    let b = state.member_investment_bonuses(unit).unwrap();
                    (b.power, b.speed)
                };
                assert_eq!(run.population_limit(), baseline.population_limit() + 1);
                assert_eq!(bonus(&run), (0, 0));
                let diamond = run.equipment()[0];
                assert_eq!(diamond.definition_id, 350701);
                assert!(run.equip_from_bag(diamond.instance_id, unit));
                assert_eq!(bonus(&run), (30, 20));
                let [red, blue] = [350601, 350602].map(|id| run.add_equipment(id));
                assert!(run.combine_in_bag(red, blue));
                assert_eq!(run.population_limit(), baseline.population_limit() + 2);
                assert_eq!(bonus(&run), (30, 20));
                assert!(run.equip_from_bag(red, unit));
                assert_eq!(bonus(&run), (60, 40));
                let handle = run.effect_records().last().unwrap().handle;
                assert!(run.set_effect_active(handle, false));
                assert_eq!(bonus(&run), (0, 0));
                assert!(run.set_effect_active(handle, true));
                assert_eq!(bonus(&run), (60, 40));
                assert_eq!(run.equipment().len(), 2);
                run.items.return_to_bag(unit);
                assert_eq!(bonus(&run), (0, 0));
            }
            _ => {}
        }
    }
}

#[test]
fn sale_recycles_upgraded_gear_and_preserves_non_sale_returns() {
    use crate::{EquipmentCatalog, ReforgePool, ReforgeTarget};
    let mut run = state().with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![350202, 350203],
                vec![35030203],
                vec![],
                vec![],
                [350601, 350602],
            ),
            Default::default(),
        )
        .into(),
    );
    crate::tests::place_front(&mut run);
    let id = run.front()[0].unwrap();
    pick(&mut run, 2, [230701, 100101, 100201]);
    pick(&mut run, 10, [230801, 100102, 100301]);
    let piece = run.add_equipment(350202);
    assert!(run.use_furnace(ReforgeTarget::BagEquipment(piece), |_| 0));
    assert!(run.equip_from_bag(piece, id));
    let mut copy = run.clone();
    copy.withdraw_owned_unit(id, false);
    assert_eq!(copy.equipment().len(), 2);
    run.sell_unit(id);
    assert_eq!(
        run.equipment()
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [35030203, 350203, 350202]
    );
}

#[test]
fn lineup_and_permanent_bonuses_use_separate_lifetimes() {
    use crate::{EquipmentLocation, Position, Unit};
    let mut run = state();
    let id = run.insert_unit(Unit {
        character: run.catalog().character_id(3, 0),
        stars: 3,
    });
    run.set_position(Position::Field(0), Some(id)).unwrap();
    for (slot, item) in [350601, 35030203, 35030203].into_iter().enumerate() {
        crate::tests::place_equipment(
            &mut run,
            item,
            EquipmentLocation::Equipped { unit: id, slot },
        );
    }
    for id in [
        250401, 250701, 251301, 251601, 250601, 250101, 251201, 250201,
    ] {
        let source = InvestmentId::from_id(id).unwrap();
        let effects = source.definition().effects;
        run.apply_effects(source, effects, &mut |_| 0).unwrap();
    }
    run.enter_investment_node(&mut |_| 0);
    let member = run.member_investment_bonuses(id).unwrap();
    assert_eq!(
        (
            member.power,
            member.speed,
            member.damage_reduction.percent(),
            member.damage
        ),
        (195, 30, 36., 3)
    );
    let b = run.investment_bonuses();
    assert_eq!((b.hp, b.speed, b.team_power), (6, 11, 27));
    assert_eq!(b.power_during(0., true, 9, 10.), 142.);
    assert_eq!(b.power_during(100., false, 8, 70.), 37.);
    run.items.return_to_bag(id);
    run.enter_investment_node(&mut |_| 0);
    let after = run.member_investment_bonuses(id).unwrap();
    assert_eq!(
        (after.damage, after.speed, run.investment_bonuses().hp),
        (3, 20, 0)
    );
}

#[test]
fn interest_caps_and_health_payments_follow_the_active_contracts() {
    use crate::{BuyXpError, CompletedNode, Health, NodeResult, ShopXpPrice};
    let mut run = state();
    let win = CompletedNode::Battle(NodeResult::Win);
    run.set_coins(80);
    let mut route = pick(&mut run, 2, [300101, 100101, 100201]);
    assert_eq!(
        (run.coins(), run.preview_node(win, 120).gold.interest),
        (90, 9)
    );
    run.buy_shop_xp_at(1).unwrap();
    route.advance(&mut run, |_| 0);
    assert_eq!(run.coins(), 89);
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.coins(), 98);
    pick(&mut run, 2, [300801, 100101, 100201]);
    assert_eq!(run.interest_for(120), 10);
    pick(&mut run, 2, [300901, 100101, 100201]);
    assert_eq!(run.preview_node(win, 120).gold.interest, 0);
    pick(&mut run, 2, [301801, 100101, 100201]);
    run.set_health_bonuses(false, true);
    assert!(run.set_shop_progress(5, 0));
    let coins = run.coins();
    assert_eq!(run.shop_xp_price(), ShopXpPrice::Health(6));
    for current in [1, 5, 6] {
        run.set_health(Health {
            current,
            maximum: 100,
        });
        assert_eq!(
            run.buy_shop_xp_with(|_| panic!()),
            Err(BuyXpError::InsufficientHealth)
        );
        assert_eq!(run.buy_shop_xp_at(0), Err(BuyXpError::InsufficientHealth));
        assert_eq!((run.coins(), run.health().current), (coins, current));
        assert_eq!((run.shop_level(), run.shop_experience()), (5, 0));
        assert!(run.insurance_available());
        assert!(!run.has_pending_shop_rewards());
    }
    run.set_health(Health {
        current: 7,
        maximum: 100,
    });
    assert_eq!(run.buy_shop_xp_with(|_| panic!()), Ok((5, 4)));
    assert_eq!((run.coins(), run.health().current), (coins, 1));
    assert!(run.insurance_available());
    assert_eq!(run.buy_shop_xp(), Err(BuyXpError::InsufficientHealth));
    run.settle_node(CompletedNode::Boss(NodeResult::Win), coins);
    assert_eq!(run.health().current, 51);
}

#[test]
fn paid_refresh_levels_once_and_redeals_before_stealing_and_promoting() {
    use crate::{CardPool, Layout, SHOP_REFRESH_PRICE, ShopXpPrice};
    let pool = CardPool::new(crate::tests::catalog([3, 2, 1, 5, 1], 3));
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 9,
            offers: 5,
        },
        pool,
    );
    pick(&mut run, 2, [301401, 100101, 100201]);
    assert_eq!(run.coins(), 3);
    for (i, ch) in run.offers().iter().enumerate() {
        assert_eq!(run.character_cost(ch.unwrap()), 4);
        assert!(!run.offers()[..i].contains(ch));
    }
    for id in [301101, 300201, 301601] {
        pick(&mut run, 2, [id, 100101, 100201]);
    }
    let mut levels = run.clone();
    levels.set_shop_progress(3, 0);
    assert_eq!(levels.add_shop_xp(10), (5, 0));
    levels.resolve_shop_rewards(|n| n - 1);
    for cost in [3, 4] {
        assert!(
            levels
                .units()
                .any(|(_, u)| levels.character_cost(u.character) == cost)
        );
    }
    run.set_shop_progress(3, 2);
    run.set_coins(12);
    run.grant_free_refreshes(1);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(
        (run.shop_level(), run.shop_experience(), run.coins()),
        (3, 2, 12)
    );
    let preview = run.preview_shop_refresh(SHOP_REFRESH_PRICE).unwrap();
    assert_eq!(
        (preview.balance, preview.interest, preview.shop_xp),
        (11, 1, 2)
    );
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!((run.coins(), run.shop_level()), (preview.balance, 4));
    assert!(!run.has_pending_shop_rewards());
    assert_eq!(run.units().map(|(_, unit)| unit.copies()).sum::<u32>(), 6);
    assert_eq!(run.offers().iter().filter(|ch| ch.is_none()).count(), 3);
    let mut route = pick(&mut run, 10, [301301, 100301, 100102]);
    assert_eq!(run.shop_xp_price(), ShopXpPrice::Coins(3));
    let one = run.shop_unit(0).unwrap().character;
    let two = run.catalog().character_id(2, 0);
    let old = run.card_pool().unwrap().remaining(one);
    let next = run.card_pool().unwrap().remaining(two);
    run.buy_shop_xp_with(|_| 0).unwrap();
    assert_eq!(run.offers()[0], Some(two));
    let pool = run.card_pool().unwrap();
    assert_eq!(
        (pool.remaining(one), pool.remaining(two)),
        (old + 1, next - 1)
    );
    crate::tests::place_front(&mut run);
    let before = run.coins();
    run.add_shop_xp(u32::MAX);
    assert_eq!(run.coins(), before + 6);
    assert!(run.has_pending_shop_rewards());
    assert_eq!(
        route.start_battle(&run),
        Err(crate::route::StartBattleError::PendingShopRewards)
    );
    let coins = run.coins();
    let pending = Err(crate::PurchaseError::PendingShopRewards);
    assert_eq!(run.buy_shop_offer_with(0, |_| unreachable!()), pending);
    assert_eq!(run.buy_shop_refresh(|_| unreachable!()), pending);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(crate::PurchaseError::PendingShopRewards)
    );
    assert_eq!(
        run.buy_shop_xp(),
        Err(crate::BuyXpError::PendingShopRewards)
    );
    assert_eq!(run.coins(), coins);
    run.resolve_shop_rewards(|_| 0);
    assert!(!run.has_pending_shop_rewards());
}

#[test]
fn refresh_and_projector_expiry_use_separate_clocks() {
    use crate::{CardPool, Layout, session::MatchSession};
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 2,
            offers: 1,
        },
        CardPool::new(crate::tests::fixtures()),
    );
    pick(&mut run, 2, [300401, 100101, 100201]);
    assert_eq!(run.free_shop_refreshes(), 1);
    pick(&mut run, 10, [301701, 100301, 100102]);
    let mut route = pick(&mut run, 17, [301901, 100301, 100403]);
    assert_eq!(run.employee_projector_uses(), 8);
    assert_eq!(run.free_shop_refreshes(), 10002);
    route.advance(&mut run, |_| 0);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    assert_eq!(run.employee_projector_uses(), 8);
    route.complete_supply(&mut run, |_| 0).unwrap();
    assert_eq!(run.employee_projector_uses(), 0);
    let mut session = MatchSession::new(run, route).unwrap();
    session
        .advance_preparation_time(49999, |_| panic!())
        .unwrap();
    assert_eq!(session.run().refresh_time_left(), Some(1));
    session.advance_preparation_time(1, |_| panic!()).unwrap();
    assert_eq!(session.run().free_shop_refreshes(), 0);
    session.preparation().unwrap().grant_free_refreshes(1);
    session
        .advance_preparation_time(50000, |_| panic!())
        .unwrap();
    assert_eq!(session.run().free_shop_refreshes(), 1);
}

#[test]
fn mining_and_encounter_drops_keep_independent_quality_requests() {
    use crate::{CrystalDrop, CrystalQuality::*, CrystalReward, Health, NodeResult};
    let mut run = state();
    run.set_health(Health {
        current: 90,
        maximum: 100,
    });
    crate::tests::place_front(&mut run);
    let drop = |quality| CrystalDrop {
        quality,
        contents: Box::new([CrystalReward::Coins(1)]),
    };
    pick(&mut run, 2, [302101, 100101, 100201]);
    assert!(run.resolve_investment_crystal(drop(Blue)).is_none());
    let mut invalid = drop(Gold);
    let unknown = crate::tests::catalog([60, 0, 0, 0, 0], 3).character_id(1, 59);
    invalid.contents = Box::new([CrystalReward::Character(unknown)]);
    assert!(run.resolve_investment_crystal(invalid).is_none());
    let gold = run.resolve_investment_crystal(drop(Gold)).unwrap();
    run.open_crystal(gold).unwrap();
    assert!(run.open_crystal(gold).is_none());
    assert_eq!(run.pending_mining().len(), 1);
    assert_eq!(run.resolve_mining(false, |_| 49), Some(Blue));
    let blue = run.resolve_investment_crystal(drop(Blue)).unwrap();
    run.open_crystal(blue).unwrap();
    assert_eq!(run.resolve_mining(false, |_| 50), None);
    pick(&mut run, 2, [301201, 100101, 100201]);
    let mut route = pick(&mut run, 2, [302001, 100101, 100201]);
    route.index = 6;
    assert!(run.next_investment_crystal().is_none());
    let mut drops = vec![drop(White)];
    route.start_battle(&run).unwrap();
    let (payout, _) = route
        .finish_combat_node(&mut run, NodeResult::Win, 100., &mut drops, |_| 0)
        .unwrap();
    assert_eq!((payout.shop_xp, run.pending_crystals().len()), (2, 2));
    let request = run.next_investment_crystal().unwrap();
    assert_eq!((request.quality, request.orb_id), (Rainbow, Some(121009)));
}

#[test]
fn reward_route_starts_after_valid_battle_and_preserves_boss_and_supply() {
    use crate::{Health, NodeResult, route::StartBattleError};
    let mut run = state();
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    pick(&mut run, 2, [302401, 100101, 100201]);
    let mut route = pick(&mut run, 2, [302301, 100101, 100201]);
    run.set_coins(180);
    assert_eq!(route.start_battle(&run), Err(StartBattleError::EmptyFront));
    assert_eq!(route.next_entry().unwrap().kind, NodeKind::Battle);
    crate::tests::place_front(&mut run);
    route.start_battle(&run).unwrap();
    assert_eq!(route.current().kind, NodeKind::Battle);
    let (payout, _) = route
        .finish_combat_node(&mut run, NodeResult::Win, 90., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!((payout.gold.streak_gold, run.health().current), (3, 88));
    assert_eq!(route.current().kind, NodeKind::Reward);
    // 两次构造的常规棱彩选择各加 2，连胜再加 1。
    assert_eq!(run.enemy_difficulty_delta(NodeKind::Reward), 2 + 2 + 1);
    run.set_coins(0);
    route.advance(&mut run, |_| 0);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    route.complete_supply(&mut run, |_| 0).unwrap();
    for kind in [
        NodeKind::Reward,
        NodeKind::Reward,
        NodeKind::Reward,
        NodeKind::Boss,
        NodeKind::Reward,
    ] {
        assert_eq!(route.current().kind, kind);
        route.advance(&mut run, |_| 0);
    }
}

#[test]
fn downsizing_with_retained_participants_preserves_locks_until_capacity_recovers() {
    use crate::{Layout, Position, Unit, route::StartBattleError};
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 1,
            offers: 0,
        },
        crate::tests::fixtures(),
    );
    assert!(run.set_shop_progress(9, 0));
    for slot in 0..9 {
        let id = run.insert_unit(Unit {
            character: run.catalog().character_id(1, slot),
            stars: 1,
        });
        run.set_position(Position::Field(slot), Some(id)).unwrap();
    }
    pick(&mut run, 2, [253901, 100101, 100201]);
    run.finish_member_battle(true, false, &mut |_| 0);
    let original = run.field()[..9].to_vec();
    let mut spare = run.clone();
    let [red, blue] = [350601, 350602].map(|item| run.add_equipment(item));
    let mut route = pick(&mut run, 17, [302901, 100301, 100403]);
    assert_eq!(
        (
            run.shop_level_cap(),
            run.population_limit(),
            run.field_overflow()
        ),
        (7, 8, 1)
    );
    for (slot, &unit) in original.iter().enumerate() {
        let id = unit.unwrap();
        assert!(run.is_retained(id));
        assert!(!run.can_sell_unit(id));
        assert_eq!(
            run.swap_positions(Position::Field(slot), Position::Bench(0)),
            Err(crate::PositionError::MovementLocked)
        );
    }
    assert_eq!(
        route.start_battle(&run),
        Err(StartBattleError::OverflowOccupied)
    );
    assert_eq!(&run.field()[..9], original);
    // 已有额外宝钻时，即使选了同一对策略也可正常开战。
    spare.add_equipment(crate::items::WEALTH_DIAMOND);
    let mut with_diamond = pick(&mut spare, 17, [302901, 100301, 100403]);
    assert_eq!((spare.population_limit(), spare.field_overflow()), (9, 0));
    with_diamond.start_battle(&spare).unwrap();
    assert!(run.combine_in_bag(red, blue));
    assert_eq!(run.field_overflow(), 0);
    route.start_battle(&run).unwrap();
}

#[test]
fn high_level_and_lethal_settlements_apply_replacements_before_rewards() {
    use crate::{BuyXpError, Health, Layout, NodeResult, Position, Unit};
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 1,
            offers: 0,
        },
        crate::tests::fixtures(),
    );
    assert!(run.set_shop_progress(10, 0));
    for slot in 0..10 {
        let id = run.insert_unit(Unit {
            character: run.catalog().character_id(1, slot),
            stars: 1,
        });
        run.set_position(Position::Field(slot), Some(id)).unwrap();
    }
    let original = run.field().to_vec();
    let mut route = pick(&mut run, 10, [302901, 100102, 100301]);
    assert_eq!(
        (
            run.shop_level_cap(),
            run.shop_level(),
            run.shop_experience(),
            run.coins()
        ),
        (7, 7, 0, 32)
    );
    assert_eq!((run.population_limit(), run.units().count()), (8, 10));
    assert_eq!(&run.field()[..10], original);
    assert_eq!(run.bench(), &[None]);
    assert!(run.overflow().is_empty());
    assert!(run.has_overflow_occupants());
    assert_eq!(
        route.start_battle(&run),
        Err(crate::route::StartBattleError::OverflowOccupied)
    );
    assert!(!run.set_shop_progress(8, 0));
    assert_eq!(run.buy_shop_xp(), Err(BuyXpError::AtLevelCap));
    assert_eq!(run.add_shop_xp(u32::MAX), (7, 0));
    assert_eq!(run.shop_xp_to_next(), None);
    run.swap_positions(Position::Field(4), Position::Bench(0))
        .unwrap();
    assert!(run.has_overflow_occupants());
    assert_eq!(
        route.start_battle(&run),
        Err(crate::route::StartBattleError::OverflowOccupied)
    );
    run.sell_unit(original[6].unwrap());
    assert!(!run.has_overflow_occupants());
    assert_eq!(run.field()[9], original[9]);
    route.start_battle(&run).unwrap();

    let mut run = state();
    crate::tests::place_front(&mut run);
    run.set_health(Health {
        current: 1,
        maximum: 100,
    });
    run.set_health_bonuses(false, true);
    pick(&mut run, 10, [302801, 100102, 100301]);
    let mut route = pick(&mut run, 17, [303001, 100301, 100403]);
    assert_eq!(run.coins(), 99);
    assert_eq!(run.defeat_protection().map(InvestmentId::id), Some(302801));
    route.start_battle(&run).unwrap();
    let (paid, _) = route
        .finish_combat_node(&mut run, NodeResult::Loss, 0., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(
        (
            run.health().current,
            paid.gold.investment_gold,
            paid.shop_xp
        ),
        (40, 80, 32)
    );
    assert!(run.insurance_available());
    assert_eq!(run.defeat_protection(), None);
    route.complete_supply(&mut run, |_| 0).unwrap();
    assert_eq!(run.health().current, 40);
    route.start_battle(&run).unwrap();
    route
        .finish_combat_node(&mut run, NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(run.health().current, 50);
    run.set_health(Health {
        current: 1,
        maximum: 100,
    });
    route.start_battle(&run).unwrap();
    let (second, _) = route
        .finish_combat_node(&mut run, NodeResult::Loss, 0., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!((run.health().current, second.gold.investment_gold), (1, 0));
    assert!(!run.insurance_available());
    route.claim_tea_break(&mut run, &mut vec![], |_| 0).unwrap();
    assert_eq!(run.health().current, 1);
}

#[test]
fn endorsement_finishes_the_choice_before_dealing_and_only_replaces_new_rewards() {
    use crate::{
        EquipmentBoxKind, NodeResult, Position,
        session::{Action, ActionError, Decision, MatchSession},
    };
    let mut run = investment_run();
    let old = run.add_equipment(350202);
    let route = RouteProgress {
        index: 1,
        entered_nodes: 2,
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap();
    let battle = game.start_battle(|| 1).unwrap();
    game.finish_battle(battle.id, NodeResult::Win, 100., &mut vec![], |_| panic!())
        .unwrap();
    let mut game = game.into_decisions(|_| panic!());
    let options = [331401, 300101, 300201].map(|id| InvestmentId::from_id(id).unwrap());
    game.step(
        game.decision().0,
        Action::OfferInvestments {
            options,
            refreshes: 0,
        },
        |_| panic!(),
    )
    .unwrap();
    game.step(game.decision().0, Action::Choose(0), |_| 0)
        .unwrap();
    let step = game.decision().0;
    let view = Decision::Endorsement {
        options: [35030104, 35030203, 35030204],
    };
    assert_eq!(game.decision(), (step, view));
    assert_eq!(game.session().route().entered_nodes(), 3);
    assert!(game.session().run().offers().iter().all(Option::is_none));
    assert_eq!(
        game.step(step, Action::Choose(3), |_| panic!())
            .unwrap_err(),
        ActionError::InvalidChoice
    );
    assert_eq!(game.decision(), (step, view));
    game.step(step, Action::Choose(1), |_| 0).unwrap();
    assert_eq!(game.decision().1, Decision::Preparation);
    assert_eq!(game.session().route().entered_nodes(), 3);
    let mut run = game.session().run().clone();
    assert!(run.offers().iter().all(Option::is_some));
    assert_eq!(run.equipment()[0].instance_id, old);
    assert_eq!(run.equipment()[0].definition_id, 350202);
    run.grant_equipment(350202);
    run.grant_reward_box(EquipmentBoxKind::Basic);
    let pos = Position::Bench(0);
    assert_eq!(run.view_equipment_box(pos, |_| 0).unwrap()[2], 350203);
    run.open_equipment_box(pos, 2).unwrap();
    assert_eq!(run.equipment().len(), 4);
    assert!(
        run.equipment()[1..]
            .iter()
            .all(|item| item.definition_id == 35030203)
    );
}

#[test]
fn guest_and_supply_count_entries_once_and_return_all_peppies_gear() {
    use crate::{FieldOccupant, NodeResult};
    let mut run = investment_run();
    let emblem = 355100402;
    let group = run.catalog().s2_trait(100402).unwrap();
    for _ in 0..5 {
        run.add_npc(4, [Some(emblem), None, None]);
    }
    let jimmy = run.add_npc(902, [Some(350701); 3]);
    assert_eq!(run.trait_status(group).active_threshold, 5);
    pick(&mut run, 10, [330801, 100102, 100301]);
    assert_eq!(run.trait_status(group).members, 5);
    assert_eq!(run.trait_status(group).active_threshold, 4);
    let handle = run.effect_records().last().unwrap().handle;
    assert!(run.set_effect_active(handle, false));
    assert_eq!(run.trait_status(group).active_threshold, 5);
    assert!(run.set_effect_active(handle, true));
    pick(&mut run, 2, [103401, 100101, 100201]);
    assert_eq!(run.investment_bonuses().team_power, 1);
    pick(&mut run, 2, [330501, 100101, 100201]);
    let mut route = pick(&mut run, 2, [331001, 100101, 100201]);
    let boxes = |run: &RunState| {
        run.bench()
            .iter()
            .flatten()
            .filter(|x| matches!(x, crate::BenchOccupant::Box(_)))
            .count()
    };
    assert_eq!(boxes(&run), 1);
    let size = run.field().len();
    for (i, progress) in [100., 80., 100., 100.].into_iter().enumerate() {
        route.start_battle(&run).unwrap();
        route
            .finish_combat_node(&mut run, NodeResult::Win, progress, &mut vec![], |_| 0)
            .unwrap();
        if route.stage() == RouteStage::SupplyChoice {
            assert_eq!(boxes(&run), 2);
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
        assert_eq!(boxes(&run), i + 2);
    }
    assert_eq!(run.peppy_count(), 7);
    assert_eq!(
        run.npcs()[0].equipment,
        [Some(emblem), Some(35030104), Some(35030104)]
    );
    route.claim_tea_break(&mut run, &mut vec![], |_| 0).unwrap();
    assert_eq!(run.peppy_count(), 0);
    assert_eq!(run.field().len(), size - 7);
    assert_eq!(run.investment_bonuses().team_power, 0);
    assert_eq!(run.trait_status(group).members, 0);
    assert_eq!(
        run.field_occupant(run.npcs()[0].field),
        Some(FieldOccupant::Npc(jimmy))
    );
    assert_eq!(
        run.equipment()
            .iter()
            .filter(|e| e.definition_id == emblem)
            .count(),
        5
    );
    assert_eq!(
        run.equipment()
            .iter()
            .filter(|e| e.definition_id == 35030104)
            .count(),
        3
    );
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(boxes(&run), 6);
    assert_ne!(run.add_npc(1, [None; 3]), jimmy);
}

#[test]
fn recommended_gear_follows_position_and_the_final_battle_attempt() {
    use crate::{NodeResult, Position::Field, Unit, session::MatchSession};
    let mut run = investment_run();
    run.set_shop_progress(8, 0);
    let owner = run.field()[0].unwrap();
    for i in 0..5 {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(4 + i), Some(unit)).unwrap();
        for definition in [35030203, 35030204] {
            let id = run.add_equipment(definition);
            assert!(run.equip_from_bag(id, unit));
        }
    }
    pick(&mut run, 2, [330401, 100101, 100201]);
    let [a, b, _] = run
        .equipment()
        .last_chunk::<3>()
        .unwrap()
        .map(|e| e.instance_id);
    assert!(run.combine_in_bag(a, b));
    assert!(run.equip_from_bag(a, owner));
    pick(&mut run, 10, [351401, 100102, 100301]);
    let route = pick(&mut run, 10, [331301, 100102, 100301]);
    let role = crate::catalog::S2RoleId(run.catalog().s2_role(run.unit(owner).character).unwrap());
    for back in [false, true] {
        let gear = run.battle_equipment(owner);
        let list = crate::generated_run_catalog::recommended_equipment(role, back).unwrap();
        assert_eq!(
            [gear[1].definition_id, gear[2].definition_id],
            [list[0], list[1]]
        );
        run.swap_positions(Field(0), Field(9)).unwrap();
    }
    let inventory = run.equipment().to_vec();
    let mut game = MatchSession::new(run, route).unwrap();
    let first = game.start_battle(|| 17).unwrap();
    let roster = |game: &MatchSession, id| {
        game.battle_roster(id)
            .unwrap()
            .members
            .into_iter()
            .skip(1)
            .map(|m| m.equipment)
            .collect::<Vec<_>>()
    };
    let power = |game: &MatchSession, id| {
        game.battle_roster(id)
            .unwrap()
            .members
            .into_iter()
            .map(|m| (m.investment.front_power, m.investment.back_power))
            .collect::<Vec<_>>()
    };
    let initial = power(&game, first.id);
    assert_eq!(initial[0], (100, 0));
    assert_eq!(initial[1..].iter().filter(|&&b| b == (0, 100)).count(), 2);
    let gear = roster(&game, first.id);
    assert_eq!(gear.iter().filter(|g| g.len() == 3).count(), 4);
    let retry = game.restart_battle().unwrap();
    assert_eq!(gear, roster(&game, retry.id));
    assert_eq!(initial, power(&game, retry.id));
    game.finish_battle(retry.id, NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().equipment(), inventory);
}

#[test]
fn promotions_and_team_bonuses_use_the_same_battle_roster() {
    use crate::{Position::Field, Unit, session::MatchSession};
    for (count, stars, speed, power) in [(0, 0, 0, 0), (1, 4, 0, 0), (3, 8, 5, 15), (5, 10, 30, 65)]
    {
        let mut run = investment_run();
        run.set_shop_progress(8, 0);
        for i in 0..count {
            let character = run.catalog().character_id(1, i);
            let unit = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            run.set_position(Field(4 + i), Some(unit)).unwrap();
        }
        run.add_npc(1, [None; 3]);
        run.add_npc(902, [None; 3]);
        for id in [201601, 350301, 350701, 350801] {
            let source = InvestmentId::from_id(id).unwrap();
            run.apply_effects(source, source.definition().effects, &mut |_| 0)
                .unwrap();
        }
        let route = pick(&mut run, 10, [350901, 100102, 100301]);
        let mut game = MatchSession::new(run, route).unwrap();
        let start = game.start_battle(|| 17).unwrap();
        let roster = game.battle_roster(start.id).unwrap();
        let input = game.battle_input(start.id).unwrap();
        assert_eq!(
            (
                input.rules.team_power,
                input.rules.speed,
                input.rules.back_power
            ),
            (0, 0, 0)
        );
        assert_eq!(
            input.rules.entry.wind_arrows,
            start.investment.entry.wind_arrows
        );
        for m in &input.roster.members[1..] {
            assert_eq!(m.bonuses.power, power + if m.stars == 4 { 5 } else { 0 });
            assert_eq!(m.bonuses.speed, speed);
            assert_eq!(m.bonuses.back_power, stars * 12);
        }
        assert_eq!(start.temporary_stars.len(), count.min(2));
        assert_eq!(roster.members.len(), count + 1);
        let mut total = 0u16;
        for member in &roster.members[1..] {
            assert_eq!(game.run().unit(member.unit).stars, 1);
            assert_eq!(
                member.investment.power,
                if member.stars == 4 { 5 } else { 0 }
            );
            total += u16::from(member.stars);
        }
        assert_eq!(total, stars);
        let bonus = start.investment;
        assert_eq!(bonus.back_power, stars * 12);
        assert_eq!((bonus.speed, bonus.team_power), (speed, power));
        // 前台一星，技能额外发射八箭。两只特殊单位都不贡献星数或后台人数。
        assert!(
            bonus
                .wind_volley(10., || 2, |n| n - 1)
                .eq(std::iter::repeat_n((1, 160.), usize::from(stars) + 9))
        );
        let retry = game.restart_battle().unwrap();
        assert_eq!(retry.temporary_stars, start.temporary_stars);
        assert_eq!(retry.investment, start.investment);
    }
}

#[test]
fn lucky_crafts_and_recommendations_resolve_once() {
    use crate::{
        EquipmentLocation, Unit,
        session::{Action, ActionError, Decision, MatchSession},
    };
    let mut run = investment_run();
    pick(&mut run, 10, [101801, 100102, 100301]);
    let route = pick(&mut run, 10, [231601, 100102, 100301]);
    assert_eq!((run.coins(), run.equipment().len()), (103, 1));
    let owner = run.front()[0].unwrap();
    let copy = *run.unit(owner);
    let second = run.grant_reward_unit(copy);
    for unit in [owner, second] {
        let item = run.add_equipment(350202);
        assert!(run.equip_from_bag(item, unit));
    }
    run.grant_reward_unit(copy);
    assert_eq!(run.unit(owner).stars, 2);
    assert_eq!((run.lucky_tokens(), run.free_shop_refreshes()), (1, 2));
    for material in [350201, 350204] {
        let id = run.add_equipment(material);
        assert!(run.equip_from_bag(id, owner));
    }
    assert!(run.battle_equipment(owner).is_empty());
    assert_eq!((run.lucky_tokens(), run.free_shop_refreshes()), (2, 4));
    let [diamond, basic] = [350601, 350202].map(|item| run.add_equipment(item));
    assert!(run.combine_in_bag(diamond, basic));
    assert_eq!(run.equipment()[1].definition_id, 355100102);
    run.grant_equipment(35030203);
    assert_eq!(run.equipment()[2].definition_id, 35030203);
    let [huohuo, both] = [121702, 100402].map(|role| {
        run.grant_reward_unit(Unit {
            character: run.catalog().s2_character(role).unwrap(),
            stars: 1,
        })
    });
    let [a, b] = [350204, 350201].map(|item| run.add_equipment(item));
    let mut game = MatchSession::new(run, route)
        .unwrap()
        .into_decisions(|_| panic!());
    game.step(game.decision().0, Action::CombineInBag(b, a), |_| panic!())
        .unwrap();
    assert_eq!(
        (
            game.session().run().lucky_tokens(),
            game.session().run().equipment().len()
        ),
        (3, 3)
    );
    for (unit, expected) in [(huohuo, 35030407), (both, 47030408)] {
        game.step(game.decision().0, Action::UseLuckyToken(unit), |n| n - 1)
            .unwrap();
        let (
            id,
            Decision::LuckyToken {
                unit: target,
                options,
            },
        ) = game.decision()
        else {
            panic!()
        };
        assert_eq!((target, options[0]), (unit, expected));
        if unit == both {
            assert_eq!(options[1], 47030202);
        }
        assert_eq!(
            game.step(id, Action::Choose(4), |_| panic!()).unwrap_err(),
            ActionError::InvalidChoice
        );
        assert_eq!(
            game.decision(),
            (id, Decision::LuckyToken { unit, options })
        );
        game.step(id, Action::Choose(0), |_| panic!()).unwrap();
        let item = game.session().run().equipment().last().unwrap();
        assert_eq!(
            (item.definition_id, item.location),
            (expected, EquipmentLocation::Bag)
        );
    }
    assert_eq!(game.session().run().lucky_tokens(), 1);
}

#[test]
fn privilege_and_dissolution_follow_each_worn_instance() {
    use crate::session::MatchSession;
    let mut run = investment_run();
    let unit = run.field()[0].unwrap();
    let a = run.add_equipment(35030203);
    assert!(run.equip_from_bag(a, unit));
    pick(&mut run, 10, [331801, 100102, 100301]);
    assert_eq!(run.equipment()[0].definition_id, 35030507);
    assert!(run.equip_from_bag(run.equipment()[1].instance_id, unit));
    assert_eq!(run.investment_bonuses().damage_reduction.percent(), 7.84);
    let id = run.add_equipment(35040203);
    assert!(run.equip_from_bag(id, unit));
    let bonus = run.investment_bonuses();
    assert_eq!(bonus.damage_reduction.percent(), 15.2128);
    let rule = run.effects.dissolution().unwrap();
    assert_eq!(rule.extra_damage(35030507, 100., false), Some((3, 2.)));
    assert_eq!(rule.extra_damage(35040507, 100., true), Some((3, 2.)));
    let route = pick(&mut run, 17, [332001, 100301, 100403]);
    let inventory = run.equipment().to_vec();
    let mut game = MatchSession::new(run, route).unwrap();
    let b = game.start_battle(|| 7).unwrap();
    let mut roster = game.battle_roster(b.id).unwrap();
    assert_eq!(roster.dissolution, Some(rule));
    let first = roster.members.remove(0).equipment;
    assert_eq!(first.len(), 3);
    assert_eq!(
        first
            .iter()
            .filter(|item| item.definition_id == 35040507)
            .count(),
        2
    );
    assert_eq!(b.investment.damage_reduction.percent(), 18.7456);
    let retry = game.restart_battle().unwrap();
    assert_eq!(
        first,
        game.battle_roster(retry.id).unwrap().members[0].equipment
    );
    assert_eq!(inventory, game.run().equipment());

    let mut run = investment_run();
    pick(&mut run, 10, [332301, 100102, 100301]);
    let unit = run.field()[0].unwrap();
    for (id, allowed) in [
        (35030308, true),
        (35030308, false),
        (35030203, true),
        (35030203, true),
    ] {
        let item = run.add_equipment(id);
        assert_eq!(run.equip_from_bag(item, unit), allowed);
    }
    assert_eq!(
        run.battle_equipment(unit)
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [35030308, 35040203]
    );
}

#[test]
fn each_cost_promotes_and_excludes_only_the_first_successful_purchase() {
    let mut run = investment_run();
    pick(&mut run, 10, [303901, 100102, 100301]);
    assert_eq!(run.coins(), 105);
    for cost in 1..=5 {
        let first = run.catalog().character_id(cost, 1);
        let second = run.catalog().character_id(cost, 2);
        run.set_offer(0, Some(first));
        run.set_coins(0);
        assert!(run.buy_shop_offer(0).is_err());
        run.set_coins(100);
        let unit = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(unit).stars, 2);
        run.sell_unit(unit);
        let pool = run.card_pool().unwrap();
        assert!(pool.remaining(first) > 0);
        assert_eq!(pool.drawable(first), 0);
        run.set_offer(0, Some(second));
        let unit = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(unit).stars, 1);
        run.sell_unit(unit);
        assert!(run.card_pool().unwrap().drawable(second) > 0);
        assert!(run.recruitable(cost, 1).any(|ch| ch == first));
    }
}
