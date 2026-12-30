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

/// 一笔写入期间独占战斗状态。业务代码只能调用写入方法，提交前无法派发事件。
pub(in crate::engine) struct Writes<'s, 'a, F> {
    pub(super) state: &'s mut State<'a, F>,
    fields: crate::entries::Entries<(UnitId, UnitId, ValueField, ValueChange), 3>,
}

impl<F: DamageFormula> Writes<'_, '_, F> {
    pub(super) fn record_field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        change: ValueChange,
    ) {
        self.fields.push((actor, recipient, field, change));
    }

    /// 先按同组最高额度替换上限，再按新上限裁剪余额。
    pub(super) fn set_capacity(&mut self, side: usize, capacity: u8) -> Result<(), String> {
        let balance =
            ValueChange::points(self.state.sp[side], 0., capacity, ChangeReason::Capacity)?;
        self.state.capacity[side] = capacity;
        self.points(side, balance);
        Ok(())
    }

    pub(in crate::engine) fn points(&mut self, side: usize, change: ValueChange<u8>) {
        self.state.sp[side] = change.after;
    }

    pub(in crate::engine) fn energy(&mut self, recipient: UnitId, change: ValueChange) {
        self.state.units[recipient].balances.energy = change.after;
    }

    pub(in crate::engine) fn spend_energy(
        &mut self,
        actor: UnitId,
        action: &Action,
    ) -> Option<(&'static str, ValueChange)> {
        let unit = &mut self.state.units[actor];
        match (action.kind, &mut unit.balances.ultimate_resource) {
            (ActionKind::Ultimate, Some(balance)) => balance
                .spend()
                .map(|change| ("ultimate_resource_cost", change)),
            _ => {
                let change = ValueChange::payment(unit.energy, action.energy_cost);
                self.energy(actor, change);
                Some(("energy_cost", change))
            }
        }
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 一笔写入先落下全部数值，在最终面板上观察资格，最后按声明顺序发布字段快照。
    /// 回调重入会独立提交。失败沿用原有错误传播约定，已经写入的值保留。
    pub(in crate::engine) fn write_values<T>(
        &mut self,
        write: impl FnOnce(&mut Writes<'_, 'a, F>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut batch = Writes {
            state: self,
            fields: Default::default(),
        };
        let value = write(&mut batch)?;
        let fields = batch.fields;
        self.settle_live_panel()?;
        for &(actor, recipient, field, change) in &fields {
            self.notify_field(actor, recipient, field, change)?;
        }
        Ok(value)
    }
}
