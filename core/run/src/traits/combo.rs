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
mod tests;
