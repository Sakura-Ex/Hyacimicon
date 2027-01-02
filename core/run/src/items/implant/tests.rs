use crate::{
    Layout, Position, RunState,
    board::{CharacterCatalog, CharacterSpec},
};

#[test]
fn train_implant_tracks_the_last_source_of_membership() {
    use crate::items::{Consumable, EquipmentLocation};
    let mut run = crate::simulation::s2_fixture();
    let id = run.catalog().s2_trait(100502).unwrap();
    let character = run.catalog().s2_character(120302).unwrap();
    let unit = crate::tests::place_unit(&mut run, Position::Field(0), character, 1);
    let badge = run.add_equipment(355100502);
    let implant = run.add_equipment(353206);
    assert!(!run.equip_from_bag(implant, unit));
    assert!(run.equip_from_bag(badge, unit));
    assert!(run.equip_from_bag(implant, unit));

    let mut other = run.clone();
    other.add_extra_trait(character, id);
    assert_eq!(
        other.items.equipped_implant(unit).unwrap().instance_id,
        implant
    );
    other.remove_extra_trait(character, id);
    assert!(other.items.equipped_implant(unit).is_none());

    run.grant_consumable(Consumable::PrecisionWrench);
    assert!(run.use_wrench(unit));
    assert!(run.items.equipped_implant(unit).is_none());
    assert!(
        run.items
            .equipment()
            .iter()
            .any(|piece| piece.instance_id == implant && piece.location == EquipmentLocation::Bag)
    );
    assert!(!run.equip_from_bag(implant, unit));
    assert!(run.equip_from_bag(badge, unit));
    assert!(run.equip_from_bag(implant, unit));
    let other_piece = run.add_equipment(355200502);
    assert!(run.equip_from_bag(other_piece, unit));
    let slot = run
        .items
        .equipment()
        .iter()
        .position(|p| p.instance_id == other_piece)
        .unwrap();
    run.set_equipment_location(slot, EquipmentLocation::Bag);
    assert_eq!(
        run.items.equipped_implant(unit).unwrap().instance_id,
        implant
    );
}

#[test]
fn pam_uses_one_implant_without_displacing_gear() {
    let mut catalog = CharacterCatalog::new([
        vec![],
        vec![],
        vec![],
        vec![],
        vec![CharacterSpec { max_stars: 3 }],
    ]);
    catalog.bind_s2_roles(&[604202]).unwrap();
    let character = catalog.character_id(5, 0);
    let mut run = RunState::empty(
        Layout {
            offers: 1,
            field: 5,
            bench: 1,
        },
        catalog.into(),
    );
    let id = crate::tests::place_unit(&mut run, Position::Field(4), character, 1);
    for gear in [35030104, 35030107, 35030203] {
        let g = run.add_equipment(gear);
        assert!(run.equip_from_bag(g, id));
    }
    let power = run.add_equipment(353201);
    let privilege = run.add_equipment(353202);
    assert!(run.equip_from_bag(power, id));
    assert_eq!(run.pam_trailblaze_power(), 10);
    assert!(run.equip_from_bag(privilege, id));
    assert_eq!(run.pam_trailblaze_power(), 0);
    let gear = run.battle_equipment(id);
    assert_eq!(
        gear.iter().map(|p| p.definition_id).collect::<Vec<_>>(),
        [35040104, 35030107, 35030203]
    );
    run.swap_positions(Position::Field(4), Position::Bench(0))
        .unwrap();
    assert_eq!(run.battle_equipment(id)[0].definition_id, 35030104);
    assert!(run.items.equipped_implant(id).is_none());
}
