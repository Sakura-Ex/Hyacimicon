use crate::*;
use crate::{
    board::{CharacterCatalog, CharacterSpec},
    items::{Equipment, EquipmentLocation},
    route::{health::OrdinaryTimedNodeHpRule, session},
    shop::{CardPool, PurchaseError},
    traits::{TraitKind, TraitStatus},
};

pub(super) fn catalog(counts: [usize; 5], cap: u8) -> std::sync::Arc<CharacterCatalog> {
    CharacterCatalog::new(counts.map(|count| vec![CharacterSpec { max_stars: cap }; count])).into()
}
pub(super) fn fixtures() -> std::sync::Arc<CharacterCatalog> {
    static CATALOG: std::sync::LazyLock<std::sync::Arc<CharacterCatalog>> =
        std::sync::LazyLock::new(|| catalog([56, 1, 1, 0, 0], 3));
    CATALOG.clone()
}
pub(super) fn character(ordinal: usize) -> CharacterId {
    fixtures().character_id(1, ordinal)
}

pub(super) fn place_equipment(
    run: &mut RunState,
    definition: u32,
    location: EquipmentLocation,
) -> u32 {
    let index = run.items.equipment().len();
    let id = run.add_equipment(definition);
    run.set_equipment_location(index, location);
    id
}

/// 插入存活实例后放到目标格，保留签发的编号供后续换位、装备或出售。
pub(super) fn place_unit(
    run: &mut RunState,
    pos: Position,
    character: CharacterId,
    stars: u8,
) -> UnitId {
    let unit = run.insert_unit(Unit { character, stars });
    run.set_position(pos, Some(unit)).unwrap();
    unit
}

pub(super) fn field_role(run: &mut RunState, slot: usize, role: u32, stars: u8) -> UnitId {
    let character = run.catalog().s2_character(role).unwrap();
    place_unit(run, Position::Field(slot), character, stars)
}

pub(super) fn battle_state() -> RunState {
    let mut run = state();
    place_front(&mut run);
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    run
}

pub(super) fn place_front(run: &mut RunState) {
    let character = run.catalog().character_id(2, 0);
    place_unit(run, Position::Field(0), character, 1);
}

pub(super) fn state() -> RunState {
    RunState::empty(
        Layout {
            offers: 3,
            field: 1,
            bench: 2,
        },
        fixtures(),
    )
}

#[test]
fn hp_rounds_at_decimal_boundaries_without_rounding_progress_first() {
    let rule = OrdinaryTimedNodeHpRule {
        base_loss: 5,
        progress_loss_coefficient: 125,
    };
    for (progress, expected) in [(97.19, 4), (97.2, 4), (97.2_f64.next_up(), 3), (97.21, 3)] {
        assert_eq!(rule.losses(progress), (5, expected));
    }
    for coefficient in [0, 10, 15, 20, 125] {
        let rule = OrdinaryTimedNodeHpRule {
            progress_loss_coefficient: coefficient,
            ..rule
        };
        for basis_points in 0..=10000 {
            let expected = ((10000 - basis_points) * coefficient + 5000) / 10000;
            assert_eq!(rule.losses(f64::from(basis_points) / 100.0).1, expected);
        }
    }
}

#[test]
fn scalar_values_are_independent() {
    let mut run = state();
    run.set_coins(12);
    run.set_health(Health {
        current: 75,
        maximum: 100,
    });
    run.set_shop_progress(4, 3);
    assert_eq!(run.economy.coins(), 12);
    assert_eq!(
        run.health(),
        Health {
            current: 75,
            maximum: 100
        }
    );
    assert_eq!((run.economy.level(), run.economy.experience()), (4, 3));
}

