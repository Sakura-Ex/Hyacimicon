use super::*;

#[test]
fn recruitment_books_keep_candidates_and_field_promotions_preserve_instances() {
    use crate::{Layout, Position, Unit};
    let mut run = RunState::empty(
        Layout {
            field: 4,
            bench: 5,
            offers: 3,
        },
        crate::tests::catalog([2, 2, 5, 5, 5], 3),
    );
    let id = run.insert_unit(Unit {
        character: run.catalog().character_id(1, 0),
        stars: 2,
    });
    run.set_position(Position::Field(0), Some(id)).unwrap();
    pick(&mut run, 2, [103101, 102401, 100101]);
    let pos = Position::Bench(0);
    let offers = run.view_hiring(pos, |_| 0).unwrap();
    assert_eq!(run.view_hiring(pos, |_| panic!()), Some(offers));
    assert!(run.open_equipment_box(pos, 0).is_none());
    assert_eq!(run.hire_character(pos, 2), Some(offers[2]));
    pick(&mut run, 10, [102701, 102501, 100102]);
    assert_eq!(run.board.front()[0], Some(id));
    assert_eq!(
        (
            run.character_cost(run.unit(id).character),
            run.unit(id).stars
        ),
        (2, 2)
    );
}

#[test]
fn dice_follow_the_wearer_and_never_enter_the_bag_as_loot() {
    use crate::{
        items::{EquipmentCatalog, ReforgePool},
        tests::place_front,
    };
    let mut run = state().with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![1], vec![8, 9], vec![12, 35040404], vec![], [10, 11]),
            [(35030404, 35040404)].into(),
        )
        .into(),
    );
    place_front(&mut run);
    let unit = run.board.field()[0].unwrap();
    pick(&mut run, 2, [130301, 100101, 100201]);
    let dice = run.items.equipment()[0].instance_id;
    let item = run.add_equipment(1);
    assert!(run.equip_from_bag(dice, unit));
    assert!(!run.equip_from_bag(item, unit));
    let gear = run.battle_equipment(unit);
    assert_eq!(gear.len(), 3);
    assert_eq!(gear[1].definition_id, 8);
    assert_eq!(gear, run.battle_equipment(unit));
    run.items
        .roll_dice_gear(run.effects.modifiers().recommended_dice, |n| n - 1);
    assert_eq!(run.battle_equipment(unit)[1].definition_id, 9);
    run.grant_consumable(crate::items::Consumable::PrivilegeCard);
    assert!(run.use_privilege_card(run.items.consumables()[0].id, dice));
    assert!(run.equip_from_bag(dice, unit));
    run.prepare_battle_gear(&mut |n| n - 1, &mut vec![]);
    let gear = run.battle_equipment(unit);
    assert_eq!((gear.len(), gear[1].definition_id), (3, 12));
    assert_eq!(run.items.equipment().len(), 2);
}

#[test]
fn sale_recycles_upgraded_gear_and_preserves_non_sale_returns() {
    use crate::items::{EquipmentCatalog, ReforgePool, ReforgeTarget};
    let mut run = state().with_equipment_catalog(
        EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![350202, 350203],
                vec![35030203],
                vec![],
                vec![],
                [350601, 350602],
            ),
            Default::default(),
        )
        .into(),
    );
    crate::tests::place_front(&mut run);
    let id = run.board.front()[0].unwrap();
    pick(&mut run, 2, [230701, 100101, 100201]);
    pick(&mut run, 10, [230801, 100102, 100301]);
    let piece = run.add_equipment(350202);
    assert!(run.use_furnace(ReforgeTarget::BagEquipment(piece), |_| 0));
    assert!(run.equip_from_bag(piece, id));
    let mut copy = run.clone();
    copy.withdraw_owned_unit(id, false);
    assert_eq!(copy.items.equipment().len(), 2);
    run.sell_unit(id);
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [35030203, 350203, 350202]
    );
}

