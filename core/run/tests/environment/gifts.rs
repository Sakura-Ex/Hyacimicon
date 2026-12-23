use super::*;
use run_core::{EquipmentKind, EquipmentLocation};

// 4.7 S2 的邀请奖励按季表物品编号验收，不用效果参数推算。
const INVITATIONS: [(u32, u32); 18] = [
    (2101, 355100102),
    (2102, 355100202),
    (2103, 355100302),
    (2104, 355100402),
    (2105, 355100502),
    (2107, 355100802),
    (2108, 355100902),
    (2109, 355101002),
    (2110, 355101202),
    (2111, 355200102),
    (2112, 355200202),
    (2113, 355200302),
    (2114, 355200402),
    (2115, 355200502),
    (2116, 355200602),
    (2117, 355200702),
    (2118, 355200802),
    (2119, 355200902),
];

fn reward_inputs() -> EnvironmentInputs {
    EnvironmentInputs {
        equipment: EquipmentCatalog::new(
            [(350601, 11, 355100102), (350602, 11, 355200102)],
            ReforgePool::new(
                vec![11, 12, 13, 14],
                vec![],
                vec![],
                INVITATIONS.iter().map(|&(_, def)| def).collect(),
                [350601, 350602],
            ),
            Default::default(),
        )
        .into(),
        ..Default::default()
    }
}

#[test]
fn every_invitation_grants_the_season_item_once_and_allows_equipping_it() {
    let inputs = reward_inputs();
    for (portal, definition) in INVITATIONS {
        let mut game = start(portal, &inputs);
        let run = game.preparation().unwrap();
        assert_eq!(run.environment(), Some(id(portal)));
        assert!(boxes(run).is_empty());
        assert_eq!(run.equipment().len(), 1);
        assert_eq!(run.equipment()[0].definition_id, definition);
        assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
        let instance = run.equipment()[0].instance_id;
        let unit = run.field()[0].unwrap();
        assert!(run.equip_from_bag(instance, unit));
        assert!(!run.equip_from_bag(instance, unit));
        assert_eq!(
            run.equipment()[0].location,
            EquipmentLocation::Equipped { unit, slot: 0 }
        );
        while game.route().current().id != "3-1" {
            advance(&mut game);
        }
        assert_eq!(game.run().equipment().len(), 1);
    }
}

#[test]
fn diamond_and_unopened_box_are_separate_rewards_that_can_be_combined_later() {
    for (portal, diamond, product) in [(131, 350601, 355100102), (132, 350602, 355200102)] {
        let mut game = start(portal, &reward_inputs());
        let run = game.preparation().unwrap();
        assert_eq!(boxes(run), [EquipmentBoxKind::Basic]);
        assert_eq!(run.equipment().len(), 1);
        assert_eq!(run.equipment()[0].definition_id, diamond);
        let first = run.equipment()[0].instance_id;
        let pos = Position::Bench(1);
        assert_eq!(run.view_equipment_box(pos, |_| 0), Some([11, 12, 13, 14]));
        let second = run.open_equipment_box(pos, 0).unwrap();
        assert_ne!(first, second);
        assert!(run.combine_in_bag(first, second));
        assert_eq!(run.equipment()[0].definition_id, product);
        assert_eq!(run.equipment().len(), 1);
        while game.route().current().id != "3-1" {
            advance(&mut game);
        }
        assert!(boxes(game.run()).is_empty());
        assert_eq!(game.run().equipment().len(), 1);
    }
}

pub(super) fn diamond_inputs() -> EnvironmentInputs {
    EnvironmentInputs {
        equipment: EquipmentCatalog::new(
            EquipmentCatalog::S2_DIAMOND_RECIPES,
            ReforgePool::new(
                (350201..=350208).collect(),
                vec![],
                vec![],
                INVITATIONS.iter().map(|&(_, id)| id).collect(),
                [350601, 350602],
            ),
            Default::default(),
        )
        .into(),
        ..Default::default()
    }
}

