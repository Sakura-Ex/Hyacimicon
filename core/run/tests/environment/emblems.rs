use super::{contract::GUARD, *};
use run_core::{Consumable, CrystalReward, EquipmentLocation, ReforgeTarget, TraitId, TraitKind};

pub(super) const STYLE: u32 = 355200102;
pub(super) const FACTION: u32 = 355100502;

pub(super) fn setup() -> (StandardOpening, EnvironmentInputs, [TraitId; 3]) {
    let (mut op, mut inputs) = contract::setup(true);
    let catalog = std::sync::Arc::get_mut(&mut op.catalog).unwrap();
    let style = catalog
        .define_s2_trait(200102, TraitKind::Style, [2])
        .unwrap();
    let faction = catalog
        .define_s2_trait(100502, TraitKind::Faction, [2])
        .unwrap();
    let guard = catalog
        .define_s2_trait(201102, TraitKind::Style, [2])
        .unwrap();
    for (role, traits) in [
        (100402, vec![faction]),
        (111202, vec![style]),
        (120802, vec![guard]),
        (130402, vec![style, guard]),
        (150302, vec![guard]),
    ] {
        catalog.set_innate_traits(catalog.s2_character(role).unwrap(), traits);
    }
    inputs.equipment = EquipmentCatalog::new(
        EquipmentCatalog::S2_DIAMOND_RECIPES,
        ReforgePool::new(
            (350201..=350208).collect(),
            vec![],
            vec![],
            vec![GUARD, STYLE, FACTION],
            [350601, 350602],
        ),
        Default::default(),
    )
    .into();
    let ids = [guard, style, faction];
    (op, inputs, ids)
}

pub(super) fn choose(
    portal: u32,
    start: &StandardOpening,
    input: &EnvironmentInputs,
) -> MatchSession {
    let mut options = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
    let (run, route) = options.choose(action(0, 0), start, input, |_| 0).unwrap();
    MatchSession::new(run, route).unwrap()
}

#[test]
fn wrong_s2_members_preserve_the_choice_and_do_not_deal() {
    let (mut op, input, [guard, _, faction]) = setup();
    let catalog = std::sync::Arc::get_mut(&mut op.catalog).unwrap();
    let ch = catalog.character_id(1, 0);
    catalog.set_innate_traits(ch, [guard, faction]);
    let mut choice = EnvironmentSelection::new(91, 2, [118, 101, 102]).unwrap();
    let before = *choice.options().unwrap();
    assert_eq!(
        choice
            .choose(action(0, 0), &op, &input, |_| unreachable!())
            .unwrap_err(),
        EnvironmentError::InvalidEmblemBinding(GUARD)
    );
    assert_eq!(choice.options(), Some(&before));
    std::sync::Arc::get_mut(&mut op.catalog)
        .unwrap()
        .set_innate_traits(ch, [faction]);
    choice.choose(action(0, 0), &op, &input, |_| 0).unwrap();
}

#[test]
fn contract_counts_both_the_wearer_and_the_recruit_only_while_fielded() {
    let (op, input, [guard, ..]) = setup();
    let first = input.contract.unwrap().boss_recruits[0];
    let mut game = choose(118, &op, &input);
    let run = game.preparation().unwrap();
    assert_eq!(run.trait_status(guard).members, 0);
    assert!(run.equip_from_bag(run.equipment()[0].instance_id, run.field()[0].unwrap()));
    assert_eq!(run.trait_status(guard).members, 1);
    while game.route().current().id != "1-9" {
        advance(&mut game);
    }
    let run = game.preparation().unwrap();
    let slot = run
        .bench()
        .iter()
        .position(|entry| {
            entry
                .and_then(BenchOccupant::unit)
                .is_some_and(|id| run.unit(id).character == first)
        })
        .unwrap();
    assert_eq!(run.trait_status(guard).members, 1);
    run.swap_positions(Position::Bench(slot), Position::Field(2))
        .unwrap();
    assert_eq!(run.trait_status(guard).active_threshold, 2);
    run.remove_equipment(0);
    assert_eq!(run.trait_status(guard).members, 1);
    assert_eq!(run.trait_status(guard).active_threshold, 0);
}

#[test]
fn same_name_swap_promotion_and_sale_follow_only_the_worn_instance() {
    let (op, input, [guard, ..]) = setup();
    let mut game = choose(118, &op, &input);
    let run = game.preparation().unwrap();
    let survivor = run.field()[2].unwrap();
    let character = run.unit(survivor).character;
    let grant_copy = |run: &mut RunState| {
        let drop = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Character(character)]);
        run.open_crystal(drop).unwrap();
    };
    grant_copy(run);
    let twin = run.bench()[1].unwrap().unit().unwrap();
    assert!(run.equip_from_bag(run.equipment()[0].instance_id, twin));
    assert_eq!(run.trait_status(guard).members, 0);
    game.reposition(Position::Field(2), Position::Bench(1))
        .unwrap();
    assert_eq!(game.run().trait_status(guard).members, 1);
    game.reposition(Position::Field(2), Position::Bench(1))
        .unwrap();
    let run = game.preparation().unwrap();
    assert_eq!(run.trait_status(guard).members, 0);
    assert_eq!(run.drain_trait_changes().count(), 0);
    grant_copy(run);
    assert_eq!(run.unit(survivor).stars, 2);
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: survivor,
            slot: 0
        }
    );
    assert_eq!(run.trait_status(guard).members, 1);
    run.sell_unit(survivor);
    assert_eq!(run.trait_status(guard).members, 0);
    assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
    grant_copy(run);
    game.reposition(Position::Field(2), Position::Bench(1))
        .unwrap();
    assert_eq!(game.run().trait_status(guard).members, 0);
}