#[test]
fn guest_and_supply_count_entries_once_and_return_all_peppies_gear() {
    use crate::{board::FieldOccupant, route::NodeResult};
    let mut run = investment_run();
    let emblem = 355100402;
    let group = run.catalog().s2_trait(100402).unwrap();
    for _ in 0..5 {
        run.add_npc(4, [Some(emblem), None, None]);
    }
    let jimmy = run.add_npc(902, [Some(350701); 3]);
    assert_eq!(run.traits.status(group).active_threshold, 5);
    pick(&mut run, 10, [330801, 100102, 100301]);
    assert_eq!(run.traits.status(group).members, 5);
    assert_eq!(run.traits.status(group).active_threshold, 4);
    let handle = run.effects.records().last().unwrap().handle;
    assert!(run.set_effect_active(handle, false));
    assert_eq!(run.traits.status(group).active_threshold, 5);
    assert!(run.set_effect_active(handle, true));
    pick(&mut run, 2, [103401, 100101, 100201]);
    assert_eq!(run.investment_bonuses().team_power, 1);
    pick(&mut run, 2, [330501, 100101, 100201]);
    let mut route = pick(&mut run, 2, [331001, 100101, 100201]);
    let boxes = |run: &RunState| {
        run.board
            .bench()
            .iter()
            .flatten()
            .filter(|x| matches!(x, crate::board::BenchOccupant::Box(_)))
            .count()
    };
    assert_eq!(boxes(&run), 1);
    let size = run.board.field().len();
    for (i, progress) in [100., 80., 100., 100.].into_iter().enumerate() {
        route.start_battle(&run).unwrap();
        route
            .finish_combat_node(&mut run, NodeResult::Win, progress, &mut vec![], |_| 0)
            .unwrap();
        if route.stage() == RouteStage::SupplyChoice {
            assert_eq!(boxes(&run), 2);
            route.complete_supply(&mut run, |_| 0).unwrap();
        }
        assert_eq!(boxes(&run), i + 2);
    }
    assert_eq!(run.board.peppy_count(), 7);
    assert_eq!(
        run.board.npcs()[0].equipment,
        [Some(emblem), Some(35030104), Some(35030104)]
    );
    route.claim_tea_break(&mut run, &mut vec![], |_| 0).unwrap();
    assert_eq!(run.board.peppy_count(), 0);
    assert_eq!(run.board.field().len(), size - 7);
    assert_eq!(run.investment_bonuses().team_power, 0);
    assert_eq!(run.traits.status(group).members, 0);
    assert_eq!(
        run.board.field_occupant(run.board.npcs()[0].field),
        Some(FieldOccupant::Npc(jimmy))
    );
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .filter(|e| e.definition_id == emblem)
            .count(),
        5
    );
    assert_eq!(
        run.items
            .equipment()
            .iter()
            .filter(|e| e.definition_id == 35030104)
            .count(),
        3
    );
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(boxes(&run), 6);
    assert_ne!(run.add_npc(1, [None; 3]), jimmy);
}