#[test]
fn swapping_positions_preserves_instances_and_equipment() {
    let mut run = state();
    let unit = Unit {
        character: character(42),
        stars: 1,
    };
    let first = run.insert_unit(unit);
    let second = run.insert_unit(Unit { stars: 2, ..unit });
    run.set_position(Position::Bench(0), Some(first)).unwrap();
    run.set_position(Position::Bench(1), Some(second)).unwrap();
    let location = EquipmentLocation::Equipped {
        unit: second,
        slot: 0,
    };
    place_equipment(&mut run, 13, location);
    let item = run.items.equipment()[0];
    run.swap_positions(Position::Field(0), Position::Bench(1))
        .unwrap();
    assert_eq!(
        run.board.bench(),
        &[Some(crate::board::BenchOccupant::Unit(first)), None]
    );
    assert_eq!(run.board.field(), &[Some(second)]);
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(
        run.board.bench(),
        &[Some(crate::board::BenchOccupant::Unit(second)), None]
    );
    assert_eq!(run.board.field(), &[Some(first)]);
    assert_eq!(run.unit(first), &unit);
    assert_eq!(run.unit(second), &Unit { stars: 2, ..unit });
    assert_eq!(run.items.equipment(), &[item]);
    run.set_equipment_location(0, EquipmentLocation::Bag);
    run.set_position(Position::Bench(0), None).unwrap();
    assert_eq!(run.remove_unit(second), Unit { stars: 2, ..unit });
    assert_eq!(
        run.remove_equipment(0),
        Equipment {
            location: EquipmentLocation::Bag,
            ..item
        }
    );
}

#[test]
fn shop_prices_by_cost_and_stars() {
    for (base_cost, expected) in [
        (1, [1, 3, 9, 27]),
        (2, [2, 5, 17, 51]),
        (3, [3, 8, 26, 78]),
        (4, [4, 11, 35, 105]),
        (5, [5, 14, 44, 132]),
        (7, [7, 20, 62, 186]),
    ] {
        for (stars, price) in (1..=4).zip(expected) {
            let unit = Unit {
                character: character(7),
                stars,
            };
            assert_eq!(
                unit.purchase_price(crate::board::CharacterCost::new(base_cost).unwrap()),
                u32::from(base_cost) * [1, 3, 9, 27][usize::from(stars - 1)]
            );
            assert_eq!(
                unit.sale_price(crate::board::CharacterCost::new(base_cost).unwrap()),
                price
            );
        }
    }
}

#[test]
fn four_star_sale_returns_all_copies_and_credits_configured_gold() {
    let pool = CardPool::new(catalog([0, 0, 0, 0, 1], 4));
    let character = pool.character_id(5, 0);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 1,
            bench: 1,
            offers: 1,
        },
        pool,
    );
    let id = crate::tests::place_unit(&mut run, Position::Bench(0), character, 4);
    run.set_coins(3);
    assert_eq!(run.sale_price(id), 132);
    assert_eq!(run.sell_unit(id), 132);
    assert_eq!(run.economy.coins(), 135);
    assert_eq!(run.card_pool().unwrap().remaining(character), 9);
    assert_eq!(run.sell_unit(id), 0);
}

#[test]
fn sale_clears_only_the_sold_instance_and_appends_gear_in_slot_order() {
    for position in [Position::Bench(0), Position::Field(0)] {
        let mut run = state();
        let unit = Unit {
            character: run.catalog().character_id(3, 0),
            stars: 2,
        };
        let sold = run.insert_unit(unit);
        let other = run.insert_unit(Unit { stars: 1, ..unit });
        run.set_position(position, Some(sold)).unwrap();
        run.set_position(Position::Bench(1), Some(other)).unwrap();
        run.set_coins(7);
        let worn = |unit, slot| EquipmentLocation::Equipped { unit, slot };
        for (id, location) in [
            (4, worn(sold, 2)),
            (5, worn(other, 0)),
            (2, EquipmentLocation::Bag),
            (3, worn(sold, 0)),
        ] {
            place_equipment(&mut run, id, location);
        }
        assert_eq!(run.sell_unit(sold), 8);
        assert_eq!(run.economy.coins(), 15);
        assert_eq!(run.board.field(), &[None]);
        assert_eq!(
            run.board.bench(),
            &[None, Some(crate::board::BenchOccupant::Unit(other))]
        );
        assert_eq!(
            run.units().map(|(id, u)| (id, u.stars)).collect::<Vec<_>>(),
            [(other, 1)]
        );
        assert_eq!(
            run.items
                .equipment()
                .iter()
                .map(|e| (e.definition_id, e.location))
                .collect::<Vec<_>>(),
            [
                (5, worn(other, 0)),
                (2, EquipmentLocation::Bag),
                (3, EquipmentLocation::Bag),
                (4, EquipmentLocation::Bag)
            ]
        );
        run.set_offer(0, Some(unit.character));
        let bought = run.buy_shop_offer(0).unwrap();
        assert_eq!(
            run.board.bench(),
            &[
                Some(crate::board::BenchOccupant::Unit(bought)),
                Some(crate::board::BenchOccupant::Unit(other))
            ]
        );
        assert_eq!(run.economy.coins(), 12);
    }
}

