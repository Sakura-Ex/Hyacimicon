use super::*;
use crate::{
    CardPool, CharacterCatalog, CharacterSpec, EquipmentLocation, Layout, MoonLordRules,
    Position::*, TraitKind, Unit, UnitId,
};

pub(super) fn ascended() -> RunState {
    let mut catalog =
        CharacterCatalog::new([0, 0, 1, 2, 3].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let aha = catalog.character_id(4, 0);
    let elation = catalog
        .define_s2_trait(200702, TraitKind::Style, [3, 5, 6, 8])
        .unwrap();
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    catalog.set_innate_traits(aha, [elation]);
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.elation_required = 1;
    rules.miracle_chance = 100;
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 2,
            offers: 5,
        },
        CardPool::new(catalog.into()),
    );
    assert!(run.enable_moon_lord(rules));
    run.set_coins(30);
    run.grant_reward_character(aha);
    run.swap_positions(Bench(0), Field(0)).unwrap();
    for _ in 0..4 {
        run.grant_reward_character(aha);
    }
    assert_eq!(run.character_cost(aha), 7);
    run
}

pub(super) fn place(run: &mut RunState, cost: u8, ordinal: usize, stars: u8) -> UnitId {
    let character = run.catalog().character_id(cost, ordinal);
    let id = run.insert_unit(Unit { character, stars });
    let pos = run.board.reward_position();
    run.set_position(pos, Some(id)).unwrap();
    id
}

#[test]
fn elation_emblem_counts_the_fielded_wearer_and_returns_when_the_wearer_becomes_aha() {
    let gear = crate::EquipmentCatalog::new(
        [],
        crate::ReforgePool::new(vec![], vec![], vec![], vec![355200702], [51, 52]),
        Default::default(),
    );
    let mut run = ascended().with_equipment_catalog(gear.into());
    assert!(run.set_shop_progress(2, 0));
    let five = place(&mut run, 5, 0, 2);
    let emblem = run.add_equipment(355200702);
    assert!(run.equip_from_bag(emblem, five));
    assert_eq!(run.moon_lord_progress().unwrap().elation_stars, 1);
    run.swap_positions(Bench(0), Field(1)).unwrap();
    assert_eq!(run.moon_lord_progress().unwrap().elation_stars, 3);
    run.swap_positions(Bench(0), Field(1)).unwrap();
    buy(&mut run, 463);
    assert_eq!(run.unit(five).character, run.catalog().character_id(4, 0));
    assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
    assert_eq!(run.moon_lord_progress().unwrap().elation_stars, 1);
}

#[test]
fn mechanical_descent_preserves_the_leftmost_fives_stars_and_equipment() {
    let mut run = ascended();
    let aha = run.catalog().character_id(4, 0);
    run.grant_reward_box(EquipmentBoxKind::Basic);
    let first = place(&mut run, 5, 0, 2);
    let five = run.unit(first).character;
    let later = place(&mut run, 5, 1, 1);
    let item = run.add_equipment(11);
    assert!(run.equip_from_bag(item, first));
    buy(&mut run, 463);
    assert_eq!(run.coins(), 29);
    assert_eq!(run.board.unit_at(Bench(1)), Some(first));
    assert_eq!(
        *run.unit(first),
        Unit {
            character: aha,
            stars: 2
        }
    );
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: first,
            slot: 0
        }
    );
    assert_eq!(run.character_cost(run.unit(later).character), 5);
    assert_eq!(run.card_pool().unwrap().remaining(five), 9);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 6);
}

#[test]
fn mixed_recipe_returns_each_inputs_copies_and_preserves_gear_in_position_order() {
    let mut run = ascended();
    let aha = run.catalog().character_id(4, 0);
    let keep = place(&mut run, 5, 0, 1);
    let skipped = place(&mut run, 3, 0, 1);
    let four = place(&mut run, 4, 1, 1);
    let three = place(&mut run, 3, 0, 2);
    let later = place(&mut run, 5, 1, 1);
    let old = [keep, four, three].map(|id| run.unit(id).character);
    for (owner, definition) in [(three, 33), (keep, 11), (four, 22)] {
        let item = run.add_equipment(definition);
        assert!(run.equip_from_bag(item, owner));
    }
    buy(&mut run, 464);
    assert_eq!(run.coins(), 30);
    assert_eq!(
        *run.unit(keep),
        Unit {
            character: aha,
            stars: 2
        }
    );
    assert_eq!(run.board.unit_at(Bench(0)), Some(keep));
    assert_eq!(run.board.unit_at(Bench(1)), Some(skipped));
    assert_eq!(run.board.unit_at(Overflow(2)), Some(later));
    assert!(!run.has_unit(three) && !run.has_unit(four));
    assert_eq!(run.equipment().len(), 3);
    for item in run.equipment() {
        assert_eq!(
            item.location,
            EquipmentLocation::Equipped {
                unit: keep,
                slot: item.definition_id as usize / 11 - 1
            }
        );
    }
    let pool = run.card_pool().unwrap();
    assert_eq!(old.map(|ch| pool.remaining(ch)), [9, 10, 17]);
    assert_eq!(pool.remaining(aha), 6);
}

