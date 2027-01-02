use super::*;

#[test]
fn report_rewards_only_use_final_attempt_and_known_statistics() {
    use crate::route::session::{BattleReport, BattleStats, MatchSession};
    let mut run = crate::tests::battle_state();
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
            crate::route::NodeResult::Win,
            100.,
            report,
            &mut vec![],
            |_| panic!()
        )
        .is_err()
    );
    let mut drops = vec![crate::items::CrystalDrop {
        quality: crate::items::CrystalQuality::Blue,
        contents: Box::default(),
    }];
    assert_eq!(
        game.finish_battle(
            last.id,
            crate::route::NodeResult::Win,
            100.,
            &mut drops,
            |_| unreachable!()
        ),
        Err(crate::route::FinishNodeError::MissingBattleStats(
            last.required_stats
        ))
    );
    assert_eq!(drops.len(), 1);
    assert_eq!(game.run().crystals.pending_loot(), 0);
    let (paid, _) = game
        .finish_battle_with_report(
            last.id,
            crate::route::NodeResult::Win,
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
            game.run().crystals.pending_loot()
        ),
        (1, 4, 2)
    );
    let loot = crate::items::CrystalDrop {
        quality: crate::items::CrystalQuality::Blue,
        contents: Box::new([crate::items::CrystalReward::Coins(1)]),
    };
    assert!(game.resolve_loot(loot).is_some());
    assert_eq!(game.run().crystals.pending_loot(), 1);
}

#[test]
fn loss_threshold_and_reward_replacement_compose() {
    use crate::{
        Health,
        board::BenchOccupant,
        items::{EquipmentBoxKind, EquipmentCatalog, ReforgePool},
    };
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
    assert_eq!((low.economy.coins(), low.effects.loss_gold(1)), (0, 5));
    assert!(low.items.equipment().is_empty());
    for _ in 0..3 {
        assert!(low.board.bench().iter().all(Option::is_none));
        route.start_battle(&low).unwrap();
        route
            .finish_combat_node(
                &mut low,
                crate::route::NodeResult::Win,
                100.,
                &mut vec![],
                |_| 0,
            )
            .unwrap();
        if route.stage() == RouteStage::SupplyChoice {
            route.complete_supply(&mut low, |_| 0).unwrap();
        }
    }
    fn basic_box(slot: &Option<BenchOccupant>) -> bool {
        matches!(slot, Some(BenchOccupant::Box(b)) if b.kind == EquipmentBoxKind::Basic)
    }
    assert!(low.board.bench().iter().all(basic_box));

    pick(&mut run, 2, [130601, 100101, 100201]);
    run.apply_loss_rewards(11, &mut |_| panic!());
    let before = run.economy.coins();
    pick(&mut run, 2, [130701, 100101, 100201]);
    assert_eq!(run.health().current, 50);
    assert_eq!(run.economy.coins(), before + 5);
    assert!(run.items.equipment().is_empty());
    assert!(run.board.bench().iter().all(basic_box));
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
    let before = run.economy.coins();
    pick(&mut run, 2, [200101, 100101, 100201]);
    assert_eq!(run.economy.coins(), before + 4);
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.economy.coins(), before + 6);
}

#[test]
fn trait_investments_use_actual_members_and_per_battle_counts() {
    use crate::{
        Position::Field,
        route::session::{MatchSession, TraitRules},
    };
    let mut run = investment_run();
    assert!(run.set_shop_progress(8, 0));
    pick(&mut run, 10, [240601, 100102, 100301]);
    pick(&mut run, 10, [240701, 100102, 100301]);
    let mut route = pick(&mut run, 10, [240801, 100102, 100301]);
    assert_eq!(run.investment_bonuses().traits, TraitRules::default());

    for (i, slot) in [1, 4, 5, 6].into_iter().enumerate() {
        let character = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(slot), character, 1);
    }
    for (group, count) in [(200602, 4), (200802, 4), (200902, 3)] {
        let group = run.catalog().s2_trait(group).unwrap();
        for slot in [0, 1, 4, 5].into_iter().take(count) {
            let ch = run.unit(run.board.field()[slot].unwrap()).character;
            run.add_extra_trait(ch, group);
        }
    }
    let king = run.board.field()[1].unwrap();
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
fn lineup_and_permanent_bonuses_use_separate_lifetimes() {
    use crate::{Position, Unit, items::EquipmentLocation};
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
fn mining_and_encounter_drops_keep_independent_quality_requests() {
    use crate::{
        Health,
        items::{CrystalDrop, CrystalQuality::*, CrystalReward},
        route::NodeResult,
    };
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
    assert_eq!(run.crystals.pending_mining().len(), 1);
    assert_eq!(run.resolve_mining(false, |_| 49), Some(Blue));
    let blue = run.resolve_investment_crystal(drop(Blue)).unwrap();
    run.open_crystal(blue).unwrap();
    assert_eq!(run.resolve_mining(false, |_| 50), None);
    pick(&mut run, 2, [301201, 100101, 100201]);
    let mut route = pick(&mut run, 2, [302001, 100101, 100201]);
    route.index = 6;
    assert!(run.crystals.next_investment().is_none());
    let mut drops = vec![drop(White)];
    route.start_battle(&run).unwrap();
    let (payout, _) = route
        .finish_combat_node(&mut run, NodeResult::Win, 100., &mut drops, |_| 0)
        .unwrap();
    assert_eq!((payout.shop_xp, run.crystals.pending().len()), (2, 2));
    let request = run.crystals.next_investment().unwrap();
    assert_eq!((request.quality, request.orb_id), (Rainbow, Some(121009)));
}

#[test]
fn high_level_and_lethal_settlements_apply_replacements_before_rewards() {
    use crate::{Health, Layout, Position, Unit, route::NodeResult, shop::BuyXpError};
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
    let original = run.board.field().to_vec();
    let mut route = pick(&mut run, 10, [302901, 100102, 100301]);
    assert_eq!(
        (
            run.shop_level_cap(),
            run.economy.level(),
            run.economy.experience(),
            run.economy.coins()
        ),
        (7, 7, 0, 32)
    );
    assert_eq!((run.population_limit(), run.units().count()), (8, 10));
    assert_eq!(&run.board.field()[..10], original);
    assert_eq!(run.board.bench(), &[None]);
    assert!(run.board.overflow().is_empty());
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
    assert_eq!(run.board.field()[9], original[9]);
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
    assert_eq!(run.economy.coins(), 99);
    assert_eq!(
        run.effects.defeat_protection().map(InvestmentId::id),
        Some(302801)
    );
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
    assert_eq!(run.effects.defeat_protection(), None);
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
fn promotions_and_team_bonuses_use_the_same_battle_roster() {
    use crate::{Position::Field, route::session::MatchSession};
    for (count, stars, speed, power) in [(0, 0, 0, 0), (1, 4, 0, 0), (3, 8, 5, 15), (5, 10, 30, 65)]
    {
        let mut run = investment_run();
        run.set_shop_progress(8, 0);
        for i in 0..count {
            let character = run.catalog().character_id(1, i);
            crate::tests::place_unit(&mut run, Field(4 + i), character, 1);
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