#[test]
fn pool_conserves_stock_through_refresh_promotion_and_sale() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let faction = catalog.define_trait(TraitKind::Faction, [1]);
    let id = catalog.character_id(1, 0);
    catalog.set_innate_traits(id, [faction]);
    let pool = CardPool::new(catalog.into());
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 2,
            field: 1,
            bench: 3,
        },
        pool,
    );
    let verify = |run: &RunState| {
        let reserved = run
            .shop
            .offers()
            .iter()
            .filter(|&&card| card == Some(id))
            .count() as u32;
        let owned: u32 = run.units().map(|(_, u)| u.copies()).sum();
        assert_eq!(
            run.card_pool().unwrap().remaining(id) + reserved + owned,
            30
        );
    };
    // 两个二星，两个一星；备战席已满。买一张即可连升三星。
    for (pos, stars) in [
        (Position::Field(0), 2),
        (Position::Bench(0), 2),
        (Position::Bench(1), 1),
        (Position::Bench(2), 1),
    ] {
        crate::tests::place_unit(&mut run, pos, id, stars);
    }
    verify(&run);
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offers(), &[Some(id), Some(id)]);
    assert_eq!(run.card_pool().unwrap().remaining(id), 20);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    verify(&run);
    run.set_coins(1);
    let upgraded = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(upgraded).stars, 3);
    verify(&run);
    assert_eq!(run.shop.offers(), &[None, Some(id)]);
    run.refresh_shop(|_| unreachable!("all copies excluded"));
    assert_eq!(run.shop.offers(), &[None, None]);
    verify(&run);
    assert_eq!(run.board.field()[0], Some(upgraded));
    assert_eq!(
        run.traits.status(faction),
        TraitStatus {
            members: 1,
            active_threshold: 1
        }
    );
    assert_eq!(run.sell_unit(upgraded), 9);
    assert_eq!(
        run.traits.status(faction),
        TraitStatus {
            members: 0,
            active_threshold: 0
        }
    );
    assert_eq!(run.card_pool().unwrap().remaining(id), 30);
    verify(&run);
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offers(), &[Some(id), Some(id)]);
    assert_eq!(run.card_pool().unwrap().remaining(id), 28);
    verify(&run);
}

#[test]
fn pool_keeps_both_paid_cards_reserved_on_full_bench_purchase() {
    let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3));
    let id = pool.character_id(1, 0);
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 2,
            field: 0,
            bench: 1,
        },
        pool,
    );
    run.refresh_shop(|_| 0);
    run.set_coins(3);
    let first = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.card_pool().unwrap().remaining(id), 28);
    run.refresh_shop(|_| 0);
    let second = run.buy_shop_offer(1).unwrap();
    assert_eq!(first, second);
    assert_eq!(run.shop.offers(), &[None, None]);
    assert_eq!(run.card_pool().unwrap().remaining(id), 27);
    run.sell_unit(second);
    assert_eq!(run.card_pool().unwrap().remaining(id), 30);
}

