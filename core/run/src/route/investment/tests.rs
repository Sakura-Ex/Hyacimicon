mod battle;
mod catalog;
mod economy;
mod equipment;
mod selection;

use super::*;
use crate::{
    route::{
        NodeKind, SupplyOption,
        session::{GearAction, Offer},
    },
    tests::state,
};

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

fn investment_run() -> RunState {
    use crate::{
        Health, Layout,
        items::{EquipmentCatalog, ReforgePool},
        shop::CardPool,
        traits::{ChimeraKind::Exclusive, TraitKind::Faction},
    };
    let roles = crate::generated_run_catalog::ROLES_BY_COST;
    let mut catalog = crate::tests::catalog(roles.map(<[u32]>::len), 4);
    let definitions = std::sync::Arc::get_mut(&mut catalog).unwrap();
    definitions.bind_s2_roles(&roles.concat()).unwrap();
    definitions
        .define_s2_trait(100402, crate::traits::TraitKind::Faction, [1, 4, 5])
        .unwrap();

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
                .define_s2_trait(id, crate::traits::TraitKind::Style, tiers)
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