#[test]
fn contract_binding_survives_wrenches_and_rechecks_the_reforged_definition() {
    let (start, input, [id, style, _]) = setup();
    let mut game = choose(118, &start, &input);
    let run = game.preparation().unwrap();
    let wearer = run.field()[0].unwrap();
    let item = run.equipment()[0].instance_id;
    let drop = run.add_crystal(
        CrystalQuality::Blue,
        [
            Consumable::RemovalWrench,
            Consumable::PrecisionWrench,
            Consumable::Furnace,
        ]
        .map(CrystalReward::Item),
    );
    run.open_crystal(drop).unwrap();
    let precision = run.consumables()[0].id;
    assert_eq!(run.emblem_trait(GUARD), Some(id));
    for action in 0..3 {
        assert!(run.equip_from_bag(item, wearer));
        assert_eq!(run.trait_status(id).members, 1);
        match action {
            0 => assert!(run.use_removal_wrench(wearer)),
            1 => {
                assert!(!run.use_removal_wrench(wearer));
                assert_eq!(run.trait_status(id).members, 1);
                assert!(run.use_precision_wrench(precision, wearer));
            }
            _ => assert!(run.use_furnace(ReforgeTarget::Character(wearer), |_| 0)),
        }
        assert_eq!(run.trait_status(id).members, 0);
    }
    assert_eq!(run.equipment()[0].definition_id, STYLE);
    assert!(run.equip_from_bag(item, wearer));
    assert_eq!(run.trait_status(id).members, 0);
    assert_eq!(run.trait_status(style).members, 2);
}

#[test]
fn diamond_recipe_and_other_trait_sources_contribute_one_member_in_total() {
    let (start, input, [_, style, _]) = setup();
    let mut game = choose(132, &start, &input);
    let run = game.preparation().unwrap();
    let unit = run.field()[0].unwrap();
    let character = run.unit(unit).character;
    assert!(run.equip_from_bag(run.equipment()[0].instance_id, unit));
    assert_eq!(run.trait_status(style).members, 1);
    let basic = run.add_equipment(350201);
    assert!(run.equip_from_bag(basic, unit));
    assert_eq!(run.equipment()[0].definition_id, STYLE);
    assert_eq!(run.trait_status(style).members, 2);
    assert_eq!(run.drain_trait_changes().count(), 1);
    run.add_extra_trait(character, style);
    assert_eq!(run.trait_status(style).members, 2);
    run.remove_extra_trait(character, style);
    assert_eq!(run.trait_status(style).members, 2);
    assert!(run.drain_trait_changes().all(|change| change.id != style));
    run.set_equipment_location(0, EquipmentLocation::Bag);
    assert_eq!(run.trait_status(style).members, 1);
}

#[test]
fn star_emblems_reject_invalid_wearers_before_moving_or_consuming_items() {
    let (op, input, [guard, style, _]) = setup();
    let mut game = choose(118, &op, &input);
    let run = game.preparation().unwrap();
    let unit = run.field()[0].unwrap();
    let other = run.field()[1].unwrap();
    let item = run.equipment()[0].instance_id;
    assert!(run.equip_from_bag(item, unit));
    let duplicate = run.add_equipment(GUARD);
    let own = run.add_equipment(STYLE);
    let diamond = run.add_equipment(350602);
    let basic = run.add_equipment(350201);
    assert!(run.equip_from_bag(diamond, other));
    let before = run.equipment().to_vec();
    run.set_equipment_location(1, EquipmentLocation::Equipped { unit, slot: 1 });
    assert!(!run.equip_from_bag(duplicate, unit));
    assert!(!run.equip_from_bag(own, other));
    assert!(!run.equip_from_bag(basic, other));
    assert_eq!(run.equipment(), before);
    assert_eq!(run.trait_status(style).members, 1);
    assert!(run.equip_from_bag(duplicate, other));
    assert_eq!(run.trait_status(guard).members, 2);
    run.sell_unit(unit);
    assert!(!run.equip_from_bag(item, unit));
    assert_eq!(run.trait_status(guard).members, 1);
    assert!(
        run.equipment()
            .iter()
            .any(|e| e.instance_id == item && e.location == EquipmentLocation::Bag)
    );
}

