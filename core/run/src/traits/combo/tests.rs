use super::*;
use crate::{
    Position::{Bench, Field},
    route::{RouteProgress, session::MatchSession},
    simulation::{observation::Board, s2_fixture},
};

#[test]
fn fixed_tiles_follow_tier_even_when_empty_or_enabled_by_an_emblem() {
    let mut r = s2_fixture();
    let spare = crate::tests::field_role(&mut r, 9, 120302, 1);
    assert_eq!(ComboTiles::for_lineup(&r), None);
    for (i, role) in [121102, 121202, 121502, 131302, 140202, 140502, 141202]
        .into_iter()
        .enumerate()
    {
        let slot = [1, 2, 3, 5, 6, 7, 8][i];
        crate::tests::field_role(&mut r, slot, role, 1);
        if i == 0 {
            assert_eq!(ComboTiles::for_lineup(&r), None);
            continue;
        }
        let tiles = ComboTiles::for_lineup(&r).unwrap();
        let (a, b, c, guarantee) = match i {
            1 | 2 => (15, 10, 0, false),
            3 | 4 => (30, 20, 30, true),
            _ => (45, 30, 60, true),
        };
        assert_eq!(
            (
                tiles.damage,
                tiles.rate_gain,
                tiles.true_damage,
                tiles.guaranteed_first
            ),
            (a, b, c, guarantee)
        );
        let expected: &[usize] = if i < 3 { &[0] } else { &[0, 4] };
        assert_eq!(tiles.fields, expected);
        assert_eq!(Board::from(&r).combo_tiles, Some(tiles));
        assert!(tiles.fields.iter().all(|&p| r.board.field()[p].is_none()));
    }
    let emblem = r.add_equipment(355200402);
    assert!(r.equip_from_bag(emblem, spare));
    let top = ComboTiles::for_lineup(&r).unwrap();
    assert_eq!((top.damage, top.rate_gain, top.true_damage), (60, 40, 90));
    r.swap_positions(Field(9), Bench(0)).unwrap();
    assert_eq!(ComboTiles::for_lineup(&r).unwrap().damage, 45);
}

#[test]
fn only_tile_occupants_receive_damage_and_reentry_uses_revised_positions() {
    let mut r = s2_fixture();
    for (slot, role) in [120302, 121102, 121202, 121502, 131302]
        .into_iter()
        .enumerate()
    {
        crate::tests::field_role(&mut r, slot, role, 1);
    }
    let mut game = MatchSession::new(r, RouteProgress::default()).unwrap();
    let a = game.start_battle(|| 42).unwrap();
    let check = |g: &MatchSession, id, expected: [u16; 5]| {
        let input = g.battle_input(id).unwrap();
        assert_eq!(input.roster.combo_tiles, Board::from(g.run()).combo_tiles);
        assert_eq!(input.roster.combo_tiles.unwrap().fields, &[0, 4]);
        for m in input.roster.members {
            let value = expected[m.field];
            assert_eq!(
                (m.bonuses.basic_damage, m.bonuses.skill_damage),
                (value, value)
            );
        }
    };
    check(&game, a.id, [30, 0, 0, 0, 60]);
    let retry = game.restart_battle().unwrap();
    check(&game, retry.id, [30, 0, 0, 0, 60]);
    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(1)).unwrap();
    let next = game.reenter_battle(|| 43).unwrap();
    check(&game, next.id, [60, 0, 0, 0, 60]);
}
