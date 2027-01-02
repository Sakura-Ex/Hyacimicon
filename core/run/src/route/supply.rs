use crate::{CharacterId, route::WrongRouteStage};

/// 一组可见的角色与装备。调用方持有整组候选，策略返回所选下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyOption<'a> {
    /// 这一组补给的角色定义，实际领取时再处理伙伴替换。
    pub character: CharacterId,
    /// 该组附带的装备定义编号，按发放顺序排列。
    pub equipment: &'a [u32],
}

/// 补给阶段、候选目录或选择不符合要求，领取前可重新核对整组输入。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeSupplyError {
    /// 当前局面与路线不匹配或尚未进入补给选择。
    WrongStage(WrongRouteStage),
    /// 给出的候选或选中下标与本轮补给不符。
    InvalidChoice,
    /// 补给候选含有本局目录之外的角色。
    UnknownCharacter(CharacterId),
    /// 补给候选含有装备目录之外的定义。
    UnknownEquipment(u32),
    /// 某组装备数量违反本局补给件数约束。
    InvalidEquipmentCount {
        /// 补给组的零基下标。
        index: usize,
        /// 本组要求的装备件数。
        expected: usize,
        /// 提交的装备件数。
        actual: usize,
    },
}

impl SupplyOption<'_> {
    pub(crate) fn primary(&self, run: &crate::RunState) -> crate::companion::SupplyReward {
        use crate::companion::SupplyReward::*;
        match run.companion.effect() {
            110003 => Box(crate::items::EquipmentBoxKind::Basic),
            110004 => Box(crate::items::EquipmentBoxKind::Advanced),
            effect => {
                let stars = if Some(self.character) == run.traits.single_star_aha() {
                    1
                } else if effect == 109004 {
                    2
                } else if run.companion.supply_cost() == Some(1) {
                    3
                } else {
                    1
                };
                Character(crate::Unit {
                    character: self.character,
                    stars,
                })
            }
        }
    }
    pub(crate) fn grant(self, run: &mut crate::RunState) {
        use crate::companion::SupplyReward::*;
        match self.primary(run) {
            Box(kind) => run.grant_reward_box(kind),
            Character(unit) if unit.stars > 1 => {
                run.grant_reward_unit(unit);
            }
            Character(unit) => run.grant_reward_character(unit.character),
        }
        for &definition in self.equipment {
            run.grant_resolved(crate::reward::ResolvedReward::Equipment(definition));
        }
    }
}

#[cfg(test)]
mod tests;