#[test]
fn promotion_returns_a_duplicate_emblem_and_keeps_the_next_item_in_slot_order() {
    let (op, input, [guard, ..]) = setup();
    let mut game = choose(118, &op, &input);
    let run = game.preparation().unwrap();
    let first = run.field()[0].unwrap();
    let character = run.unit(first).character;
    let recruit = |run: &mut RunState| {
        let drop = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Character(character)]);
        run.open_crystal(drop).unwrap();
    };
    recruit(run);
    let second = run.bench()[1].unwrap().unit().unwrap();
    let duplicate = run.add_equipment(GUARD);
    let extra = run.add_equipment(350201);
    assert!(run.equip_from_bag(run.equipment()[0].instance_id, first));
    assert!(run.equip_from_bag(duplicate, second));
    assert!(run.equip_from_bag(extra, second));
    recruit(run);
    assert_eq!(run.unit(first).stars, 2);
    assert_eq!(run.trait_status(guard).members, 1);
    assert_eq!(run.equipment()[1].location, EquipmentLocation::Bag);
    assert_eq!(
        run.equipment()[2].location,
        EquipmentLocation::Equipped {
            unit: first,
            slot: 1
        }
    );
}

#[test]
fn buying_the_last_two_copies_rechecks_emblems_like_a_normal_merge() {
    for bench in [3, 2, 1] {
        let (mut start, input, [guard, ..]) = setup();
        start.layout.bench = bench;
        let mut game = choose(118, &start, &input);
        let run = game.preparation().unwrap();
        let keep = run.field()[0].unwrap();
        let character = run.unit(keep).character;
        assert!(run.equip_from_bag(run.equipment()[0].instance_id, keep));
        let basic = run.add_equipment(350201);
        assert!(run.equip_from_bag(basic, keep));
        run.add_extra_trait(character, guard);
        if bench > 1 {
            let other = run.insert_unit(run_core::Unit {
                character,
                stars: 1,
            });
            run.set_position(Position::Bench(1), Some(other)).unwrap();
        }
        run.set_offer(0, Some(character));
        run.set_offer(1, Some(character));
        run.set_coins(2);
        assert_eq!(run.buy_shop_offer(0), Ok(keep));
        assert_eq!(run.unit(keep).stars, 2);
        assert_eq!(run.trait_status(guard).members, 1);
        assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
        assert_eq!(
            run.equipment()[1].location,
            EquipmentLocation::Equipped {
                unit: keep,
                slot: 0
            }
        );
    }
}

#[test]
fn a_third_star_releases_the_emblem_for_a_lower_star_copy() {
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[121302, 141402]).unwrap();
    let character = catalog.character_id(5, 0);
    let style = catalog
        .define_s2_trait(200102, TraitKind::Style, [1])
        .unwrap();
    let [a, b, c] = [(); 3].map(|_| catalog.define_trait(TraitKind::Style, [1]));
    let mut run = RunState::empty(opening().layout, catalog.into())
        .with_equipment_catalog(setup().1.equipment);
    let keep = run.insert_unit(run_core::Unit {
        character,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(keep)).unwrap();
    let (_, back) = run.twin_dragons().unwrap();
    assert!(run.enable_imbibitor(character, [style, a, b, c]));
    let emblem = run.add_equipment(STYLE);
    assert!(run.equip_from_bag(emblem, keep));
    assert!(run.choose_imbibitor_trait(style));
    assert_eq!(run.trait_status(style).members, 1);
    assert!(run.choose_imbibitor_trait(a));
    assert_eq!(run.trait_status(style).members, 1);
    let drop = run.add_crystal(
        CrystalQuality::Blue,
        vec![CrystalReward::Character(character); 8],
    );
    run.open_crystal(drop).unwrap();
    assert_eq!(run.unit(keep).stars, 3);
    assert_eq!(run.unit(back).stars, 3);
    assert!(run.imbibitor_traits().contains(&style));
    assert_eq!(run.trait_status(style).members, 1);
    assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
    let twin = run.insert_unit(run_core::Unit {
        character,
        stars: 1,
    });
    run.set_position(Position::Bench(1), Some(twin)).unwrap();
    assert!(run.equip_from_bag(emblem, twin));
    run.swap_positions(Position::Field(0), Position::Bench(1))
        .unwrap();
    assert_eq!(run.imbibitor_traits(), [a]);
    assert_eq!(run.trait_status(style).members, 1);
}

#[test]
fn full_bench_purchase_preserves_slots_without_a_conflict() {
    let (mut start, input, _) = setup();
    start.layout.bench = 1;
    let mut game = choose(118, &start, &input);
    let run = game.preparation().unwrap();
    let keep = run.field()[0].unwrap();
    let character = run.unit(keep).character;
    let location = EquipmentLocation::Equipped {
        unit: keep,
        slot: 2,
    };
    run.set_equipment_location(0, location);
    run.set_offer(0, Some(character));
    run.set_offer(1, Some(character));
    run.set_coins(1);
    assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::InsufficientCoins));
    assert_eq!(run.unit(keep).stars, 1);
    assert_eq!(run.equipment()[0].location, location);
    run.set_coins(2);
    assert_eq!(run.buy_shop_offer(0), Ok(keep));
    assert_eq!(run.equipment()[0].location, location);
}
