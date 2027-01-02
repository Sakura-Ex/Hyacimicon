//! 本批写入先同步生命池，再求速度、上限和峰值的稳定读数。仅最终面板能更新队列和发出通知。
use super::*;
use crate::entries::Entries;

/// 一笔写入可同时改变生命、护盾、标记和字段。到达提交点前只登记需同步的实例。
#[derive(Default)]
struct Changes {
    pools: Entries<UnitId>,
    hp: Vec<UnitId>,
    modifiers: bool,
}

/// 只有本模块能在校验最终速度、上限和峰值后签发。观察完追击队列即消耗本次凭证。
pub(in crate::engine) struct SettledPanel(());

/// 只有本次状态写入已结清面板，才能用该借用冻结移除资格。
/// 借用存续时，调用者无法再改写任何战斗数值或执行嵌套通知。
pub(in crate::engine) struct StatusPanel<'s, 'a>(&'s [CombatUnit<'a>]);

impl StatusPanel<'_, '_> {
    pub(in crate::engine) fn full_hp(&self, recipient: UnitId) -> bool {
        let unit = &self.0[recipient];
        unit.alive() && unit.hp >= unit.health.max_hp
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 效果收尾、事件入口和持续监听检查也包含直接写入的场上状态。
    pub(in crate::engine) fn settle_live_panel(&mut self) -> Result<(), String> {
        self.commit_panel(Changes::default()).map(drop)
    }

    /// 原件和镜像全部写完后，按同一份最终面板冻结整批移除资格。
    pub(in crate::engine) fn settle_status_panel(
        &mut self,
        hp: Vec<UnitId>,
    ) -> Result<StatusPanel<'_, 'a>, String> {
        self.commit_panel(Changes {
            hp,
            modifiers: true,
            ..Changes::default()
        })
    }

    /// 先完成数值和依赖，再开放资格检查。回调只能在此方法返回后开始下一笔写入。
    fn commit_panel(&mut self, changes: Changes) -> Result<StatusPanel<'_, 'a>, String> {
        if changes.modifiers && self.modifier_index.promotion.is_some() {
            self.sync_banger_caps();
        }
        for &pool in &changes.pools {
            self.sync_shared_hp(pool);
            self.sync_sprite_hp(pool);
        }
        self.resolve_limits(changes.hp)?;
        self.refresh_event_speeds()?;
        self.refresh_ordered(SettledPanel(()))?;
        Ok(StatusPanel(&self.units))
    }

    pub(in crate::engine) fn attribute_peak(&self, owner: UnitId, stat: Attribute) -> Option<f64> {
        self.attribute_peaks
            .iter()
            .find(|&&(i, s, _)| i == owner && s == stat)
            .map(|&(_, _, peak)| peak)
    }

    /// 登记时的总值是第一份样本。重复登记保留该实例的历史峰值。
    pub(in crate::engine) fn track_attribute_peak(
        &mut self,
        owner: UnitId,
        stat: Attribute,
    ) -> Result<(), String> {
        if self.attribute_peak(owner, stat).is_none() {
            let value = finite(self.peak_sample(owner, stat)?, "initial attribute peak")?;
            self.attribute_peaks.push((owner, stat, value));
        }
        Ok(())
    }
}

/// 一轮从同一份面板采样。试算值和本笔开始前的峰值比较，避免把临时高值计入历史。
#[derive(Default)]
pub(super) struct PeakSamples {
    history: Vec<f64>,
    rounds: usize,
}

impl PeakSamples {
    /// 返回是否还需按新峰值结算。每个登记项允许一级依赖，另留 32 轮给数值反馈。
    /// 超出预算的自增或振荡在首次观察前报错，和是否存在监听器无关。
    pub(super) fn update<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
    ) -> Result<bool, String> {
        let mut next = Entries::<(usize, f64)>::Empty;
        for (index, &(owner, stat, candidate)) in state.attribute_peaks.iter().enumerate() {
            let previous = self.history.get(index).copied().unwrap_or(candidate);
            let value = if state.units[owner].alive() {
                previous.max(finite(state.peak_sample(owner, stat)?, "attribute peak")?)
            } else {
                previous
            };
            if value != candidate {
                next.push((index, value));
            }
        }
        if next.as_slice().is_empty() {
            return Ok(false);
        }
        if self.rounds >= state.attribute_peaks.len() + 32 {
            return Err("attribute peak conversion did not converge".into());
        }
        self.rounds += 1;
        if self.history.is_empty() {
            self.history
                .extend(state.attribute_peaks.iter().map(|&(_, _, value)| value));
        }
        for &(index, value) in &next {
            state.attribute_peaks[index].2 = value;
        }
        Ok(true)
    }
}

/// 一笔写入期间独占战斗状态。业务代码只能调用写入方法，提交前无法派发事件。
pub(in crate::engine) struct Writes<'s, 'a, F> {
    pub(super) state: &'s mut State<'a, F>,
    changes: Changes,
    fields: Entries<(UnitId, UnitId, ValueField, ValueChange), 3>,
}

impl<F: DamageFormula> Writes<'_, '_, F> {
    pub(super) fn changed_pool(&mut self, pool: UnitId) {
        if !self.changes.pools.as_slice().contains(&pool) {
            self.changes.pools.push(pool);
        }
    }

    pub(super) fn changed_modifiers(&mut self) {
        self.changes.modifiers = true;
    }

    /// 交还独占写权限后，嵌套写入可以重入。外层后续通知沿用原始字段回执。
    fn finish(self) -> Result<(), String> {
        self.state.commit_panel(self.changes)?;
        for &(actor, recipient, field, change) in &self.fields {
            self.state.notify_field(actor, recipient, field, change)?;
        }
        Ok(())
    }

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
        cost: f64,
    ) -> Option<(&'static str, ValueChange)> {
        let unit = &mut self.state.units[actor];
        match (action.kind, &mut unit.balances.ultimate_resource) {
            (ActionKind::Ultimate, Some(balance)) => balance
                .spend()
                .map(|change| ("ultimate_resource_cost", change)),
            _ => {
                let change = ValueChange::payment(unit.energy, cost);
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
            changes: Changes::default(),
            fields: Entries::Empty,
        };
        let value = write(&mut batch)?;
        batch.finish()?;
        Ok(value)
    }
}
