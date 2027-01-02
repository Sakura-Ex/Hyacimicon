use super::*;
use crate::items::Consumable;

#[test]
fn nested_drops_wait_for_separate_clicks_and_obey_bench_capacity() {
    use crate::Position;
    use CrystalQuality::{Blue, Gold, White};
    let mut run = crate::tests::state();
    let character = crate::tests::character(0);
    let filler = crate::tests::place_unit(&mut run, Position::Bench(0), character, 1);
    let waiting = run.add_crystal(White, []);
    let parent = run.add_crystal(
        Gold,
        [
            CrystalReward::Character(character),
            CrystalReward::Crystal(CrystalDrop {
                quality: Blue,
                contents: [
                    CrystalReward::Coins(7),
                    CrystalReward::Crystal(CrystalDrop {
                        quality: Gold,
                        contents: [CrystalReward::Equipment(42)].into(),
                    }),
                ]
                .into(),
            }),
            CrystalReward::Crystal(CrystalDrop {
                quality: Blue,
                contents: [CrystalReward::Coins(2)].into(),
            }),
        ],
    );
    let receipt = run.open_crystal(parent).unwrap();
    let [
        GrantedCrystalReward::Character(_),
        GrantedCrystalReward::Crystal(first),
        GrantedCrystalReward::Crystal(second),
    ] = *receipt
    else {
        panic!("expected two child crystals")
    };
    assert_ne!(first, second);
    assert_eq!(
        run.crystals.pending().collect::<Vec<_>>(),
        [(waiting, White), (first, Blue), (second, Blue)]
    );
    assert!(run.open_crystal(first).is_none());
    assert_eq!(run.economy.coins(), 0);
    let sale = run.sell_unit(filler);
    assert!(run.open_crystal(parent).is_none());
    run.open_crystal(second).unwrap();
    assert_eq!(run.economy.coins(), sale + 2);
    let receipt = run.open_crystal(first).unwrap();
    let [
        GrantedCrystalReward::Coins(7),
        GrantedCrystalReward::Crystal(grandchild),
    ] = *receipt
    else {
        panic!("expected grandchild")
    };
    assert_eq!(run.economy.coins(), sale + 9);
    assert_eq!(
        run.crystals.pending().collect::<Vec<_>>(),
        [(waiting, White), (grandchild, Gold)]
    );
    assert!(run.items.equipment().is_empty());
    run.open_crystal(grandchild).unwrap();
    assert_eq!(run.items.equipment()[0].definition_id, 42);
    assert!(run.open_crystal(grandchild).is_none());
}

#[test]
fn full_bench_blocks_even_a_coin_crystal_until_a_slot_is_free() {
    let mut run = crate::tests::state();
    let character = crate::tests::character(0);
    let units = [0, 1]
        .map(|slot| crate::tests::place_unit(&mut run, crate::Position::Bench(slot), character, 1));
    let crystal = run.add_crystal(CrystalQuality::White, [CrystalReward::Coins(3)]);
    assert!(run.open_crystal(crystal).is_none());
    assert_eq!(run.crystals.pending().len(), 1);
    assert_eq!(run.economy.coins(), 0);
    let price = run.sell_unit(units[0]);
    assert!(run.open_crystal(crystal).is_some());
    assert_eq!(run.economy.coins(), price + 3);
    assert!(run.open_crystal(crystal).is_none());
    assert_eq!(run.economy.coins(), price + 3);
}

#[test]
fn one_free_slot_admits_all_rewards_and_promotes_between_grants() {
    let catalog = crate::tests::fixtures();
    let [a, b] = [0, 1].map(|i| catalog.character_id(1, i));
    let mut run = RunState::with_card_pool(
        crate::Layout {
            field: 0,
            bench: 1,
            offers: 0,
        },
        crate::shop::CardPool::new(catalog),
    );
    let crystal = run.add_crystal(
        CrystalQuality::Gold,
        [a, b, a, a].map(CrystalReward::Character),
    );
    let pool = run.card_pool().unwrap();
    let before = [a, b].map(|id| pool.remaining(id));
    assert!(run.open_crystal(crystal).is_some());
    let kept = run.unit(run.board.bench()[0].unwrap().unit().unwrap());
    assert_eq!((kept.character, kept.stars), (a, 2));
    let overflow: Vec<_> = run
        .board
        .overflow()
        .iter()
        .flatten()
        .map(|entry| run.unit(entry.unit().unwrap()).character)
        .collect();
    assert_eq!(overflow, [b]);
    let pool = run.card_pool().unwrap();
    assert_eq!(
        [pool.remaining(a), pool.remaining(b)],
        [before[0] - 3, before[1] - 1]
    );
}

#[test]
fn crystals_can_wait_and_be_opened_individually() {
    let mut run = crate::tests::state();
    let first = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Coins(3)]);
    fn rewards<C>() -> [CrystalReward<C>; 4] {
        [
            CrystalReward::Equipment(9),
            CrystalReward::Equipment(9),
            CrystalReward::Character(crate::tests::character(0)),
            CrystalReward::Item(Consumable::Other(4)),
        ]
    }
    let second = run.add_crystal(CrystalQuality::Blue, rewards());
    run.set_coins(10);
    let mut branch = run.clone();
    assert_eq!(
        run.open_crystal(second).as_deref(),
        Some(rewards().as_slice())
    );
    assert!(
        run.items
            .consumables()
            .iter()
            .map(|item| item.kind)
            .eq([Consumable::Other(4)])
    );
    assert_eq!(run.items.equipment().len(), 2);
    assert_ne!(
        run.items.equipment()[0].instance_id,
        run.items.equipment()[1].instance_id
    );
    let third = run.add_crystal(CrystalQuality::Gold, []);
    assert_eq!(run.open_crystal(second), None);
    assert_eq!(
        run.crystals.pending().collect::<Vec<_>>(),
        [(first, CrystalQuality::Blue), (third, CrystalQuality::Gold)]
    );
    assert_eq!(run.economy.coins(), 10);
    assert_eq!(
        run.open_crystal(first).as_deref(),
        Some([CrystalReward::Coins(3)].as_slice())
    );
    assert_eq!(run.economy.coins(), 13);
    assert!(
        run.items
            .consumables()
            .iter()
            .map(|item| item.kind)
            .eq([Consumable::Other(4)])
    );
    assert_eq!(
        branch.open_crystal(second).as_deref(),
        Some(rewards().as_slice())
    );
}
