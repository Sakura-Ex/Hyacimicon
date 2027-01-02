use super::*;

#[test]
fn ordinary_implant_uses_field_slot_and_returns_on_exit() {
    let (mut g, [one, ..]) = setup();
    let r = &mut g.session.run;
    for id in [11, 12, 13] {
        let gear = r.add_equipment(id);
        assert!(r.equip_from_bag(gear, one));
    }
    let a = r.add_equipment(352601);
    let b = r.add_equipment(352602);
    assert!(r.equip_from_bag(a, one));
    assert!(r.equip_from_bag(b, one));
    assert_eq!(r.items.equipped_implant(one).unwrap().instance_id, b);
    assert_eq!(r.battle_equipment(one).len(), 3);
    assert!(
        r.items
            .equipment()
            .iter()
            .any(|e| e.instance_id == a && e.location == crate::items::EquipmentLocation::Bag)
    );
    r.swap_positions(Position::Field(0), Position::Field(1))
        .unwrap();
    assert!(r.items.equipped_implant(one).is_some());
    r.swap_positions(Position::Field(1), Position::Bench(0))
        .unwrap();
    assert!(r.items.equipped_implant(one).is_none());
    assert!(!r.equip_from_bag(b, one));
    r.swap_positions(Position::Bench(0), Position::Field(1))
        .unwrap();
    assert!(r.equip_from_bag(b, one));
    let invalid = r.add_equipment(353201);
    assert!(!r.equip_from_bag(invalid, one));
    assert_eq!(r.items.equipped_implant(one).unwrap().instance_id, b);
}

#[test]
fn restored_locked_implant_ejects_ordinary_exactly_once() {
    let (mut g, [one, two, ..]) = setup();
    let ordinary = g.session.run.add_equipment(352601);
    assert!(g.session.run.equip_from_bag(ordinary, one));
    choose(&mut g, SpotlightMode::Boss, 100208, one);
    assert!(g.session.run.items.equipped_implant(one).is_none());
    assert!(!g.session.run.equip_from_bag(ordinary, one));
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert!(g.session.run.spotlight_implant(one).is_none());
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert!(g.session.run.spotlight_implant(one).is_some());
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100400, one);
    assert!(g.session.run.equip_from_bag(ordinary, one));
    let old = g.session.run.spotlights.history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(old), 100200, two);
    assert!(g.session.run.spotlight_implant(one).is_some());
    assert!(g.session.run.items.equipped_implant(one).is_none());
    assert_eq!(
        g.session
            .run
            .items
            .equipment()
            .iter()
            .filter(
                |e| e.instance_id == ordinary && e.location == crate::items::EquipmentLocation::Bag
            )
            .count(),
        1
    );
}

#[test]
fn implant_returns_on_sale_and_same_name_replacement() {
    let (mut g, [one, ..]) = setup();
    let r = &mut g.session.run;
    let character = r.unit(one).character;
    let item = r.add_equipment(352601);
    assert!(r.equip_from_bag(item, one));
    r.sell_unit(one);
    assert!(
        r.items
            .equipment()
            .iter()
            .any(|e| e.instance_id == item && e.location == crate::items::EquipmentLocation::Bag)
    );
    let other = crate::tests::place_unit(r, Position::Field(0), character, 1);
    assert!(r.items.equipped_implant(other).is_none());
    assert!(r.equip_from_bag(item, other));
}

#[test]
fn signed_loadout_keeps_three_items_and_separate_implant() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100400, one);
    for item in [11, 12, 13, 352601] {
        let instance = g.session.run.add_equipment(item);
        assert!(g.session.run.equip_from_bag(instance, one));
    }
    let roster = signed_roster(&mut g);
    let holder = &roster.members[0];
    assert_eq!(holder.equipment.len(), 3);
    assert_eq!(holder.implant.unwrap().definition_id, 352601);
    assert!(roster.members[1].implant.is_none());
}

#[test]
fn equipment_lights_use_only_holder_materials_and_follow_field_changes() {
    for (id, basic, pair, privilege) in [
        (100405, 350205, 35030505, 35040505),
        (100406, 350201, 47030101, 47040101),
        (100408, 350206, 35030606, 35040606),
    ] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        for (unit, item) in [(one, basic), (one, pair), (one, privilege), (two, basic)] {
            let instance = g.session.run.add_equipment(item);
            submit(&mut g, Action::Gear(GearAction::Equip { instance, unit }));
        }
        let member = bonus(&g, one);
        let team = g.session.run.investment_bonuses();
        assert_eq!(member.hp, if id == 100405 { 115 } else { 0 });
        assert_eq!(member.speed, if id == 100406 { 80 } else { 0 });
        assert_eq!(
            team.damage_reduction.percent(),
            if id == 100408 { 45. } else { 0. }
        );
        assert_eq!(bonus(&g, two), MemberBonuses::ZERO);
        let mut fork = g.clone();
        submit(
            &mut fork,
            Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
        );
        assert_eq!(
            fork.session
                .run
                .investment_bonuses()
                .damage_reduction
                .percent(),
            0.
        );
        let b = start(&mut g);
        assert_eq!(b.investment.damage_reduction, team.damage_reduction);
        let roster = g.session().battle_roster(b.id).unwrap();
        assert_eq!(roster.members[0].investment, member);
    }
}

