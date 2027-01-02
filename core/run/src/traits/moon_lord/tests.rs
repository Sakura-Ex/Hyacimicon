mod ascension;
mod miracles;
mod rewards;

use super::*;
use crate::{
    Layout,
    Position::*,
    Unit,
    board::{CharacterCatalog, CharacterSpec},
    items::{Consumable, EquipmentCatalog, ProjectorKind, ReforgePool},
    shop::{AhaProduct, CardPool, PurchaseError, ShopOffer},
    traits::TraitKind,
};

fn setup() -> (RunState, MoonLordRules) {
    setup_with_miracles(0)
}

fn setup_with_miracles(chance: u8) -> (RunState, MoonLordRules) {
    let mut catalog =
        CharacterCatalog::new([8, 1, 1, 2, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    catalog.set_innate_traits(aha, [elation]);
    for i in 0..8 {
        catalog.set_innate_traits(
            catalog.character_id(1, i),
            [if i < 4 { elation } else { moon }],
        );
    }
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.miracle_chance = chance;
    rules.enhanced_props = Some(AhaShopWeights {
        furnace: 1,
        ..Default::default()
    });
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 5,
            field: 10,
            bench: 1,
        },
        CardPool::new(catalog.into()),
    );
    assert!(run.set_shop_progress(10, 0));
    run.set_coins(100);
    assert!(run.enable_moon_lord(rules));
    (run, rules)
}

fn reach_five(run: &mut RunState, aha: CharacterId) -> UnitId {
    let body = crate::tests::place_unit(run, Field(0), aha, 1);
    for _ in 0..4 {
        run.grant_reward_character(aha);
    }
    assert_eq!(run.character_cost(aha), 5);
    body
}

fn miracle(run: &RunState) -> crate::shop::Miracle {
    let Some(ShopOffer::Aha(AhaProduct::Miracle(m))) = run.shop.offer(4) else {
        panic!("expected a miracle");
    };
    m
}

fn fight(run: &mut RunState) {
    run.settle_shop_effects(crate::route::CompletedNode::Battle(
        crate::route::NodeResult::Win,
    ));
}