#[test]
fn two_runs_share_definitions_and_trade_from_separate_pools() {
    let catalog: std::sync::Arc<_> = CharacterCatalog::new([
        vec![],
        vec![
            CharacterSpec { max_stars: 3 },
            CharacterSpec { max_stars: 4 },
        ],
        vec![],
        vec![],
        vec![],
    ])
    .into();
    let id = catalog.character_id(2, 1);
    let layout = Layout {
        offers: 3,
        field: 1,
        bench: 3,
    };
    let mut run = RunState::with_card_pool(layout, CardPool::new(catalog.clone()));
    let other = RunState::with_card_pool(layout, CardPool::new(catalog.clone()));
    assert!(std::ptr::eq(run.catalog(), other.catalog()));
    assert_eq!(run.catalog().get(id).max_stars, 4);
    run.set_coins(6);
    for slot in 0..3 {
        run.set_offer(slot, Some(id));
    }
    run.buy_shop_offer(0).unwrap();
    assert_eq!(run.economy.coins(), 4);
    run.buy_shop_offer(1).unwrap();
    let upgraded = run.buy_shop_offer(2).unwrap();
    assert_eq!(
        run.unit(upgraded),
        &Unit {
            character: id,
            stars: 2
        }
    );
    assert_eq!(run.card_pool().unwrap().remaining(id), 22);
    assert_eq!(other.card_pool().unwrap().remaining(id), 25);
    assert_eq!(run.sale_price(upgraded), 5);
    assert_eq!(run.sell_unit(upgraded), 5);
    assert_eq!(run.economy.coins(), 5);
    assert_eq!(run.card_pool().unwrap().remaining(id), 25);
}

fn field_silver_wolf(stars: u8) -> RunState {
    let mut catalog =
        CharacterCatalog::new([0, 0, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[150602]).unwrap();
    let character = catalog.character_id(3, 0);
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
    );
    crate::tests::place_unit(&mut run, Position::Field(0), character, stars);
    run
}

#[test]
fn console_enemy_effects_use_the_actual_node_and_active_star_tier() {
    use crate::route::session::{MatchSession, SilverWolfEffects};
    let mut run = field_silver_wolf(3);
    for id in [353303, 353405, 353503] {
        run.choose_silver_wolf_console(id).unwrap();
    }
    let mut game = MatchSession::new(run, route::RouteProgress::default()).unwrap();
    let start = game.start_battle(|| 42).unwrap();
    let effects = game.battle_input(start.id).unwrap().silver_wolf;
    assert_eq!(
        effects,
        SilverWolfEffects {
            weakening_percent: 16,
            trotter_percent: 15
        }
    );
    let retry = game.restart_battle().unwrap();
    assert_eq!(game.battle_input(retry.id).unwrap().silver_wolf, effects);
    let mut other = field_silver_wolf(3);
    for id in [353303, 353405, 353505] {
        other.choose_silver_wolf_console(id).unwrap();
    }
    assert_eq!(
        SilverWolfEffects::at(&other, route::ROUTE[2]).trotter_percent,
        30
    );
    for node in [route::ROUTE[4], route::ROUTE[8]] {
        assert_eq!(
            SilverWolfEffects::at(&other, node),
            SilverWolfEffects::default()
        );
    }
    other
        .swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(
        SilverWolfEffects::at(&other, route::ROUTE[2]),
        SilverWolfEffects::default()
    );
}

#[test]
fn silver_wolf_only_first_tier_weakening_stops_after_two_nodes() {
    let mut run = field_silver_wolf(2);
    run.choose_silver_wolf_console(353303).unwrap();
    run.choose_silver_wolf_console(353403).unwrap();
    for node in [2, 3, 5, 6, 8, 9] {
        run.settle_console(route::ROUTE[node + 1..].iter().copied(), &mut |_| 0);
    }
    let values: Vec<_> = route::ROUTE
        .iter()
        .map(|&node| {
            let value = session::SilverWolfEffects::at(&run, node).weakening_percent;
            assert_eq!(value, run.silver_wolf_weakening(node.id));
            value
        })
        .filter(|v| *v > 0)
        .collect();
    assert_eq!(values, [8, 12, 8, 12, 12]);
}
