use super::{Effect, RunState, UnitId};
use crate::CrystalReward;

impl RunState {
    /// 返回英雄登场的原始持有者及剩余等待节点数，已离局的实例不再限制其他角色。
    pub fn hero_wait(&self) -> Option<(UnitId, u8)> {
        match self.environment.as_ref()?.effect {
            Effect::Hero {
                unit: Some(id),
                remaining,
            } if self.has_unit(id) => Some((id, remaining)),
            _ => None,
        }
    }

    /// 命运礼物的剩余节点数，0 表示已发放。
    pub fn gift_wait(&self) -> Option<u8> {
        match self.environment.as_ref()?.effect {
            Effect::Gift { remaining, .. } => Some(remaining),
            _ => None,
        }
    }

    pub(crate) fn advance_environment_countdown(
        &mut self,
        steps: u8,
    ) -> Option<Box<[CrystalReward]>> {
        match self.environment.as_mut().map(|active| &mut active.effect) {
            Some(Effect::Gift {
                remaining,
                contents,
            }) if *remaining > 0 && *remaining <= steps => {
                *remaining = 0;
                Some(std::mem::take(contents))
            }
            Some(Effect::Hero { remaining, .. } | Effect::Gift { remaining, .. }) => {
                *remaining = remaining.saturating_sub(steps);
                None
            }
            _ => None,
        }
    }
}