#[test]
fn complete_recipe_with_leftmost_start_wins() {
    for two_first in [true, false] {
        let mut run = ascended();
        let aha = run.catalog().character_id(4, 0);
        let left = place(&mut run, 5, 0, if two_first { 2 } else { 1 });
        let right = place(&mut run, 5, 1, if two_first { 1 } else { 2 });
        let b = place(&mut run, 5, 2, 1);
        let c = place(&mut run, 5, 0, 1);
        buy(&mut run, 465);
        assert_eq!(
            *run.unit(left),
            Unit {
                character: aha,
                stars: 2
            }
        );
        assert_eq!(run.unit(right).stars, if two_first { 1 } else { 2 });
        assert_eq!(run.has_unit(b), two_first);
        assert_eq!(run.has_unit(c), two_first);
        assert_eq!(run.card_pool().unwrap().remaining(aha), 6);
    }
}

#[test]
fn new_two_star_completes_a_fielded_three_star() {
    let mut run = ascended();
    let body = run.field()[0].unwrap();
    let aha = run.unit(body).character;
    for _ in 0..5 {
        run.grant_reward_character(aha);
    }
    assert_eq!(run.unit(body).stars, 2);
    place(&mut run, 5, 0, 1);
    place(&mut run, 5, 1, 2);
    buy(&mut run, 465);
    assert_eq!(run.unit(body).stars, 3);
    assert_eq!(run.units().count(), 2);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 1);
    assert_eq!(run.card_pool().unwrap().drawable(aha), 0);
    run.sell_unit(body);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
}

#[test]
fn graduation_from_a_real_offer_overflows_and_accounts_for_nine_copies() {
    let mut run = ascended();
    let aha = run.catalog().character_id(4, 0);
    run.grant_reward_box(EquipmentBoxKind::Basic);
    run.grant_reward_box(EquipmentBoxKind::Basic);
    assert!(run.set_shop_progress(10, 0));
    run.settle_shop_effects(crate::CompletedNode::Battle(crate::NodeResult::Win));
    run.refresh_shop(|n| n - 1);
    assert_eq!(run.offers()[..4], [Some(aha); 4]);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 5);
    run.set_coins(29);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCoins)
    );
    run.set_coins(30);
    let result = run.buy_aha_offer(|_| unreachable!()).unwrap();
    assert!(matches!(result,AhaProduct::Miracle(m) if m.id()==466));
    assert_eq!(run.coins(), 0);
    let id = run.board.unit_at(Overflow(0)).unwrap();
    assert_eq!(
        *run.unit(id),
        Unit {
            character: aha,
            stars: 3
        }
    );
    assert_eq!(run.card_pool().unwrap().drawable(aha), 0);
    run.sell_unit(id);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 5);
    run.refresh_shop(|_| 0);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
}

#[test]
fn missing_material_keeps_the_entire_transaction_unchanged() {
    let mut run = ascended();
    let three = place(&mut run, 3, 0, 2);
    let four = place(&mut run, 4, 1, 1);
    for id in [463, 464, 465] {
        let product = offer(&mut run, id);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
        assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
        assert_eq!(run.coins(), 30);
        assert_eq!(run.board.unit_at(Bench(0)), Some(three));
        assert_eq!(run.board.unit_at(Bench(1)), Some(four));
    }
}

#[test]
fn seven_cost_aha_can_match_a_pair_but_has_no_projector_or_same_cost_pool() {
    let mut run = ascended();
    let aha = run.catalog().character_id(4, 0);
    run.grant_reward_character(aha);
    let copy = run.board.unit_at(Bench(0)).unwrap();
    run.set_health(Health {
        current: 20,
        maximum: 25,
    });
    for id in [410, 445] {
        offer(&mut run, id);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
    }
    assert_eq!(run.coins(), 30);
    assert_eq!(run.health().current, 20);
    place(&mut run, 5, 0, 1);
    buy(&mut run, 445);
    assert_eq!(run.board.unit_at(Bench(0)), Some(copy));
    assert_eq!(run.projector_uses(ProjectorKind::Perfect), 1);
    offer(&mut run, 404);
    run.buy_aha_offer(|_| 0).unwrap();
    assert_eq!(run.offers()[..2], [Some(aha); 2]);
}
