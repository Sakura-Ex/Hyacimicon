use super::*;
use crate::{
    CardPool, CharacterCatalog, CharacterSpec, CompletedNode, Health, Layout, NodeResult,
    Position::*,
    TraitKind, Unit,
    route::{FinishNodeError, RouteProgress},
    session::MatchSession,
};
use TrailblazeProduct::*;

fn setup(n: usize) -> (RunState, TraitId) {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 11],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let id = catalog.define_trait(TraitKind::Faction, TIERS);
    for i in 0..10 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 0,
            field: 10,
            bench: 1,
        },
        CardPool::new(catalog.into()),
    );
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    assert!(run.set_shop_progress(10, 0));
    for i in 0..n {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    (run, id)
}

fn offer(
    required_tier: usize,
    price: u32,
    stock: u32,
    product: TrailblazeProduct,
) -> TrailblazeOffer {
    TrailblazeOffer {
        required_tier,
        price,
        stock,
        product,
    }
}

#[test]
fn only_battles_pay_power_at_the_current_threshold() {
    for (n, expected) in [
        (1, 0),
        (2, 20),
        (3, 20),
        (4, 45),
        (6, 75),
        (8, 125),
        (10, 225),
    ] {
        let (mut run, id) = setup(n);
        assert!(run.enable_trailblaze_shop(id, []));
        run.preview_node(CompletedNode::Battle(NodeResult::Win), 0);
        run.settle_node(CompletedNode::TeaBreak, 0);
        run.settle_node(CompletedNode::Supply, 0);
        assert_eq!(run.trailblaze_shop().unwrap().power(), 0);
        run.settle_node(CompletedNode::Battle(NodeResult::Loss), 0);
        assert_eq!(run.trailblaze_shop().unwrap().power(), expected);
        run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
        assert_eq!(run.trailblaze_shop().unwrap().power(), 2 * expected);
    }
}