#[test]
fn recommended_gear_follows_position_and_the_final_battle_attempt() {
    use crate::{
        Position::Field,
        route::{NodeResult, session::MatchSession},
    };
    let mut run = investment_run();
    run.set_shop_progress(8, 0);
    let owner = run.board.field()[0].unwrap();
    for i in 0..5 {
        let character = run.catalog().character_id(1, i);
        let unit = crate::tests::place_unit(&mut run, Field(4 + i), character, 1);
        for definition in [35030203, 35030204] {
            let id = run.add_equipment(definition);
            assert!(run.equip_from_bag(id, unit));
        }
    }
    pick(&mut run, 2, [330401, 100101, 100201]);
    let [a, b, _] = run
        .items
        .equipment()
        .last_chunk::<3>()
        .unwrap()
        .map(|e| e.instance_id);
    assert!(run.combine_in_bag(a, b));
    assert!(run.equip_from_bag(a, owner));
    pick(&mut run, 10, [351401, 100102, 100301]);
    let route = pick(&mut run, 10, [331301, 100102, 100301]);
    let role = crate::catalog::S2RoleId(run.catalog().s2_role(run.unit(owner).character).unwrap());
    for back in [false, true] {
        let gear = run.battle_equipment(owner);
        let list = crate::generated_run_catalog::recommended_equipment(role, back).unwrap();
        assert_eq!(
            [gear[1].definition_id, gear[2].definition_id],
            [list[0], list[1]]
        );
        run.swap_positions(Field(0), Field(9)).unwrap();
    }
    let inventory = run.items.equipment().to_vec();
    let mut game = MatchSession::new(run, route).unwrap();
    let first = game.start_battle(|| 17).unwrap();
    let roster = |game: &MatchSession, id| {
        game.battle_roster(id)
            .unwrap()
            .members
            .into_iter()
            .skip(1)
            .map(|m| m.equipment)
            .collect::<Vec<_>>()
    };
    let power = |game: &MatchSession, id| {
        game.battle_roster(id)
            .unwrap()
            .members
            .into_iter()
            .map(|m| (m.investment.front_power, m.investment.back_power))
            .collect::<Vec<_>>()
    };
    let initial = power(&game, first.id);
    assert_eq!(initial[0], (100, 0));
    assert_eq!(initial[1..].iter().filter(|&&b| b == (0, 100)).count(), 2);
    let gear = roster(&game, first.id);
    assert_eq!(gear.iter().filter(|g| g.len() == 3).count(), 4);
    let retry = game.restart_battle().unwrap();
    assert_eq!(gear, roster(&game, retry.id));
    assert_eq!(initial, power(&game, retry.id));
    game.finish_battle(retry.id, NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().items.equipment(), inventory);
}

#[test]
fn lucky_crafts_and_recommendations_resolve_once() {
    use crate::{
        Unit,
        items::EquipmentLocation,
        route::session::{Action, ActionError, Decision, MatchSession},
    };
    let mut run = investment_run();
    pick(&mut run, 10, [101801, 100102, 100301]);
    let route = pick(&mut run, 10, [231601, 100102, 100301]);
    assert_eq!((run.economy.coins(), run.items.equipment().len()), (103, 1));
    let owner = run.board.front()[0].unwrap();
    let copy = *run.unit(owner);
    let second = run.grant_reward_unit(copy);
    for unit in [owner, second] {
        let item = run.add_equipment(350202);
        assert!(run.equip_from_bag(item, unit));
    }
    run.grant_reward_unit(copy);
    assert_eq!(run.unit(owner).stars, 2);
    assert_eq!(
        (run.items.lucky_tokens(), run.free_shop_refreshes()),
        (1, 2)
    );
    for material in [350201, 350204] {
        let id = run.add_equipment(material);
        assert!(run.equip_from_bag(id, owner));
    }
    assert!(run.battle_equipment(owner).is_empty());
    assert_eq!(
        (run.items.lucky_tokens(), run.free_shop_refreshes()),
        (2, 4)
    );
    let [diamond, basic] = [350601, 350202].map(|item| run.add_equipment(item));
    assert!(run.combine_in_bag(diamond, basic));
    assert_eq!(run.items.equipment()[1].definition_id, 355100102);
    run.grant_equipment(35030203);
    assert_eq!(run.items.equipment()[2].definition_id, 35030203);
    let [huohuo, both] = [121702, 100402].map(|role| {
        run.grant_reward_unit(Unit {
            character: run.catalog().s2_character(role).unwrap(),
            stars: 1,
        })
    });
    let [a, b] = [350204, 350201].map(|item| run.add_equipment(item));
    let mut game = MatchSession::new(run, route)
        .unwrap()
        .into_decisions(|_| panic!());
    game.step(
        game.decision().0,
        Action::Gear(GearAction::CombineInBag(b, a)),
        |_| panic!(),
    )
    .unwrap();
    assert_eq!(
        (
            game.session().run().items.lucky_tokens(),
            game.session().run().items.equipment().len()
        ),
        (3, 3)
    );
    for (unit, expected) in [(huohuo, 35030407), (both, 47030408)] {
        game.step(
            game.decision().0,
            Action::Gear(GearAction::UseLuckyToken(unit)),
            |n| n - 1,
        )
        .unwrap();
        let (
            id,
            Decision::LuckyToken {
                unit: target,
                options,
            },
        ) = game.decision()
        else {
            panic!()
        };
        assert_eq!((target, options[0]), (unit, expected));
        if unit == both {
            assert_eq!(options[1], 47030202);
        }
        assert_eq!(
            game.step(id, Action::Choose(4), |_| panic!()).unwrap_err(),
            ActionError::InvalidChoice
        );
        assert_eq!(
            game.decision(),
            (id, Decision::LuckyToken { unit, options })
        );
        game.step(id, Action::Choose(0), |_| panic!()).unwrap();
        let item = game.session().run().items.equipment().last().unwrap();
        assert_eq!(
            (item.definition_id, item.location),
            (expected, EquipmentLocation::Bag)
        );
    }
    assert_eq!(game.session().run().items.lucky_tokens(), 1);
}

