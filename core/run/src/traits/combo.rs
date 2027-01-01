//! 4.8 GridFightTraitSPBattleArea 200402、TraitRemark 及 TraitMazebuff 120040201–4。
use crate::{
    RunState,
    board::FRONT_SLOTS,
    route::session::{BattleMember, MemberBonuses},
};

const COMBO: u32 = 200402;

/// 连击羁绊生成的固定地格。站位在开战和暂离重进时确定，数值以百分点表示。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboTiles {
    /// 场格下标。前台一号位为 0，后台一号位为 4。
    pub fields: &'static [usize],
    /// 普攻与战技的伤害增幅。连击成员在地格上获得双倍，已合入战斗成员属性。
    pub damage: u16,
    /// 常规回合施放普攻或战技时增加的连击率。
    pub rate_gain: u16,
    /// 每名站格角色本场第一次普攻或战技是否必定触发连击。
    pub guaranteed_first: bool,
    /// 消耗连击率换取的额外回合，按原伤害额外造成的真实伤害百分数。
    pub true_damage: u16,
}

impl ComboTiles {
    pub(crate) fn apply(self, members: &mut [BattleMember]) {
        for member in members
            .iter_mut()
            .filter(|m| self.fields.contains(&m.field))
        {
            let damage = self.damage * if member.receives_trait(COMBO) { 2 } else { 1 };
            member.trait_bonuses = member.trait_bonuses.saturating_add(MemberBonuses {
                basic_damage: damage,
                skill_damage: damage,
                ..MemberBonuses::ZERO
            });
        }
    }

    /// 查询当前激活的连击地格和战斗参数。空格保留位置，羁绊降档后立即更新。
    pub fn for_lineup(run: &RunState) -> Option<ComboTiles> {
        const FIELDS: [usize; 2] = [0, FRONT_SLOTS];
        let (count, damage, rate_gain, true_damage) = match run.s2_tier(COMBO) {
            2 => (1, 15, 10, 0),
            4 => (2, 30, 20, 30),
            6 => (2, 45, 30, 60),
            8 => (2, 60, 40, 90),
            _ => return None,
        };
        let fields = &FIELDS[..count];
        let len = fields.partition_point(|&i| i < run.board.field().len());
        Some(ComboTiles {
            fields: &fields[..len],
            damage,
            rate_gain,
            true_damage,
            guaranteed_first: count == 2,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Position::{Bench, Field},
        Unit,
        route::{RouteProgress, session::MatchSession},
        simulation::{observation::Board, s2_fixture},
    };

    fn place(run: &mut RunState, slot: usize, role: u32) -> crate::UnitId {
        let character = run.catalog().s2_character(role).unwrap();
        let id = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(slot), Some(id)).unwrap();
        id
    }

    #[test]
    fn fixed_tiles_follow_tier_even_when_empty_or_enabled_by_an_emblem() {
        let mut r = s2_fixture();
        let spare = place(&mut r, 9, 120302);
        assert_eq!(ComboTiles::for_lineup(&r), None);
        for (i, role) in [121102, 121202, 121502, 131302, 140202, 140502, 141202]
            .into_iter()
            .enumerate()
        {
            let slot = [1, 2, 3, 5, 6, 7, 8][i];
            place(&mut r, slot, role);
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
            place(&mut r, slot, role);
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
}