#[test]
fn reward_battle_pays_once_after_retry() {
    let (mut run, id) = setup(4);
    assert!(run.enable_trailblaze_shop(id, []));
    assert!(run.open_trailblaze_shop());
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let old = game.start_battle(|| 1).unwrap();
    assert!(!game.run().trailblaze_shop().unwrap().is_open());
    let last = game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(old.id, NodeResult::Win, 100.0, &mut vec![], |_| 0),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(game.run().trailblaze_shop().unwrap().power(), 0);
    game.finish_battle(last.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().trailblaze_shop().unwrap().power(), 45);
    assert_eq!(
        game.finish_battle(last.id, NodeResult::Win, 100.0, &mut vec![], |_| 0),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(game.run().trailblaze_shop().unwrap().power(), 45);
}

#[test]
fn stock_and_balance_survive_closing_and_losing_the_trait() {
    let (mut run, id) = setup(2);
    let product = Item(Consumable::EmployeeProjector);
    assert!(!run.enable_trailblaze_shop(id, [offer(4, 100, 1, Attachment(115))]));
    assert!(run.enable_trailblaze_shop(id, [offer(2, 30, 2, product), offer(2, 1, 1, Power(60))]));
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    let gold = run.coins();
    assert!(!run.buy_trailblaze_offer(1));
    assert!(run.open_trailblaze_shop());
    assert!(!run.buy_trailblaze_offer(0));
    assert!(!run.buy_trailblaze_offer(2));
    assert_eq!(run.employee_projector_uses(), 0);
    assert!(run.buy_trailblaze_offer(1));
    assert!(!run.buy_trailblaze_offer(1));
    assert!(run.buy_trailblaze_offer(0));
    run.close_trailblaze_shop();
    assert!(!run.buy_trailblaze_offer(0));
    assert!(run.open_trailblaze_shop());
    run.swap_positions(Field(1), Bench(0)).unwrap();
    assert!(!run.open_trailblaze_shop());
    assert!(!run.buy_trailblaze_offer(0));
    run.swap_positions(Field(1), Bench(0)).unwrap();
    assert!(!run.enable_trailblaze_shop(id, []));
    assert!(run.open_trailblaze_shop());
    let shop = run.trailblaze_shop().unwrap();
    assert_eq!((shop.power(), shop.spent()), (49, 31));
    assert_eq!(
        shop.offers().collect::<Vec<_>>(),
        [(0, &offer(2, 30, 1, product))]
    );
    assert!(run.buy_trailblaze_offer(0));
    assert!(!run.buy_trailblaze_offer(0));
    assert_eq!(run.employee_projector_uses(), 2);
    assert_eq!(run.coins(), gold);
    assert_eq!(run.trailblaze_shop().unwrap().offers().count(), 0);
}

#[test]
fn changing_tiers_gates_mods_and_keeps_upgrade_history() {
    let (mut run, id) = setup(6);
    assert!(run.enable_trailblaze_shop(
        id,
        [
            offer(6, 100, 1, Attachment(115)),
            offer(4, 30, 1, StatBonus(404)),
            offer(2, 10, 1, TrainUpgrade(201))
        ]
    ));
    for _ in 0..2 {
        run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    }
    assert!(run.open_trailblaze_shop());
    run.swap_positions(Field(5), Bench(0)).unwrap();
    assert!(!run.buy_trailblaze_offer(0));
    assert_eq!(run.trailblaze_shop().unwrap().offers().count(), 2);
    assert!(run.equipment().is_empty());
    assert!(run.buy_trailblaze_offer(1));
    assert!(run.buy_trailblaze_offer(2));
    let extra = run.catalog().character_id(1, 10);
    let unit = run.insert_unit(Unit {
        character: extra,
        stars: 1,
    });
    run.set_position(Field(5), Some(unit)).unwrap();
    run.add_extra_trait(extra, id);
    run.remove_extra_trait(extra, id);
    assert!(!run.buy_trailblaze_offer(0));
    run.add_extra_trait(extra, id);
    assert!(run.buy_trailblaze_offer(0));
    assert_eq!(run.equipment()[0].definition_id, 115);
    let shop = run.trailblaze_shop().unwrap();
    assert_eq!(shop.upgrades(), [StatBonus(404), TrainUpgrade(201)]);
    assert_eq!((shop.power(), shop.spent()), (10, 140));
}

#[test]
fn character_purchase_reserves_copies_and_promotes_through_overflow() {
    let (mut run, id) = setup(4);
    let ch = run.catalog().character_id(1, 0);
    let original = run.field()[0].unwrap();
    let before = run.card_pool().unwrap().remaining(ch);
    assert!(run.enable_trailblaze_shop(id, [offer(2, 15, 2, Character(ch))]));
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert!(run.open_trailblaze_shop());
    assert!(run.buy_trailblaze_offer(0));
    assert!(run.bench()[0].is_some());
    assert!(run.buy_trailblaze_offer(0));
    assert_eq!(run.unit(original).stars, 2);
    assert!(!run.has_overflow_occupants());
    assert_eq!(run.card_pool().unwrap().remaining(ch), before - 2);
    assert_eq!(run.trailblaze_shop().unwrap().spent(), 30);
}

#[test]
fn full_bench_without_a_merge_keeps_the_purchase_in_overflow() {
    let (mut run, id) = setup(4);
    let character = run.catalog().character_id(1, 7);
    assert!(run.enable_trailblaze_shop(id, [offer(2, 15, 2, Character(character))]));
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert!(run.open_trailblaze_shop());
    assert!(run.buy_trailblaze_offer(0));
    assert!(run.buy_trailblaze_offer(0));
    let unit = run.overflow()[0].unwrap().unit().unwrap();
    assert_eq!(run.unit(unit).character, character);
    assert_eq!(run.unit(unit).stars, 1);
    assert_eq!(run.trailblaze_shop().unwrap().power(), 15);
    assert_eq!(run.trailblaze_shop().unwrap().offers().count(), 0);
}
