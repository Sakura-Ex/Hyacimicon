use super::*;
use run_core::{
    CompletedNode, CrystalDrop, CrystalReward,
    Position::{Bench, Field},
    route::StartBattleError,
};

fn won_crown() -> MatchSession {
    let mut game = start(104, &Default::default());
    while game.route().current().id != "2-1" {
        advance(&mut game);
    }
    assert_eq!(game.run().win_streak(), 5);
    assert_eq!(game.run().equipment()[0].definition_id, 350701);
    game
}

fn field_four(run: &mut RunState) {
    assert!(run.set_shop_progress(3, 0));
    assert_eq!(run.population_limit(), 4);
    run.swap_positions(Bench(0), Field(3)).unwrap();
    assert_eq!(run.field().iter().flatten().count(), 4);
}

#[test]
fn crown_capacity_tracks_ownership_across_sources_and_obeys_slot_and_level_limits() {
    let mut game = won_crown();
    let run = game.preparation().unwrap();
    field_four(run);
    assert!(run.set_extra_population(0));
    assert_eq!(run.back().len(), 7);
    assert!(!run.set_shop_progress(2, 0));
    let item = run.equipment()[0].instance_id;
    assert!(run.equip_from_bag(item, run.field()[0].unwrap()));
    assert_eq!(run.population_limit(), 4);
    assert!(run.set_extra_population(1));
    assert_eq!(run.population_limit(), 5);
    let second = run.add_equipment(350701);
    assert_eq!(run.population_limit(), 5);
    run.remove_equipment(0);
    assert_eq!(run.equipment()[0].instance_id, second);
    assert_eq!(run.back().len(), 8);
    assert_eq!(run.population_limit(), 5);
    run.remove_equipment(0);
    assert_eq!(run.population_limit(), 4);
    assert!(!run.set_extra_population(0));
    run.add_equipment(350701);
    assert!(run.set_extra_population(u8::MAX));
    assert_eq!((run.population_limit(), run.back().len()), (13, 9));
}

#[test]
fn losing_the_bonus_rejects_an_overfull_start_before_seeding_and_allows_recovery() {
    let mut game = won_crown();
    field_four(game.preparation().unwrap());
    let mut fork = game.clone();
    let run = game.preparation().unwrap();
    run.remove_equipment(0);
    assert_eq!((run.population_limit(), run.back().len()), (3, 6));
    assert_eq!(
        game.start_battle(|| unreachable!()).unwrap_err(),
        StartBattleError::PopulationExceeded
    );
    assert_eq!(game.route().stage(), RouteStage::NodeEntered);
    game.reposition(Field(3), Bench(0)).unwrap();
    game.start_battle(|| 1).unwrap();
    fork.start_battle(|| 2).unwrap();
    assert_eq!(fork.run().population_limit(), 4);
}

#[test]
fn external_payout_can_retry_without_paying_twice_after_losing_capacity() {
    let game = won_crown();
    let (mut run, mut route) = (game.run().clone(), game.route().clone());
    field_four(&mut run);
    run.set_coins(u32::MAX);
    route.start_battle(&run).unwrap();
    let win = CompletedNode::Battle(NodeResult::Win);
    assert_eq!(
        run.try_settle_node(win, u32::MAX),
        Err(FinishNodeError::BalanceOverflow)
    );
    assert_eq!((run.coins(), run.win_streak()), (u32::MAX, 5));
    run.set_coins(0);
    let payout = run.try_settle_node(win, u32::MAX).unwrap();
    run.remove_equipment(0);
    assert_eq!(
        route
            .complete_node(&mut run, |_| unreachable!())
            .unwrap_err()
            .actual,
        RouteStage::Stale
    );
    run.swap_positions(Field(3), Bench(0)).unwrap();
    route.complete_node(&mut run, |_| 0).unwrap();
    assert_eq!((run.coins(), run.win_streak()), (payout.gold.total(), 6));
}

#[test]
fn low_level_settlement_checks_the_current_cap_before_drops_or_dealing() {
    for reward in [false, true] {
        let mut game = won_crown();
        if reward {
            while game.route().current().id != "2-6" {
                advance(&mut game);
            }
        }
        let (mut run, mut route) = (game.run().clone(), game.route().clone());
        field_four(&mut run);
        if !reward {
            route.start_battle(&run).unwrap();
        }
        run.remove_equipment(0);
        let old = route.clone();
        let event = if reward {
            CompletedNode::Reward(route.current())
        } else {
            CompletedNode::Battle(NodeResult::Win)
        };
        let coins = run.coins();
        let mut drops = vec![CrystalDrop {
            quality: CrystalQuality::White,
            contents: Box::new([CrystalReward::Coins(3)]),
        }];
        let original = drops.clone();
        let err = if reward {
            route.finish_reward_node(&mut run, coins, &mut drops, |_| unreachable!())
        } else {
            route.finish_combat_node(
                &mut run,
                NodeResult::Win,
                100.0,
                &mut drops,
                |_| unreachable!(),
            )
        };
        assert_eq!(err, Err(FinishNodeError::PopulationExceeded));
        assert_eq!(drops, original);
        assert_eq!(run.coins(), coins);
        assert_eq!(
            run.try_settle_node(event, coins),
            Err(FinishNodeError::PopulationExceeded)
        );
        assert_eq!(
            route
                .complete_node(&mut run, |_| unreachable!())
                .unwrap_err()
                .actual,
            RouteStage::Stale
        );
        assert_eq!(route, old);
        assert!(run.set_extra_population(1));
        if reward {
            route
                .finish_reward_battle(&mut run, coins, 100.0, &mut drops, |_| 0)
                .unwrap();
        } else {
            route
                .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut drops, |_| 0)
                .unwrap();
        }
        assert!(drops.is_empty());
    }
}

