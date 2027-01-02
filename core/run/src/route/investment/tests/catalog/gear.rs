use super::*;

#[test]
fn shared_aha_equipment_returns_to_the_correct_inventory() {
    let (mut run, _) = selected(340401);
    let unit = run.board.front()[0].unwrap();
    let recruits: std::collections::HashSet<_> = run
        .units()
        .filter(|(id, _)| *id != unit)
        .map(|(_, u)| u.character)
        .collect();
    assert_eq!(recruits.len(), 3);
    let item = run.add_aha_equipment(35030104).unwrap();
    assert!(run.equip_aha_on_character(item, unit));
    assert!(!run.equip_aha_on_character(item, unit));
    assert!(run.items.aha_bag().is_empty());
    assert!(run.items.equipment()[0].worn_by(unit));
    run.items.return_to_bag(unit);
    assert!(run.items.equipment().is_empty());
    assert_eq!(run.items.aha_bag()[0].instance_id, item);
    let handle = run.effects.records().last().unwrap().handle;
    assert!(run.set_effect_active(handle, false));
    assert!(!run.equip_aha_on_character(item, unit));
    assert_eq!(run.items.aha_bag()[0].instance_id, item);
    assert!(run.set_effect_active(handle, true));
    let basic = run.add_aha_equipment(350201).unwrap();
    assert!(run.equip_aha_on_character(basic, unit));
    let normal = run.add_equipment(350204);
    assert!(run.equip_from_bag(normal, unit));
    run.sell_unit(unit);
    assert_eq!(run.items.equipment()[0].definition_id, 35030104);
    assert_eq!(run.items.aha_bag().len(), 1);
}

#[test]
fn equipment_grant_has_two_pieces() {
    let (run, _) = selected(204701);
    assert_eq!(run.items.equipment().len(), 2);
}

#[test]
fn temporary_recruits_and_gear_keep_their_sale_rules() {
    let baseline = catalog_state();
    for number in [304701, 304702] {
        let id = InvestmentId::from_id(number).unwrap();
        let plane = first_plane(id);
        let (mut run, _) = select_first(baseline.clone(), id);
        assert_eq!(
            run.board.bench().iter().flatten().count(),
            if plane == 1 { 2 } else { 3 }
        );
        run.grant_plane_items(2, &mut |_| 0);
        let basic = run.items.equipment()[0].instance_id;
        assert_eq!(run.equipment_sale_price(basic), Some(7));
        let unit = run.board.field()[0].unwrap();
        assert!(run.equip_from_bag(basic, unit));
        assert_eq!(run.sell_equipment(basic), None);
        let before = run.economy.coins();
        let price = baseline.sale_price(unit);
        assert_eq!(run.sell_unit(unit), price);
        assert_eq!(run.economy.coins(), before + price);
        assert_eq!(run.equipment_sale_price(basic), Some(7));
        for (definition, price) in [
            (350208, 7),
            (35030104, 14),
            (355100202, 14),
            (35040104, 28),
            (350701, 28),
        ] {
            let item = run.add_equipment(definition);
            let before = run.economy.coins();
            assert_eq!(run.equipment_sale_price(item), Some(price));
            assert_eq!(run.sell_equipment(item), Some(price));
            assert_eq!(run.economy.coins(), before + price);
            assert_eq!(run.sell_equipment(item), None);
        }
        for definition in [350601, 352101, 352201, 353001, 353101, 353201, 353301] {
            let item = run.add_equipment(definition);
            let before = run.economy.coins();
            assert_eq!(run.equipment_sale_price(item), None);
            assert_eq!(run.sell_equipment(item), None);
            assert_eq!(run.economy.coins(), before);
        }
        assert_eq!(run.population_limit(), baseline.population_limit());
    }
}

#[test]
fn privilege_card_restores_the_replaced_reward_type() {
    let (mut run, _) = selected(231701);
    assert_eq!(run.economy.coins(), 115);
    let card = crate::items::Consumable::PrivilegeCard;
    run.grant_consumable(card);
    let trash = run.add_equipment(352101);
    assert!(run.use_privilege_card(run.items.consumables()[0].id, trash));
    assert_eq!(run.economy.coins(), 130);
    run.remove_equipment(0);
    run.grant_equipment(352201);
    assert_eq!(run.economy.coins(), 478);
    run.grant_equipment(352201);
    assert_eq!(run.economy.coins(), 493);
}

