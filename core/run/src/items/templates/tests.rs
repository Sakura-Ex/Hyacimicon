use super::*;
use crate::{
    Position::*,
    Unit,
    items::{Consumable, ReforgeTarget},
    route::RouteProgress,
    route::{
        NodeResult,
        session::{BattleReport, BattleStats, MatchSession},
    },
};

fn lineup(trait_number: u32, count: usize, dish_roll: usize) -> RunState {
    let mut run = crate::simulation::s2_fixture();
    let id = run.catalog().s2_trait(trait_number).unwrap();
    for (i, role) in [100402, 122402, 131302, 111202, 120402, 121002, 122202]
        .into_iter()
        .take(count)
        .enumerate()
    {
        let ch = run.catalog().s2_character(role).unwrap();
        run.add_extra_trait(ch, id);
        let unit = run.insert_unit(Unit {
            character: ch,
            stars: 1 + u8::from(i == 0),
        });
        run.set_position(Field(if i < 3 { i } else { i + 1 }), Some(unit))
            .unwrap();
    }
    run.draw_templates(&mut |n| match n {
        2800 => 0,
        1375 => dish_roll,
        _ => unreachable!(),
    });
    run
}

#[test]
fn all_weighted_templates_are_reachable_and_have_valid_ids() {
    let mut run = crate::simulation::s2_fixture();
    let mut s = 0;
    let mut h = 0;
    for ((sw, script), (hw, menu)) in SCRIPTS.into_iter().zip(MENUS) {
        run.draw_templates(&mut |n| if n == 2800 { s } else { h });
        let v = run.trait_equipment().unwrap();
        assert_eq!((v.script, v.menu), (script, menu));
        assert!(script.into_iter().all(|d| s2_privilege(d).is_some()));
        assert!(menu.into_iter().all(|d| (353101..=353106).contains(&d)));
        assert!(v.issued.iter().all(Option::is_none));
        s += sw;
        h += hw;
    }
    assert_eq!((s, h), (2800, 1375));
}

#[test]
fn script_items_follow_the_threshold_and_owned_copies_are_independent() {
    let mut r = lineup(HUNTERS, 7, 0);
    let first = r.trait_equipment().unwrap();
    assert_eq!(first.script, [35030203, 47030102, 47030108]);
    assert_eq!(first.active_scripts().len(), 3);
    let id = first.issued[0].unwrap();
    let third = first.issued[2].unwrap();
    let definition = |r: &RunState, id| {
        r.items
            .equipment()
            .iter()
            .find(|e| e.instance_id == id)
            .map(|e| e.definition_id)
    };
    assert_eq!(definition(&r, id), Some(35040203));
    let original = r.add_equipment(35030203);
    assert!(r.equip_from_bag(id, r.board.field()[0].unwrap()));
    let last = r.board.field()[7].unwrap();
    r.set_position(Field(7), None).unwrap();
    r.sync_templates();
    assert_eq!(definition(&r, id), Some(35030203));
    assert!(
        r.items
            .equipment()
            .iter()
            .any(|e| e.instance_id == id && e.worn_by(r.board.field()[0].unwrap()))
    );
    for slot in [6, 5] {
        r.set_position(Field(slot), None).unwrap();
    }
    r.sync_templates();
    assert_eq!(definition(&r, third), None);
    assert_eq!(definition(&r, original), Some(35030203));
    let v = r.trait_equipment().unwrap();
    assert_eq!(v.hunter_tier, 3);
    assert!(v.is_script(35030203) && v.is_script(35040203));
    assert!(!v.is_script(47040108));
    r.set_position(Field(7), Some(last)).unwrap();
    r.sync_templates();
    let after = r.trait_equipment().unwrap();
    assert_eq!(after.hunter_tier, 5);
    assert!(after.is_script(47030108));
    assert_ne!(after.issued[2], Some(third));
    assert_eq!(r.items.equipment().len(), 4);
    r.set_position(Field(7), None).unwrap();
    r.sync_templates();
    assert_eq!(r.trait_equipment().unwrap().issued, v.issued);
    r.grant_consumable(Consumable::Furnace);
    r.grant_consumable(Consumable::PrivilegeCard);
    let card = r.items.consumables()[0].id;
    assert!(!r.use_privilege_card(card, id));
    assert!(!r.use_furnace(
        ReforgeTarget::Character(r.board.field()[0].unwrap()),
        |_| panic!()
    ));
    assert!(r.use_privilege_card(card, original));
    assert_eq!(definition(&r, original), Some(35040203));
    assert_eq!(r.items.equipment().len(), 3);
}

