use super::{Effect, RunState, UnitId};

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

    pub(crate) fn settle_environment_countdown(&mut self, perfect_battle: bool) {
        if let Some(active) = &mut self.environment
            && let Effect::Hero { remaining, .. } = &mut active.effect
        {
            *remaining = remaining.saturating_sub(1 + u8::from(perfect_battle));
        }
    }
}
