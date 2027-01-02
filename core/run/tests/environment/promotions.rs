use super::*;
use run_core::{
    CharacterId, Unit,
    items::{
        CrystalQuality, CrystalReward, EquipmentBoxKind,
        ProjectorKind::{Intern, Perfect},
    },
};

fn give_copies(run: &mut RunState, character: CharacterId, count: usize) {
    let drop = run.add_crystal(
        CrystalQuality::Gold,
        vec![CrystalReward::Character(character); count],
    );
    run.open_crystal(drop).unwrap();
}

#[test]
fn projectors_are_usable_and_do_not_refill_after_resale_restart_or_plane_entry() {
    let mut game = start(152, &Default::default());
    let run = game.preparation().unwrap();
    let [first, second, expensive] = [0, 1, 2].map(|i| run.board().field()[i].unwrap());
    let a = run.unit(first).character;
    let b = run.unit(second).character;
    assert!(!run.use_projector(Intern, expensive));
    assert_eq!(run.items().projector_uses(Intern), 2);
    give_copies(run, a, 8);
    give_copies(run, b, 7);
    assert_eq!(run.unit(first).stars, 3);
    assert_eq!(run.unit(second).stars, 2);
    assert_eq!(run.items().projector_uses(Perfect), 0);
    assert!(run.use_projector(Intern, second));
    assert_eq!(run.unit(second).stars, 3);
    assert_eq!(run.items().projector_uses(Perfect), 1);
    let two_cost = run.unit(expensive).character;
    let stock = run.card_pool().unwrap().remaining(two_cost);
    assert!(run.use_projector(Perfect, expensive));
    assert_eq!(run.card_pool().unwrap().remaining(two_cost), stock - 1);
    assert!(!run.use_projector(Perfect, expensive));
    run.sell_unit(first);
    give_copies(run, a, 9);
    assert_eq!(run.items().projector_uses(Perfect), 0);

    game.start_battle(|| 42).unwrap();
    let retry = game.restart_battle().unwrap();
    game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    while game.route().current().id != "3-1" {
        advance(&mut game);
    }
    assert_eq!(game.run().items().projector_uses(Intern), 1);
    assert_eq!(game.run().items().projector_uses(Perfect), 0);
}

#[test]
fn sold_unplaced_and_two_cost_three_stars_do_not_count_towards_the_pair() {
    let mut game = start(152, &Default::default());
    let run = game.preparation().unwrap();
    let first = run.board().field()[0].unwrap();
    let a = run.unit(first).character;
    let b = run.catalog().character_id(1, 1);
    let c = run.catalog().character_id(1, 2);
    let expensive = run.catalog().character_id(2, 0);
    give_copies(run, a, 8);
    assert_eq!(run.sell_unit(first), 9);
    run.insert_unit(Unit {
        character: a,
        stars: 3,
    });
    give_copies(run, expensive, 8);
    give_copies(run, b, 8);
    assert_eq!(run.items().projector_uses(Perfect), 0);
    give_copies(run, c, 9);
    assert_eq!(run.items().projector_uses(Perfect), 1);
}

#[test]
fn buying_the_ninth_copy_completes_the_pair_with_or_without_a_free_slot() {
    for full in [false, true] {
        let mut game = start(152, &Default::default());
        let run = game.preparation().unwrap();
        let a = run.catalog().character_id(1, 0);
        let c = run.catalog().character_id(1, 2);
        give_copies(run, c, 9);
        give_copies(run, a, 7);
        if full {
            let empty = run
                .board()
                .bench()
                .iter()
                .filter(|slot| slot.is_none())
                .count();
            let boxes = vec![CrystalReward::Box(EquipmentBoxKind::Basic); empty];
            let drop = run.add_crystal(CrystalQuality::White, boxes);
            run.open_crystal(drop).unwrap();
        }
        assert_eq!(run.board().bench().contains(&None), !full);
        assert_eq!(run.items().projector_uses(Perfect), 0);
        let upgraded = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(upgraded).stars, 3);
        assert_eq!(run.items().projector_uses(Perfect), 1);
    }
}

#[test]
fn chosen_supply_can_complete_the_pair() {
    let mut game = start(152, &Default::default());
    let run = game.preparation().unwrap();
    let a = run.catalog().character_id(1, 0);
    let b = run.catalog().character_id(1, 1);
    give_copies(run, a, 8);
    give_copies(run, b, 7);
    while game.route().stage() != RouteStage::SupplyChoice {
        advance(&mut game);
    }
    assert_eq!(game.run().items().projector_uses(Perfect), 0);
    game.take_supply(
        &[SupplyOption {
            character: b,
            equipment: &[],
        }],
        0,
        |_| 0,
    )
    .unwrap();
    assert_eq!(game.run().items().projector_uses(Perfect), 1);
}

#[test]
fn two_instances_of_the_same_character_count_even_in_overflow_only_for_152() {
    for (portal, expected) in [(138, 0), (152, 1)] {
        let mut game = start(portal, &Default::default());
        let run = game.preparation().unwrap();
        let c = run.catalog().character_id(1, 2);
        let mut rewards = vec![CrystalReward::Box(EquipmentBoxKind::Basic); 8];
        rewards.extend(vec![CrystalReward::Character(c); 18]);
        let drop = run.add_crystal(CrystalQuality::Gold, rewards);
        run.open_crystal(drop).unwrap();
        let stars: Vec<_> = run
            .board()
            .overflow()
            .iter()
            .flatten()
            .filter_map(|slot| slot.unit())
            .map(|id| run.unit(id).stars)
            .collect();
        assert_eq!(stars, [3, 3]);
        assert_eq!(run.items().projector_uses(Perfect), expected);
    }
}

#[test]
fn a_chain_that_ends_at_four_stars_does_not_reward_the_intermediate_three() {
    let mut op = opening();
    op.catalog =
        CharacterCatalog::new([3, 2, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 4 }; n]))
            .into();
    let mut selection = EnvironmentSelection::new(91, 2, [152, 101, 102]).unwrap();
    let (mut run, _) = selection
        .choose(action(0, 0), &op, &Default::default(), |_| 0)
        .unwrap();
    let target = run.board().field()[1].unwrap();
    let character = run.unit(target).character;
    give_copies(&mut run, character, 7);
    // 直接构造两份三星材料，隔离测试这一次投影的连升结算。
    for slot in [7, 8] {
        let id = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        run.set_position(Position::Bench(slot), Some(id)).unwrap();
    }
    assert!(run.use_projector(Intern, target));
    assert_eq!(run.unit(target).stars, 4);
    assert_eq!(run.items().projector_uses(Perfect), 0);
    let another = run.catalog().character_id(1, 0);
    give_copies(&mut run, another, 8);
    assert_eq!(run.items().projector_uses(Perfect), 0);
}
