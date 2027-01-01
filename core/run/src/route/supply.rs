use crate::{CharacterId, route::WrongRouteStage};

/// 一组可见的角色与装备。调用方持有整组候选，策略返回所选下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyOption<'a> {
    pub character: CharacterId,
    pub equipment: &'a [u32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeSupplyError {
    WrongStage(WrongRouteStage),
    InvalidChoice,
    UnknownCharacter(CharacterId),
    UnknownEquipment(u32),
    InvalidEquipmentCount {
        index: usize,
        expected: usize,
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
