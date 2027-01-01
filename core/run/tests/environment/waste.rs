//! 4.8 变宝为废。显式控制首次判定和稀有产物两次抽取。
use super::*;
use run_core::{
    items::{EquipmentCatalog, EquipmentLocation, ReforgePool},
    route::InvestmentId,
};

fn waste_inputs() -> EnvironmentInputs {
    EnvironmentInputs {
        enemy_affixes: Some(Box::new([1001, 4019])),
        equipment: EquipmentCatalog::s2(
            ReforgePool::new(
                vec![350201],
                vec![47030101],
                vec![],
                vec![],
                [350601, 350602],
            ),
            Default::default(),
        )
        .into(),
        ..Default::default()
    }
}

fn setup(keep: bool, rare: usize) -> MatchSession {
    let input = waste_inputs();
    let mut draws = vec![(2, usize::from(keep))];
    if !keep {
        draws.push((1000, rare));
    }
    let mut draws = draws.into_iter();
    let mut selection = EnvironmentSelection::new(91, 2, [120, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(action(0, 0), &opening(), &input, |n| {
            if let Some((bound, roll)) = draws.next() {
                assert_eq!(n, bound);
                roll
            } else {
                0
            }
        })
        .unwrap();
    assert!(draws.next().is_none());
    MatchSession::new(run, route).unwrap()
}

fn combine(run: &mut RunState) -> u32 {
    let [a, b] = [350201; 2].map(|id| run.add_equipment(id));
    assert!(run.combine_in_bag(b, a));
    run.items()
        .equipment()
        .iter()
        .find(|e| e.instance_id == b)
        .unwrap()
        .definition_id
}

#[test]
fn aha_dedicated_craft_leaves_the_ordinary_equipment_roll_pending() {
    let mut opening = opening();
    let catalog = std::sync::Arc::get_mut(&mut opening.catalog).unwrap();
    let elation = catalog.define_trait(run_core::traits::TraitKind::Style, [3, 5, 6, 8]);
    for (ch, _) in opening.lineup {
        catalog.set_innate_traits(ch, [elation]);
    }
    let mut selection = EnvironmentSelection::new(91, 2, [120, 101, 102]).unwrap();
    let (mut run, _) = selection
        .choose(action(0, 0), &opening, &waste_inputs(), |_| 0)
        .unwrap();
    assert!(run.enable_aha(elation, |_| 0));
    let material = run.add_aha_equipment(350201).unwrap();
    assert!(run.equip_aha(material));
    assert_eq!(run.traits().aha_slots()[0].unwrap().definition_id, 47030101);
    assert!(run.craft_waste_pending());
    assert_eq!(combine(&mut run), 352201);
    assert!(!run.craft_waste_pending());
}

#[test]
fn only_the_first_valid_advanced_recipe_spends_the_chance_even_if_unchanged() {
    for (keep, rare, expected) in [(true, 0, 47030101), (false, 1, 352101), (false, 0, 352201)] {
        let mut game = setup(keep, rare);
        let run = game.preparation().unwrap();
        let [left, right] = [350601, 350602].map(|id| run.add_equipment(id));
        assert!(!run.combine_in_bag(left, left));
        assert!(run.combine_in_bag(left, right));
        let [a, b] = [350201, 350601].map(|id| run.add_equipment(id));
        assert!(run.combine_in_bag(a, b));
        run.add_equipment(47030101);
        assert!(run.craft_waste_pending());
        let before = run.economy().coins();
        assert_eq!(combine(run), expected);
        assert!(!run.craft_waste_pending());
        assert_eq!(combine(run), 47030101);
        assert_eq!(
            run.economy().coins() - before,
            if expected == 352201 { 15 } else { 0 }
        );
    }
}

#[test]
fn wearing_uses_the_actual_product_for_slot_conflicts_and_shares_the_bag_roll() {
    let mut game = setup(false, 999);
    let run = game.preparation().unwrap();
    let unit = run.board().field()[0].unwrap();
    let [other, incoming, worn] = [35030308, 350204, 350204].map(|id| run.add_equipment(id));
    for item in [other, worn, incoming] {
        assert!(run.equip_from_bag(item, unit));
    }
    let piece = run
        .items()
        .equipment()
        .iter()
        .find(|e| e.instance_id == worn)
        .unwrap();
    assert_eq!(piece.definition_id, 352101);
    assert_eq!(
        piece.location,
        EquipmentLocation::Equipped { unit, slot: 1 }
    );
    assert!(!run.craft_waste_pending());
    assert_eq!(combine(run), 47030101);
}

#[test]
fn promotion_crafts_spend_the_same_roll_and_pay_gold_once() {
    let mut game = setup(false, 0);
    let run = game.preparation().unwrap();
    let main = run.board().field()[0].unwrap();
    let ch = run.unit(main).character;
    run.set_offer(0, Some(ch));
    let copy = run.buy_shop_offer(0).unwrap();
    for unit in [main, copy] {
        let piece = run.add_equipment(350201);
        assert!(run.equip_from_bag(piece, unit));
    }
    assert!(run.craft_waste_pending());
    let before = run.economy().coins();
    run.set_offer(0, Some(ch));
    let upgraded = run.buy_shop_offer(0).unwrap();
    assert_eq!(run.unit(upgraded).stars, 2);
    assert_eq!(run.economy().coins(), before - 1 + 15);
    assert!(
        run.items()
            .equipment()
            .iter()
            .any(|e| e.definition_id == 352201
                && e.location
                    == EquipmentLocation::Equipped {
                        unit: upgraded,
                        slot: 0
                    })
    );
    assert!(!run.craft_waste_pending());
    assert_eq!(combine(run), 47030101);
}

#[test]
fn plane_entry_renews_one_chance_and_the_third_golden_bag_pays_the_bonus() {
    let mut game = setup(false, 0);
    for plane in 1..=3 {
        while game.route().plane() < plane || game.route().stage() != RouteStage::NodeEntered {
            advance(&mut game);
        }
        let run = game.preparation().unwrap();
        assert!(run.craft_waste_pending());
        let before = run.economy().coins();
        assert_eq!(combine(run), 352201);
        assert_eq!(
            run.economy().coins() - before,
            if plane == 3 { 348 } else { 15 }
        );
        assert_eq!(combine(run), 47030101);
    }
}

#[test]
fn disabling_the_affix_invalidates_the_pending_roll() {
    let mut game = setup(false, 0);
    advance(&mut game);
    advance(&mut game);
    assert!(game.run().craft_waste_pending());
    let choices = [260601, 200101, 100101].map(|id| InvestmentId::from_id(id).unwrap());
    game.take_investment(choices, 0, |_| 0).unwrap();
    let run = game.preparation().unwrap();
    assert!(!run.craft_waste_pending());
    assert_eq!(combine(run), 47030101);
}

#[test]
fn lucky_token_takes_precedence_and_leaves_the_first_advanced_roll_pending() {
    let mut game = setup(false, 0);
    while game.route().plane() < 2 || game.route().stage() != RouteStage::InvestmentChoice {
        advance(&mut game);
    }
    let choices = [231601, 200201, 260601].map(|id| InvestmentId::from_id(id).unwrap());
    game.take_investment(choices, 0, |_| 0).unwrap();
    let run = game.preparation().unwrap();
    let before = run.economy().coins();
    let [a, b] = [350201; 2].map(|id| run.add_equipment(id));
    assert!(run.combine_in_bag(a, b));
    assert!(
        run.items()
            .equipment()
            .iter()
            .all(|e| ![a, b].contains(&e.instance_id))
    );
    assert_eq!(run.items().lucky_tokens(), 1);
    assert!(run.craft_waste_pending());
    assert_eq!(run.economy().coins(), before);
}
