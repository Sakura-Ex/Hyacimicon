//! 三月兔的茶歇选项 10300501。选项说明给出了后续节点和刷新次数，触发率和资金来源待实测。
use super::RunState;
use crate::{
    Position::{Bench, Field},
    Unit, UnitId,
    companion::{CompanionRoll, TeaOption},
    items::Consumable,
    simulation::s2_fixture,
};

fn start(number: u32) -> RunState {
    let mut r = s2_fixture();
    r.companion
        .init(CompanionRoll::fixture(number).select(false));
    r.start_apprentice();
    r
}

fn field(r: &mut RunState, number: u32, slot: usize) -> UnitId {
    let character = r.catalog().s2_character(number).unwrap();
    let id = r.insert_unit(Unit {
        character,
        stars: 1,
    });
    r.set_position(Field(slot), Some(id)).unwrap();
    id
}

#[test]
fn apprentice_switches_on_real_members_and_worn_emblems_without_feedback() {
    let mut r = start(103001);
    let silver = r.catalog().s2_trait(100502).unwrap();
    let fleet = r.catalog().s2_trait(100102).unwrap();
    let emblem = |r: &RunState| r.board.npcs()[0].equipment[0];
    assert_eq!(r.board.npcs()[0].npc_id, 201);
    assert!(r.board.npcs()[0].field >= crate::board::FRONT_SLOTS);
    let member = field(&mut r, 100402, 0);
    assert_eq!(emblem(&r), None);
    field(&mut r, 122402, 1);
    assert_eq!(emblem(&r), Some(355100502));
    assert_eq!(r.traits.status(silver).members, 3);
    field(&mut r, 131302, 2);
    field(&mut r, 121002, 3);
    field(&mut r, 121402, 4);
    assert_eq!(r.s2_tier(100502), 4);
    assert_eq!(r.s2_tier(100102), 2);
    r.drain_trait_changes().for_each(drop);
    let piece = r.add_equipment(355100102);
    assert!(r.equip_from_bag(piece, member));
    assert_eq!(emblem(&r), Some(355100102));
    assert_eq!(r.traits.status(fleet).members, 4);
    assert_eq!(r.traits.status(silver).members, 3);
    assert_eq!(r.s2_tier(100102), 4);
    assert_eq!(r.s2_tier(100502), 2);
    for _ in 0..3 {
        r.refresh_trait_thresholds();
    }
    assert_eq!(r.drain_trait_changes().count(), 2);
    r.grant_consumable(Consumable::RemovalWrench);
    assert!(r.use_removal_wrench(member));
    assert_eq!(emblem(&r), Some(355100502));
    r.swap_positions(Field(3), Bench(0)).unwrap();
    r.swap_positions(Field(0), Bench(1)).unwrap();
    r.swap_positions(Field(1), Bench(2)).unwrap();
    assert_eq!(emblem(&r), None);
    assert_eq!(r.traits.status(fleet).members, 1);
    assert_eq!(r.traits.status(silver).members, 1);
    assert_eq!(r.items.equipment().len(), 1);
}

#[test]
fn apprentice_ignores_unique_traits_and_starts_after_initial_lineup() {
    let mut r = s2_fixture();
    field(&mut r, 131402, 0);
    field(&mut r, 111202, 1);
    r.companion
        .init(CompanionRoll::fixture(103001).select(false));
    r.start_apprentice();
    assert_eq!(r.board.npcs()[0].equipment, [Some(355100602), None, None]);
    assert_eq!(r.s2_tier(100602), 2);
    assert_eq!(r.chamber().rank, 0);
    r.swap_positions(Field(1), Bench(0)).unwrap();
    assert_eq!(r.board.npcs()[0].equipment, [None; 3]);
    assert_eq!(r.s2_tier(100602), 0);
}

#[test]
fn purchase_is_opt_in_keeps_the_lock_and_skips_nontriggering_nodes() {
    let mut r = start(103005);
    let pal = r.companion.active.unwrap();
    assert!(pal.tea(crate::route::NodeId(1, 8)));
    assert!(!pal.tea(crate::route::NodeId(2, 6)));
    assert_eq!(r.tea_options(), [TeaOption::Event, TeaOption::Heal]);
    r.shop_for_march(&mut |_| panic!());
    let mut skip = r.clone();
    skip.tea_event(TeaOption::Heal, &mut |_| panic!());
    skip.shop_for_march(&mut |_| panic!());
    assert_eq!(skip.companion.chosen_tea_event(), None);
    r.tea_event(TeaOption::Event, &mut |_| panic!());
    assert_eq!(r.companion.chosen_tea_event(), Some(pal.effect));
    r.auto_refresh_shop(|_| 0);
    let shelf = r.shop.offers().to_vec();
    r.set_shop_locked(true);
    r.shop_for_march(&mut |_| panic!());
    assert!(r.shop.locked());
    r.auto_refresh_shop(|_| panic!());
    r.shop_for_march(&mut |n| {
        assert_eq!(n, 100);
        20
    });
    assert_eq!(shelf, r.shop.offers());
    assert!(r.board.bench().iter().all(Option::is_none));
}

#[test]
fn each_roll_collects_one_real_card_with_merges_and_exact_stock() {
    for count in 1..=3 {
        let mut r = start(103005);
        r.tea_event(TeaOption::Event, &mut |_| panic!());
        let mut initial = [(100, 19), (3, count - 1)].into_iter();
        r.shop_for_march(&mut |n| {
            initial.next().map_or(0, |(bound, i)| {
                assert_eq!(n, bound);
                i
            })
        });
        assert_eq!(initial.next(), None);
        assert_eq!(r.economy.coins(), 0);
        assert_eq!(r.chamber().manual_refreshes, 0);
        let ch = r.catalog().character_id(1, 0);
        let units: Vec<_> = r
            .board
            .bench()
            .iter()
            .filter_map(|b| b.and_then(|x| x.unit()))
            .map(|u| *r.unit(u))
            .collect();
        assert_eq!(units.len(), if count == 3 { 1 } else { count });
        assert_eq!(units[0].stars, if count == 3 { 2 } else { 1 });
        assert!(units.iter().all(|u| u.character == ch));
        assert_eq!(r.shop.offers().iter().flatten().count(), 4);
        r.automatic_deal(true, |_| 0);
        let pool = r.card_pool().unwrap();
        assert_eq!(pool.remaining(ch) + 5 + count as u32, pool.capacity(ch));
    }
}