#[test]
fn s2_diamonds_use_the_opened_material_or_a_second_diamond() {
    let input = diamond_inputs();
    for (portal, product) in [(131, 355100202), (132, 355200102)] {
        let mut game = start(portal, &input);
        let run = game.preparation().unwrap();
        let diamond = run.equipment()[0].instance_id;
        let pos = Position::Bench(1);
        assert_eq!(
            run.view_equipment_box(pos, |_| 0),
            Some([350201, 350202, 350203, 350204])
        );
        let basic = run.open_equipment_box(pos, 0).unwrap();
        for (material, expected) in [(352101, 355200702), (350601, 350701), (350602, 350701)] {
            let mut other = run.clone();
            let extra = other.add_equipment(material);
            assert!(other.combine_in_bag(extra, diamond));
            assert_eq!(other.equipment().last().unwrap().definition_id, expected);
            assert_eq!(other.back().len(), 6 + usize::from(expected == 350701));
            assert_eq!(
                other.population_limit(),
                run.population_limit() + usize::from(expected == 350701)
            );
        }

        let unit = run.field()[0].unwrap();
        assert!(run.equip_from_bag(diamond, unit));
        assert!(run.equip_from_bag(basic, unit));
        assert_eq!(run.equipment().len(), 1);
        let item = run.equipment()[0];
        assert_eq!((item.instance_id, item.definition_id), (diamond, product));
        assert_eq!(item.location, EquipmentLocation::Equipped { unit, slot: 0 });
    }
}

#[test]
fn wrong_item_kind_cannot_consume_a_choice_or_deal_cards() {
    let mut selection = EnvironmentSelection::new(91, 2, [2110, 2114, 131]).unwrap();
    let before = *selection.options().unwrap();
    assert_eq!(
        selection
            .choose(action(0, 2), &opening(), &box_inputs(), |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::MissingEquipment {
            definition: 350601,
            expected: EquipmentKind::Diamond,
        }
    );
    let input = EnvironmentInputs {
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![355101202, 355200402],
                vec![],
                vec![],
                vec![],
                [350601, 350602],
            ),
            Default::default(),
        )
        .into(),
        ..Default::default()
    };
    for (i, definition) in [(0, 355101202), (1, 355200402)] {
        assert_eq!(
            selection
                .choose(action(0, i), &opening(), &input, |_| unreachable!())
                .unwrap_err(),
            EnvironmentError::MissingEquipment {
                definition,
                expected: EquipmentKind::StarEmblem
            }
        );
    }
    assert_eq!(
        selection
            .choose(action(0, 2), &opening(), &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::MissingBoxOffers(EquipmentBoxKind::Basic)
    );
    assert_eq!(selection.revision(), 0);
    assert_eq!(selection.options(), Some(&before));
    assert!(
        selection
            .choose(action(0, 1), &opening(), &reward_inputs(), |_| 0)
            .is_ok()
    );
}

#[test]
fn refreshed_gifts_preserve_the_blessing_and_opening_shop() {
    let mut opening = opening();
    opening.bonuses = OpeningBonuses {
        coin_blessing_unlocked: true,
        cleared_first_plane_last_run: true,
    };
    let (control, _) = RunState::start_standard_with_bonuses(
        opening.layout,
        opening.catalog.clone(),
        opening.starting_hp,
        opening.lineup,
        opening.bonuses,
        |_| 0,
    );
    for (portal, definition) in [
        (131, 350601),
        (132, 350602),
        (2110, 355101202),
        (2114, 355200402),
    ] {
        let mut selection = EnvironmentSelection::new(91, 2, [101, 102, 150]).unwrap();
        selection.refresh(action(0, 2), portal).unwrap();
        let chosen = selection.options().unwrap()[2].option_id;
        let (run, _) = selection
            .choose(action(1, chosen), &opening, &reward_inputs(), |_| 0)
            .unwrap();
        assert_eq!(run.environment(), Some(id(portal)));
        assert_eq!(run.equipment()[0].definition_id, definition);
        assert_eq!(run.offers(), control.offers());
        assert_eq!(
            run.pending_crystals().collect::<Vec<_>>(),
            control.pending_crystals().collect::<Vec<_>>()
        );
        assert_eq!(run.free_shop_refreshes(), 0);
    }
}