#[test]
fn boss_settlement_grants_the_equipment_bundle() {
    let (mut run, _) = selected(303501);
    let boss = crate::route::CompletedNode::Boss(crate::route::NodeResult::Win);
    run.settle_node(boss, 0);
    run.settle_node(boss, 0);
    assert!(
        run.items
            .equipment()
            .iter()
            .map(|gear| gear.definition_id)
            .eq(crate::generated_run_catalog::BASIC_EQUIPMENT)
    );
}

#[test]
fn trash_bonus_is_exported_with_the_wearer() {
    let (mut run, route) = selected(131201);
    assert_eq!(
        (run.economy.coins(), run.items.equipment()[0].definition_id),
        (108, 352101)
    );
    let owner = run.board.field()[0].unwrap();
    assert!(run.equip_from_bag(run.items.equipment()[0].instance_id, owner));
    let mut game = crate::route::session::MatchSession::new(run, route).unwrap();
    let b = game.start_battle(|| 1).unwrap();
    let gear = game.battle_roster(b.id).unwrap().members[0].trash_bonuses();
    assert_eq!((gear.front_power, gear.speed, gear.lucky_damage), (3, 3, 3));
}

#[test]
fn dice_change_the_signed_gear_without_duplicating_inventory() {
    let (mut run, _) = selected(331501);
    let unit = run.board.field()[0].unwrap();
    let dice = run.items.equipment()[0];
    assert_eq!(dice.definition_id, 35040404);
    assert!(run.equip_from_bag(dice.instance_id, unit));
    run.items
        .roll_dice_gear(run.effects.modifiers().recommended_dice, |n| n - 1);
    let gear = run.battle_equipment(unit);
    assert_eq!((gear[1].definition_id, gear[2].definition_id), (24, 24));
    assert!(run.use_wrench(unit));
    assert_eq!(run.items.equipment().len(), 1);
}

#[test]
fn furnace_and_wrench_rewards_follow_their_replacement_rules() {
    for number in [130801, 231401] {
        let (mut run, _) = selected(number);
        use crate::items::{Consumable, CrystalReward};
        let gold = number == 231401;
        assert_eq!(run.items.furnace_uses(), u32::from(gold));
        assert_eq!(run.items.equipment().len(), 1 + usize::from(gold));
        let unit = run.board.field()[0].unwrap();
        assert!(run.equip_from_bag(run.items.equipment()[0].instance_id, unit));
        assert!(run.use_wrench(unit));
        assert_eq!(run.items.consumables()[0].kind, Consumable::PrecisionWrench);
        let rewards = run.grant_bundle(Box::new([CrystalReward::Item(Consumable::RemovalWrench)]));
        assert_eq!(&*rewards, &[CrystalReward::Coins(1)]);
        assert_eq!(
            (run.economy.coins(), run.items.removal_wrench_uses()),
            (101, 0)
        );
    }
}

#[test]
fn peppy_arrives_with_a_random_emblem() {
    let (run, _) = selected(350601);
    let pool = crate::generated_run_catalog::STAR_EMBLEMS;
    let peppy = &run.board.npcs()[1];
    assert_eq!(peppy.npc_id, 4);
    assert_eq!(peppy.equipment, [0, 1, 2].map(|i| Some(pool[i])));
    assert_eq!(run.economy.coins(), 108);
}

#[test]
fn npc_equipment_is_copied_to_the_bag() {
    let (run, _) = selected(330301);
    assert_eq!(run.items.equipment()[0].definition_id, 355100402);
}

#[test]
fn five_items_affect_the_wearer_when_equipped() {
    let (mut run, _) = selected(330701);
    let unit = run.board.field()[0].unwrap();
    assert_eq!(run.items.equipment().len(), 5);
    assert!(run.equip_from_bag(run.items.equipment()[0].instance_id, unit));
    assert_eq!(run.member_investment_bonuses(unit).unwrap().lucky_chance, 5);
}

#[test]
fn investment_crystal_preserves_its_quality() {
    let (run, _) = selected(302701);
    assert_eq!(
        run.crystals.next_investment(),
        Some(crate::items::InvestmentCrystal {
            quality: crate::items::CrystalQuality::Rainbow,
            orb_id: Some(121011)
        })
    );
}

