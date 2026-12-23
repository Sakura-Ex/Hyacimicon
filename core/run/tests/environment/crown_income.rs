use super::*;
use run_core::{CompletedNode, EquipmentLocation};

fn arena(enabled: bool) -> MatchSession {
    let mut game = start(
        104,
        &EnvironmentInputs {
            count_crown_income: enabled,
            ..Default::default()
        },
    );
    while game.route().current().id != "2-1" {
        advance(&mut game);
    }
    let run = game.preparation().unwrap();
    run.set_coins(100);
    assert!(run.equip_from_bag(run.equipment()[0].instance_id, run.field()[0].unwrap()));
    game
}

#[test]
fn crown_pays_on_every_third_accepted_preparation_only_in_the_trial() {
    for trial in [false, true] {
        let mut game = arena(trial);
        for (node, due) in [
            ("2-1", false),
            ("2-2", false),
            ("2-4", true),
            ("2-5", false),
            ("2-6", false),
            ("2-7", true),
        ] {
            while game.route().stage() != RouteStage::NodeEntered {
                advance(&mut game);
            }
            assert_eq!(game.route().current().id, node);
            let old = game.start_battle(|| 1).unwrap();
            let retry = game.restart_battle().unwrap();
            assert_eq!(
                game.finish_battle(
                    old.id,
                    NodeResult::Win,
                    100.0,
                    &mut vec![],
                    |_| unreachable!()
                ),
                Err(FinishNodeError::StaleAttempt)
            );
            assert_eq!(
                game.finish_battle(
                    retry.id,
                    NodeResult::Win,
                    101.0,
                    &mut vec![],
                    |_| unreachable!()
                ),
                Err(FinishNodeError::InvalidProgress)
            );
            let (paid, _) = game
                .finish_battle(retry.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
                .unwrap();
            let crown = u32::from(trial && due);
            assert_eq!(
                (paid.gold.crown_gold, paid.gold.total()),
                (crown, 13 + crown)
            );
        }
        assert_eq!(game.run().coins(), if trial { 180 } else { 178 });
    }
}

#[test]
fn settlement_checks_crown_income_before_consuming_progress() {
    let mut game = arena(true);
    let run = game.preparation().unwrap();
    let win = CompletedNode::Battle(NodeResult::Win);
    for _ in 0..2 {
        run.settle_node(win, 100);
    }
    run.settle_node(CompletedNode::Supply, 100);
    run.set_coins(u32::MAX - 13);
    for _ in 0..2 {
        assert_eq!(run.preview_node(win, 100).gold.crown_gold, 1);
        assert_eq!(
            run.try_settle_node(win, 100),
            Err(FinishNodeError::BalanceOverflow)
        );
        assert_eq!((run.coins(), run.win_streak()), (u32::MAX - 13, 7));
    }
    run.set_coins(u32::MAX - 14);
    assert_eq!(run.try_settle_node(win, 100).unwrap().gold.total(), 14);
    assert_eq!(run.coins(), u32::MAX);
    assert_eq!(run.preview_node(win, 100).gold.crown_gold, 0);
}

#[test]
fn selling_a_crown_holder_requires_room_for_the_full_price() {
    let mut game = arena(true);
    let run = game.preparation().unwrap();
    let holder = run.field()[0].unwrap();
    let crown = run.equipment()[0];
    let limit = run.population_limit();
    run.set_coins(u32::MAX);
    assert_eq!(run.sell_unit(holder), 0);
    assert_eq!(run.coins(), u32::MAX);
    assert_eq!(run.field()[0], Some(holder));
    assert_eq!(run.equipment(), &[crown]);
    run.set_coins(u32::MAX - 1);
    assert_eq!(run.sell_unit(holder), 1);
    assert_eq!(run.coins(), u32::MAX);
    assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
    assert_eq!(run.population_limit(), limit);
}

#[test]
fn only_the_same_fielded_holder_and_equipment_continue_the_period() {
    let mut game = arena(true);
    let run = game.preparation().unwrap();
    let loss = CompletedNode::Battle(NodeResult::Loss);
    let first = run.field()[0].unwrap();
    let second = run.field()[1].unwrap();
    for _ in 0..2 {
        run.settle_node(loss, 0);
    }
    run.set_equipment_location(0, EquipmentLocation::Bag);
    let replacement = run.add_equipment(350701);
    assert!(run.equip_from_bag(replacement, first));
    assert_eq!(run.settle_node(loss, 0).gold.crown_gold, 0);
    run.set_equipment_location(
        1,
        EquipmentLocation::Equipped {
            unit: second,
            slot: 0,
        },
    );
    for _ in 0..2 {
        assert_eq!(run.settle_node(loss, 0).gold.crown_gold, 0);
    }
    run.swap_positions(Position::Field(1), Position::Bench(0))
        .unwrap();
    assert_eq!(run.settle_node(loss, 0).gold.crown_gold, 0);
    run.swap_positions(Position::Bench(0), Position::Field(1))
        .unwrap();
    for expected in [0, 0, 1] {
        assert_eq!(run.settle_node(loss, 0).gold.crown_gold, expected);
    }
}

#[test]
fn crafted_crowns_count_separately_and_supply_does_not_advance_preparations() {
    let mut input = gifts::diamond_inputs();
    input.count_crown_income = true;
    let mut game = start(131, &input);
    let run = game.preparation().unwrap();
    let red = run.equipment()[0].instance_id;
    let blue = run.add_equipment(350602);
    let holder = run.field()[0].unwrap();
    assert!(run.equip_from_bag(red, holder));
    assert!(run.equip_from_bag(blue, holder));
    assert_eq!((run.population_limit(), run.back().len()), (4, 7));
    let second = run.add_equipment(350701);
    assert!(run.equip_from_bag(second, run.field()[1].unwrap()));
    for (node, expected) in [
        (CompletedNode::TeaBreak, 0),
        (CompletedNode::Supply, 0),
        (CompletedNode::Battle(NodeResult::Loss), 0),
        (CompletedNode::Battle(NodeResult::Win), 2),
    ] {
        assert_eq!(run.settle_node(node, 0).gold.crown_gold, expected);
    }
}

#[test]
fn copied_equipment_is_paid_once_and_the_pair_can_leave_after_a_crown_loss() {
    let mut config = opening();
    let mut catalog =
        CharacterCatalog::new([3, 2, 1, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[
            100402, 111202, 122502, 110502, 121102, 120302, 121302, 141402,
        ])
        .unwrap();
    let moon = catalog.character_id(5, 0);
    config.catalog = catalog.into();
    let input = EnvironmentInputs {
        count_crown_income: true,
        ..Default::default()
    };
    let (mut run, _) = EnvironmentSelection::new(91, 2, [104, 101, 102])
        .unwrap()
        .choose(action(0, 0), &config, &input, |_| 0)
        .unwrap();
    run.swap_positions(Position::Field(0), Position::Bench(1))
        .unwrap();
    let source = run.insert_unit(run_core::Unit {
        character: moon,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(source)).unwrap();
    let (_, back) = run.twin_dragons().unwrap();
    let crown = run.add_equipment(350701);
    assert!(run.equip_from_bag(crown, back));
    assert_eq!(run.battle_equipment(source)[0].instance_id, crown);
    for expected in [0, 0, 1] {
        let paid = run.settle_node(CompletedNode::TeaBreak, 0);
        assert_eq!(paid.gold.crown_gold, expected);
    }
    run.swap_positions(Position::Bench(0), Position::Field(3))
        .unwrap();
    assert_eq!((run.back().len(), run.population_limit()), (8, 5));
    run.remove_equipment(0);
    assert_eq!((run.back().len(), run.population_limit()), (7, 4));
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(run.twin_dragons(), None);
    assert_eq!((run.back().len(), run.population_limit()), (6, 3));
}
