//! 单位和独立轴共用的运行状态簿。引擎可以直接查询，只有 state 能改写实例集合。
use super::*;

/// 其他模块通过共享借用读取活动实例和缓存。写入使用对应的状态操作。
#[derive(Clone, Default)]
pub(in crate::engine) struct ActiveModifiers<'a> {
    pub(in crate::engine::state) book: ModifierBook<'a>,
}

impl<'a> std::ops::Deref for ActiveModifiers<'a> {
    type Target = ModifierBook<'a>;
    fn deref(&self) -> &Self::Target {
        &self.book
    }
}

impl ActiveModifiers<'_> {
    /// 临时形态从原单位复制适用的增益，入场时计算自己的上限和速度。
    pub(in crate::engine) fn inherited_buffs(&self, index: &ModifierIndex<'_>) -> Self {
        let mut inherited = self.clone();
        inherited
            .book
            .instances
            .retain(|m| index.inheritable_buff(m));
        inherited
    }

    /// 登记重算速度。首次使用基础速度比例时一并保存白值。
    pub(in crate::engine) fn invalidate_speed(&mut self, base: Option<f64>) {
        if let Some(speed) = base {
            self.book.base_speed = speed;
        }
        self.book.speed_dirty = true;
    }

    /// 状态以外的专属增幅变化时，让下次读取重新计算倍率。
    pub(in crate::engine) fn invalidate_currency_wars(&mut self) {
        self.book.currency_wars_revision += 1;
    }

    pub(in crate::engine) fn acknowledge_follow_up_recovery(&mut self) {
        self.book.acknowledge_follow_up_recovery();
    }
}