#[test]
fn privilege_and_dissolution_follow_each_worn_instance() {
    use crate::route::session::MatchSession;
    let mut run = investment_run();
    let unit = run.board.field()[0].unwrap();
    let a = run.add_equipment(35030203);
    assert!(run.equip_from_bag(a, unit));
    pick(&mut run, 10, [331801, 100102, 100301]);
    assert_eq!(run.items.equipment()[0].definition_id, 35030507);
    assert!(run.equip_from_bag(run.items.equipment()[1].instance_id, unit));
    assert_eq!(run.investment_bonuses().damage_reduction.percent(), 7.84);
    let id = run.add_equipment(35040203);
    assert!(run.equip_from_bag(id, unit));
    let bonus = run.investment_bonuses();
    assert_eq!(bonus.damage_reduction.percent(), 15.2128);
    let rule = run.effects.modifiers().dissolution.unwrap();
    assert_eq!(rule.extra_damage(35030507, 100., false), Some((3, 2.)));
    assert_eq!(rule.extra_damage(35040507, 100., true), Some((3, 2.)));
    let route = pick(&mut run, 17, [332001, 100301, 100403]);
    let inventory = run.items.equipment().to_vec();
    let mut game = MatchSession::new(run, route).unwrap();
    let b = game.start_battle(|| 7).unwrap();
    let mut roster = game.battle_roster(b.id).unwrap();
    assert_eq!(roster.dissolution, Some(rule));
    let first = roster.members.remove(0).equipment;
    assert_eq!(first.len(), 3);
    assert_eq!(
        first
            .iter()
            .filter(|item| item.definition_id == 35040507)
            .count(),
        2
    );
    assert_eq!(b.investment.damage_reduction.percent(), 18.7456);
    let retry = game.restart_battle().unwrap();
    assert_eq!(
        first,
        game.battle_roster(retry.id).unwrap().members[0].equipment
    );
    assert_eq!(inventory, game.run().items.equipment());

    let mut run = investment_run();
    pick(&mut run, 10, [332301, 100102, 100301]);
    let unit = run.board.field()[0].unwrap();
    for (id, allowed) in [
        (35030308, true),
        (35030308, false),
        (35030203, true),
        (35030203, true),
    ] {
        let item = run.add_equipment(id);
        assert_eq!(run.equip_from_bag(item, unit), allowed);
    }
    assert_eq!(
        run.battle_equipment(unit)
            .iter()
            .map(|e| e.definition_id)
            .collect::<Vec<_>>(),
        [35030308, 35040203]
    );
}