#[test]
fn extra_four_cost_recruit_reserves_a_copy_before_play_and_can_be_sold() {
    let mut selection = EnvironmentSelection::new(91, 2, [109, 150, 102]).unwrap();
    let mut start = opening();
    start.catalog =
        CharacterCatalog::new([3, 2, 1, 2, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]))
            .into();
    let mut input = EnvironmentInputs::default();
    assert_eq!(
        selection
            .choose(action(0, 0), &start, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::MissingRecruit
    );
    let wrong = start.catalog.character_id(3, 0);
    input.recruit = Some(wrong);
    assert_eq!(
        selection
            .choose(action(0, 0), &start, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::InvalidRecruit(wrong)
    );
    let foreign =
        CharacterCatalog::new([8, 2, 1, 1, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]))
            .character_id(4, 0);
    input.recruit = Some(foreign);
    assert_eq!(
        selection
            .choose(action(0, 0), &start, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::InvalidRecruit(foreign)
    );
    assert_eq!(selection.revision(), 0);
    let recruit = start.catalog.character_id(4, 1);
    input.recruit = Some(recruit);
    let (mut run, route) = selection
        .choose(action(0, 0), &start, &input, |_| 0)
        .unwrap();
    assert_eq!(run.units().count(), 5);
    let unit = run.bench()[1].unwrap().unit().unwrap();
    assert_eq!(run.unit(unit).character, recruit);
    assert_eq!(run.unit(unit).stars, 1);
    assert_eq!(run.card_pool().unwrap().remaining(recruit), 9);
    assert_eq!(run.sell_unit(unit), 4);
    assert_eq!(run.card_pool().unwrap().remaining(recruit), 10);
    let mut game = MatchSession::new(run, route).unwrap();
    while game.route().current().id != "3-1" {
        advance(&mut game);
    }
    assert_eq!(game.run().card_pool().unwrap().remaining(recruit), 10);
    assert!(!game.run().units().any(|(_, u)| u.character == recruit));
}

#[test]
fn reward_nodes_do_not_increment_streak_and_only_first_five_wins_grant_a_crown() {
    use run_core::CompletedNode;
    let mut game = start(104, &Default::default());
    for _ in 0..2 {
        advance(&mut game);
    }
    assert_eq!(game.run().win_streak(), 0);
    while game.route().current().id != "1-9" {
        advance(&mut game);
    }
    assert_eq!(game.run().win_streak(), 4);
    let preview = game
        .run()
        .preview_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert_eq!(preview.gold.streak_after, 5);
    assert!(game.run().equipment().is_empty());
    let old = game.start_battle(|| 4).unwrap();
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
    assert!(game.run().equipment().is_empty());
    game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().equipment().len(), 1);
    assert_eq!(game.run().equipment()[0].definition_id, 350701);
    let loss = game.start_battle(|| 5).unwrap();
    game.finish_battle(loss.id, NodeResult::Loss, 90.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().win_streak(), 0);
    while game.route().stage() != RouteStage::Finished {
        advance(&mut game);
    }
    assert!(game.run().win_streak() > 5);
    assert_eq!(game.run().equipment().len(), 1);
}

#[test]
fn arena_reward_can_be_equipped_and_removal_does_not_reset_the_milestone() {
    use run_core::CompletedNode::Battle;
    for portal in [104, 138] {
        let mut game = start(portal, &Default::default());
        let run = game.preparation().unwrap();
        // 预先持有一件同号装备不应吞掉首次五连胜的奖励。
        run.add_equipment(350701);
        for _ in 0..6 {
            run.settle_node(Battle(NodeResult::Win), run.coins());
        }
        assert_eq!(run.equipment().len(), if portal == 104 { 2 } else { 1 });
        let item = run.equipment().last().unwrap().instance_id;
        let first = run.field()[0].unwrap();
        assert!(run.equip_from_bag(item, first));
        while !run.equipment().is_empty() {
            run.remove_equipment(0);
        }
        run.settle_node(Battle(NodeResult::Loss), run.coins());
        for _ in 0..5 {
            run.settle_node(Battle(NodeResult::Win), run.coins());
        }
        assert!(run.equipment().is_empty());
    }
}
