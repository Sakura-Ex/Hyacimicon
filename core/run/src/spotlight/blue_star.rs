//! 闪耀蓝星按来源和角色定义保存扩散记录。主角身份随当前生效的光环变化。
use super::catalog::Rule;
use crate::{CharacterId, EffectHandle, MemberTarget, RunState};

impl RunState {
    pub(super) fn has_blue_star(&self, source: EffectHandle, ch: CharacterId) -> bool {
        self.active_lights()
            .any(|r| r.target == MemberTarget::Character(ch))
            || self
                .spotlights
                .as_ref()
                .is_some_and(|b| b.blue_stars.contains(&(source, ch)))
    }

    pub(crate) fn spread_blue_stars(&mut self, below: &mut impl FnMut(usize) -> usize) {
        for i in self.current_indices() {
            let r = self.spotlight_history()[i];
            if r.rule() != Rule::BlueStar
                || !self.effect_active(r.handle)
                || self.field_character(r.target).is_none()
            {
                continue;
            }
            // 先拍下本次入场的持有者，新增持有者从下一节点开始传播。
            let mut sources = 0;
            let mut candidates = Vec::new();
            for &id in self.field().iter().flatten() {
                if self.is_summoned(id) {
                    continue;
                }
                let ch = self.unit(id).character;
                if self.has_blue_star(r.handle, ch) {
                    sources += 1;
                } else {
                    candidates.push(ch);
                }
            }
            let marks = &mut self.spotlights.as_mut().unwrap().blue_stars;
            for _ in 0..sources.min(candidates.len()) {
                let j = if candidates.len() == 1 {
                    0
                } else {
                    below(candidates.len())
                };
                marks.push((r.handle, candidates.swap_remove(j)));
            }
        }
    }
}