#[test]
fn attack_and_support_scripts_count_each_matching_piece_for_its_actual_wearer() {
    let mut r = lineup(HUNTERS, 3, 0);
    let actor = r.board.field()[0].unwrap();
    let attack = r.trait_equipment().unwrap().issued[1].unwrap();
    let support = r.add_equipment(35040203);
    assert!(r.equip_from_bag(attack, actor));
    assert!(r.equip_from_bag(support, actor));
    let mut session = MatchSession::new(r, RouteProgress::default()).unwrap();
    let start = session.start_battle(|| 12).unwrap();
    let roster = session.battle_roster(start.id).unwrap();
    assert_eq!(roster.trait_equipment.unwrap().hunter_tier, 3);
    // 相同羁绊加成以外，攻击型给本人 40，辅助型给所有人 16。
    assert_eq!(roster.members[0].trait_bonuses.damage, 56);
    assert_eq!(roster.members[1].trait_bonuses.damage, 16);
    let input = session.battle_input(start.id).unwrap();
    assert_eq!(input.roster.trait_equipment, roster.trait_equipment);
}

#[test]
fn sweet_potato_bites_follow_the_menu_and_reset_on_rewards() {
    let mut r = lineup(HOTEL, 3, 200);
    assert!(r.set_shop_progress(7, 0));
    r.set_health(crate::Health {
        current: 40,
        maximum: 100,
    });
    let first = r.trait_equipment().unwrap();
    assert_eq!((first.menu, first.hotel_stars), ([353103, 353106], 4));
    let holder = r.board.field()[0].unwrap();
    assert!(r.equip_from_bag(first.issued[3].unwrap(), holder));
    for _ in 0..4 {
        r.enter_hotel(false, &mut |_| panic!())
    }
    assert_eq!((r.health().current, r.economy.experience()), (46, 6));
    assert_eq!(r.trait_equipment().unwrap().bites_left, 0);
    r.enter_hotel(true, &mut |_| panic!());
    assert_eq!(r.trait_equipment().unwrap().bites_left, 2);
    let ch = r.catalog().s2_character(111202).unwrap();
    r.add_extra_trait(ch, r.catalog().s2_trait(HOTEL).unwrap());
    let unit = r.insert_unit(Unit {
        character: ch,
        stars: 1,
    });
    r.set_position(Field(4), Some(unit)).unwrap();
    for _ in 0..4 {
        r.enter_hotel(false, &mut |_| panic!())
    }
    assert_eq!((r.health().current, r.economy.experience()), (64, 24));
    assert_eq!(r.trait_equipment().unwrap().bites_left, 2);
    r.swap_positions(Field(0), Bench(0)).unwrap();
    r.enter_hotel(false, &mut |_| panic!());
    assert_eq!(r.health().current, 64);
    assert_eq!(r.trait_equipment().unwrap().hotel_stars, 3);
}

#[test]
fn soulglad_copies_only_on_the_selected_half_of_rolls() {
    let mut r = lineup(HOTEL, 3, 350);
    let v = r.trait_equipment().unwrap();
    assert_eq!(v.menu, [353101, 353105]);
    let holder = r.board.field()[1].unwrap();
    let ch = r.unit(holder).character;
    assert!(r.equip_from_bag(v.issued[4].unwrap(), holder));
    let count = |r: &RunState| r.units().filter(|(_, u)| u.character == ch).count();
    r.enter_hotel(false, &mut |n| {
        assert_eq!(n, 2);
        1
    });
    assert_eq!(count(&r), 1);
    r.enter_hotel(false, &mut |_| 0);
    assert_eq!(count(&r), 2);
}

#[test]
fn only_valid_final_meatball_growth_persists_and_four_members_double_it() {
    let mut r = lineup(HOTEL, 4, 0);
    let item = r.trait_equipment().unwrap().issued[3].unwrap();
    assert!(r.equip_from_bag(item, r.board.field()[0].unwrap()));
    let mut g = MatchSession::new(r, RouteProgress::default()).unwrap();
    let old = g.start_battle(|| 10).unwrap();
    assert!(old.required_stats.meatball_hits);
    let retry = g.restart_battle().unwrap();
    let settle = |g: &mut MatchSession, attempt, hits| {
        g.finish_battle_with_report(
            attempt,
            NodeResult::Win,
            100.,
            BattleReport {
                stats: Some(BattleStats {
                    meatball_hits: hits,
                    ..Default::default()
                }),
                ..Default::default()
            },
            &mut vec![],
            |_| 0,
        )
    };
    assert!(settle(&mut g, old.id, 20).is_err());
    assert!(settle(&mut g, retry.id, 21).is_err());
    assert_eq!(g.run().trait_equipment().unwrap().permanent_hp, 0);
    settle(&mut g, retry.id, 7).unwrap();
    assert_eq!(g.run().trait_equipment().unwrap().permanent_hp, 70);
    let mut r = g.run().clone();
    r.set_position(Field(4), None).unwrap();
    r.sync_templates();
    assert_eq!(r.trait_equipment().unwrap().permanent_hp, 35);
}
