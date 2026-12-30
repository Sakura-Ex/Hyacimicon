//! 依赖面板只在整笔写入后观察。结算期间保留旧读数，稳定后才开放追击和事件。

use super::*;

/// 只有本模块能在校验最终速度与生命上限后签发。观察完追击队列即消耗本次凭证。
pub(in crate::engine) struct SettledPanel(());

impl<F: DamageFormula> State<'_, F> {
    /// 没有直接改动生命上限的写入也能通过速度转化影响其他单位。
    pub(in crate::engine) fn settle_live_panel(&mut self) -> Result<(), String> {
        self.settle_panel(Vec::new())
    }

    /// 状态批次先写完原件和镜像，再把直接受影响的持有者一并提交。
    pub(in crate::engine) fn settle_status_panel(&mut self, hp: Vec<UnitId>) -> Result<(), String> {
        if self.modifier_index.promotion.is_some() {
            self.sync_banger_caps();
        }
        self.settle_panel(hp)
    }

    fn settle_panel(&mut self, hp: Vec<UnitId>) -> Result<(), String> {
        self.resolve_limits(hp)?;
        let panel = SettledPanel(());
        self.sync_attribute_peaks(&panel)?;
        self.refresh_ordered(panel)
    }

    /// 同步本次写入的生命池和按比例继承的忆灵。独立退场只改变部位自身。
    pub(in crate::engine) fn settle_hp_change(&mut self, target: UnitId) -> Result<(), String> {
        self.sync_shared_hp(target);
        self.sync_sprite_hp(target);
        self.settle_live_panel()
    }
}