#[test]
fn tea_break_skips_lineup_validation_but_the_next_battle_still_checks_capacity() {
    let mut game = won_crown();
    while game.route().current().id != "2-6" {
        advance(&mut game);
    }
    let run = game.preparation().unwrap();
    field_four(run);
    run.remove_equipment(0);
    let coins = run.coins();
    for event in [CompletedNode::TeaBreak, CompletedNode::Supply] {
        assert_eq!(
            run.clone().try_settle_node(event, coins),
            Ok(run.preview_node(event, coins))
        );
    }
    let mut drops = vec![CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: [CrystalReward::Coins(2)].into(),
    }];
    let (paid, _) = game.claim_tea_break(&mut drops, |_| 0).unwrap();
    assert_eq!(paid.shop_xp, 0);
    assert_eq!(game.run().coins(), coins + paid.gold.total());
    assert_eq!(game.route().current().id, "2-7");
    assert!(drops.is_empty());
    assert_eq!(
        game.start_battle(|| unreachable!()).unwrap_err(),
        StartBattleError::PopulationExceeded
    );
    game.reposition(Field(3), Bench(0)).unwrap();
    while game.route().current().id != "3-6" {
        advance(&mut game);
    }
    assert_eq!(
        game.claim_tea_break(&mut vec![], |_| unreachable!()),
        Err(FinishNodeError::InvalidOutcome)
    );
}

#[test]
fn losing_the_last_back_slot_keeps_its_occupant_until_the_row_can_shrink() {
    let mut config = opening();
    config.layout.field = 5;
    let (mut run, route) = EnvironmentSelection::new(91, 2, [104, 101, 102])
        .unwrap()
        .choose(action(0, 0), &config, &Default::default(), |_| 0)
        .unwrap();
    run.add_equipment(350701);
    run.swap_positions(Field(1), Field(4)).unwrap();
    run.swap_positions(Field(2), Field(5)).unwrap();
    let last = run.field()[5];
    run.remove_equipment(0);
    assert_eq!(run.population_limit(), 3);
    assert_eq!(run.field()[5], last);
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(
        game.start_battle(|| unreachable!()),
        Err(StartBattleError::PopulationExceeded)
    );
    game.reposition(Field(4), Field(1)).unwrap();
    assert_eq!(game.run().back(), &[last]);
    game.start_battle(|| 1).unwrap();
}

#[test]
fn projector_crafts_on_promotion_and_selling_the_holder_keeps_the_bonus() {
    use run_core::{Consumable, EquipmentLocation, Unit};
    let mut game = start(131, &gifts::diamond_inputs());
    let run = game.preparation().unwrap();
    let fielded = run.field()[0].unwrap();
    let copy = run.insert_unit(Unit {
        character: run.unit(fielded).character,
        stars: 1,
    });
    run.set_position(Bench(2), Some(copy)).unwrap();
    let first = run.equipment()[0].instance_id;
    assert!(run.equip_from_bag(first, fielded));
    let other = run.add_equipment(350602);
    assert!(run.equip_from_bag(other, copy));
    let crystal = run.add_crystal(
        CrystalQuality::Blue,
        [CrystalReward::Item(Consumable::EmployeeProjector)],
    );
    run.open_crystal(crystal).unwrap();
    assert!(run.use_employee_projector(fielded));
    assert_eq!(run.unit(fielded).stars, 2);
    assert_eq!(
        (
            run.equipment()[0].definition_id,
            run.back().len(),
            run.population_limit()
        ),
        (350701, 7, 4)
    );
    assert_eq!(run.sell_unit(fielded), 3);
    assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
    assert_eq!((run.back().len(), run.population_limit()), (7, 4));
}

#[test]
fn only_ordinary_inventory_changes_capacity_when_the_catalog_replaces_definitions() {
    use run_core::{Consumable, ReforgeTarget};
    let input = EnvironmentInputs {
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![], vec![350701, 42], vec![], vec![], [350601, 350602]),
            [(42, 350701)].into(),
        )
        .into(),
        ..Default::default()
    };
    let mut game = start(104, &input);
    let run = game.preparation().unwrap();
    run.add_aha_equipment(350701).unwrap();
    assert_eq!((run.back().len(), run.population_limit()), (6, 3));
    let item = run.add_equipment(42);
    let drop = run.add_crystal(
        CrystalQuality::Blue,
        [Consumable::PrivilegeCard, Consumable::Furnace].map(CrystalReward::Item),
    );
    run.open_crystal(drop).unwrap();
    assert!(run.use_privilege_card(run.consumables()[0].id, item));
    assert_eq!((run.back().len(), run.population_limit()), (7, 4));
    assert!(run.use_furnace(ReforgeTarget::BagEquipment(item), |_| unreachable!()));
    assert_eq!((run.back().len(), run.population_limit()), (6, 3));
}