#[test]
fn collectors_count_deployed_materials_without_consuming_a_gear_slot() {
    use crate::spotlight::SpotlightImplant::*;
    let (mut g, [one, two, _, _, five]) = setup();
    for (unit, item) in [
        (one, 350202),
        (one, 47030202),
        (one, 35040203),
        (two, 47040303),
        (five, 350203),
    ] {
        let instance = g.session.run.add_equipment(item);
        submit(&mut g, Action::Gear(GearAction::Equip { instance, unit }));
    }
    choose(&mut g, SpotlightMode::Boss, 100208, one);
    assert_eq!(g.session.run.spotlight_implant(one), Some(StarBlade));
    assert_eq!(g.session.run.battle_equipment(one).len(), 3);
    let b = bonus(&g, one);
    assert_eq!(
        (b.front_power, b.back_power, b.original_damage_bonus),
        (100, 0, 15)
    );
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100209, one);
    assert_eq!(g.session.run.spotlight_implant(one), Some(OrbitalCannon));
    assert_eq!(
        (bonus(&g, one).front_power, bonus(&g, one).back_power),
        (0, 100)
    );
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(4), Position::Bench(0))),
    );
    assert_eq!(bonus(&g, one).back_power, 90);
    let h = g.session.run.spotlights.history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(h), 100300, two);
    assert_eq!(g.session.run.spotlight_implant(one), Some(StarBlade));
    assert_eq!(g.session.run.spotlight_implant(two), Some(SkillTicket));
    let roster = signed_roster(&mut g);
    assert_eq!(roster.members[0].investment.front_power, 100);
    assert_eq!(roster.members[0].equipment.len(), 3);
}

#[test]
fn invitation_grants_one_matching_emblem() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100202, one);
    let gear = g.session.run.items.equipment();
    assert_eq!(gear.len(), 1);
    assert_eq!(gear[0].definition_id, 355100502);
    assert_eq!(gear[0].location, crate::items::EquipmentLocation::Bag);
}

#[test]
fn nano_reuses_one_upgrade_on_restart_without_changing_inventory() {
    let (mut g, [one, ..]) = setup();
    for item in [35030104, 35030107] {
        let instance = g.session.run.add_equipment(item);
        submit(
            &mut g,
            Action::Gear(GearAction::Equip {
                instance,
                unit: one,
            }),
        );
    }
    choose(&mut g, SpotlightMode::Boss, 100201, one);
    let mut mixed = g.clone();
    mixed
        .session
        .route
        .grant_investment(
            &mut mixed.session.run,
            InvestmentId::from_id(332001).unwrap(),
            |_| 0,
        )
        .unwrap();
    let instance = mixed.session.run.add_equipment(35030203);
    submit(
        &mut mixed,
        Action::Gear(GearAction::Equip {
            instance,
            unit: one,
        }),
    );
    let id = start(&mut mixed).id;
    let roster = mixed.session.battle_roster(id).unwrap();
    let gear = &roster.members[0].equipment;
    assert_eq!(gear.len(), 3);
    assert_eq!(
        gear.iter()
            .filter(|e| crate::generated_run_catalog::is_privilege(e.definition_id))
            .count(),
        2
    );

    let original = g.session.run.items.equipment().to_vec();
    let roster = signed_roster(&mut g);
    let gear = &roster.members[0].equipment;
    assert_eq!(gear.len(), 2);
    assert_eq!(
        gear.iter()
            .zip(&original)
            .filter(|(a, b)| a.definition_id == b.definition_id + 10000)
            .count(),
        1
    );
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    assert_eq!(
        g.session().battle_roster(retry.id).unwrap().members[0].equipment,
        *gear
    );
    assert_eq!(g.session.run.items.equipment(), original);
}

#[test]
fn suit_replaces_worn_gear_follows_character_and_vanishes_on_reselection() {
    let (mut g, [_, two, ..]) = setup();
    let r = &mut g.session.run;
    let other = r.insert_unit(Unit {
        character: r.unit(two).character,
        stars: 1,
    });
    r.set_position(Position::Bench(0), Some(other)).unwrap();
    let gear = r.add_equipment(35030104);
    let spare = r.add_equipment(35030107);
    assert!(r.equip_from_bag(gear, two));
    assert!(r.equip_from_bag(spare, other));
    choose(&mut g, SpotlightMode::Boss, 100203, two);
    let r = &mut g.session.run;
    assert_eq!(
        r.suit_equipment(two).unwrap().as_slice(),
        r.battle_equipment(two)
    );
    assert!(!r.equip_from_bag(gear, two));
    assert_eq!(r.items.equipment().len(), 2);
    r.swap_positions(Position::Field(1), Position::Bench(0))
        .unwrap();
    assert!(r.suit_equipment(two).is_none());
    assert_eq!(r.battle_equipment(other).len(), 3);
    assert!(
        r.items
            .equipment()
            .iter()
            .all(|e| e.location == crate::items::EquipmentLocation::Bag)
    );
    let handle = r.spotlights.history()[0].handle;
    g.session.route.index = 12;
    choose(&mut g, SpotlightMode::Reselect(handle), 100004, other);
    let r = &mut g.session.run;
    assert!(r.battle_equipment(other).is_empty());
    assert_eq!(r.items.equipment().len(), 2);
    assert!(r.equip_from_bag(spare, other));
}
