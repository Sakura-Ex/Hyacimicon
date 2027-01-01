//! 4.8 GridFightPetPalEff 111004、111005。实际脚本缺失，试算口径见 companions.md。
use super::{Companion, CompanionEffectId, State};
use crate::{effect::Draw, generated_run_catalog::BASIC_EQUIPMENT as BASIC};

impl Companion {
    pub(crate) fn hacks_investments(self) -> bool {
        self.effect == CompanionEffectId(111005)
    }
}

// 部品入账时没有独立随机源。开局预抽每次替换前跳过的件数及替换偏移，分叉复制剩余序列。
#[derive(Clone, Default)]
pub(super) struct Turbulence(std::collections::VecDeque<Change>);
#[derive(Clone)]
struct Change {
    skip: u8,
    offset: usize,
}

impl std::fmt::Debug for Turbulence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Turbulence(..)")
    }
}

impl State {
    pub(crate) fn prepare_turbulence(&mut self, draw: Draw<'_>) {
        if self.effect() != 111004 {
            return;
        }
        // 暂读作每件 30%，最多触发 5 次。限制连续未中次数，避免确定性回放抽样器无限循环。
        self.turbulent_equipment.0 = (0..5)
            .map_while(|_| {
                let skip = (0..u8::MAX).find(|_| draw(100) < 30)?;
                Some(Change {
                    skip,
                    offset: 1 + draw(BASIC.len() - 1),
                })
            })
            .collect();
    }

    pub(crate) fn turbulent_item(&mut self, definition: u32) -> u32 {
        let changes = &mut self.turbulent_equipment.0;
        let Some(next) = changes.front_mut() else {
            return definition;
        };
        let Some(index) = BASIC.iter().position(|&id| id == definition) else {
            return definition;
        };
        if next.skip > 0 {
            next.skip -= 1;
            return definition;
        }
        let result = BASIC[(index + next.offset) % BASIC.len()];
        changes.pop_front();
        result
    }
}

#[cfg(test)]
mod tests;