#[test]
fn emblem_grants_a_member_and_the_matching_prismatic_item() {
    let baseline = catalog_state();
    for id in (0..CATALOG.len())
        .map(|i| InvestmentId(i as u16))
        .filter(|id| matches!(id.id(), 211501..=222201 | 311501..=322201))
    {
        let (run, _) = select_first(baseline.clone(), id);
        let emblem = run.items.equipment()[0];
        let existing = baseline.units().next().unwrap().0;
        let mut recruits = run.units().filter(|(unit, _)| *unit != existing);
        let (_, recruit) = recruits.next().unwrap();
        assert!(recruits.next().is_none());
        assert_eq!(recruit.stars, 1);
        let role = run.catalog().s2_role(recruit.character).unwrap();
        let members = crate::generated_run_catalog::star_emblem(emblem.definition_id)
            .unwrap()
            .members;
        assert!(members.contains(&role));
        if id.quality() == InvestmentQuality::Gold {
            assert_eq!(run.items.equipment().len(), 1);
            continue;
        }
        assert_eq!(run.items.equipment().len(), 2);
        let rewards = (
            emblem.definition_id,
            role,
            run.items.equipment()[1].definition_id,
        );
        match id.id() {
            311501 => assert_eq!(rewards, (355100102, 121002, 47030108)),
            311601 => assert_eq!(rewards, (355100202, 140502, 35030204)),
            311801 => assert_eq!(rewards, (355100402, 122502, 35030707)),
            312101 => assert_eq!(rewards, (355100802, 131002, 35030707)),
            312201 => assert_eq!(rewards, (355100902, 141202, 35030206)),
            312301 => assert_eq!(rewards, (355101002, 130702, 35030107)),
            312401 => assert_eq!(rewards, (355101202, 140402, 47030101)),
            321501 => assert_eq!(rewards, (355200402, 140502, 35030204)),
            321601 => assert_eq!(rewards, (355200502, 122502, 35030707)),
            322001 => assert_eq!(rewards, (355200902, 150502, 35030808)),
            322101 => assert_eq!(rewards, (355201002, 122202, 35030505)),
            322201 => assert_eq!(rewards, (355201102, 150302, 35030505)),
            _ => {}
        }
    }
}

#[test]
fn consumable_grant_keeps_the_bench_empty() {
    let (run, _) = selected(330101);
    assert_eq!(run.items.consumables().len(), 1);
    assert_eq!(
        run.items.consumables()[0].kind,
        crate::items::Consumable::PrivilegeCard
    );
    let mut held = run.board.bench().iter().flatten();
    assert!(
        matches!(held.next(), Some(crate::board::BenchOccupant::Box(b)) if b.kind == crate::items::EquipmentBoxKind::Basic)
    );
    assert!(held.next().is_none());
}

#[test]
fn diamond_stacks_follow_the_wearer_and_active_effect() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(330201).unwrap();
    let (mut run, _) = select_first(baseline.clone(), id);
    let unit = run.board.field()[0].unwrap();
    let bonus = |state: &RunState| {
        let b = state.member_investment_bonuses(unit).unwrap();
        (b.power, b.speed)
    };
    assert_eq!(run.population_limit(), baseline.population_limit() + 1);
    assert_eq!(bonus(&run), (0, 0));
    let diamond = run.items.equipment()[0];
    assert_eq!(diamond.definition_id, 350701);
    assert!(run.equip_from_bag(diamond.instance_id, unit));
    assert_eq!(bonus(&run), (30, 20));
    let [red, blue] = [350601, 350602].map(|id| run.add_equipment(id));
    assert!(run.combine_in_bag(red, blue));
    assert_eq!(run.population_limit(), baseline.population_limit() + 2);
    assert_eq!(bonus(&run), (30, 20));
    assert!(run.equip_from_bag(red, unit));
    assert_eq!(bonus(&run), (60, 40));
    let handle = run.effects.records().last().unwrap().handle;
    assert!(run.set_effect_active(handle, false));
    assert_eq!(bonus(&run), (0, 0));
    assert!(run.set_effect_active(handle, true));
    assert_eq!(bonus(&run), (60, 40));
    assert_eq!(run.items.equipment().len(), 2);
    run.items.return_to_bag(unit);
    assert_eq!(bonus(&run), (0, 0));
}
