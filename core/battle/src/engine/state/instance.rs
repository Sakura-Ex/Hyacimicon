//! 跨回调保存实例身份和当时的版本。执行时按身份定位，再核对版本。
//!
//! [`State::unit_life`] 绑定单位与生命池，[`ModifierRef::capture`] 绑定一次状态安装。
//! 引用随战斗分支复制，各分支在自己的状态中解析，按任务区分存活、可命中和响应资格。
//! 新对象实现 [`InstanceVersion`]。状态簿内的周期效果实现 [`ModifierVersion`] 即可复用槽位查找。
use super::*;
use crate::modifiers::{ModifierInstance, ModifierSlot};

/// 每类版本指定它所绑定的身份，以及如何从当前分支找到对象和版本。
pub(in crate::engine) trait InstanceVersion: Copy + Eq {
    type Id: Copy + Eq;
    type Position;

    /// 用登记时已经读到的版本建立引用。
    fn bind(self, id: Self::Id) -> InstanceRef<Self> {
        InstanceRef { id, version: self }
    }

    /// 在当前分支查找对象和版本。返回的位置只在本次借用期间有效。
    fn locate<F>(id: Self::Id, state: &State<'_, F>) -> Option<(Self::Position, Self)>;
}

/// 记录登记时的版本，防止回调后的同名对象或同槽新对象接手旧任务。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct InstanceRef<V: InstanceVersion> {
    id: V::Id,
    version: V,
}

impl<V: InstanceVersion> InstanceRef<V> {
    pub(in crate::engine) fn id(self) -> V::Id {
        self.id
    }

    fn position<F>(self, state: &State<'_, F>) -> Option<V::Position> {
        let (position, version) = V::locate(self.id, state)?;
        (version == self.version).then_some(position)
    }

    /// 对象仍为登记时的实例。具体事件另行判断执行资格。
    pub(in crate::engine) fn is_current<F>(self, state: &State<'_, F>) -> bool {
        self.position(state).is_some()
    }
}

/// 单位编号在战斗内不复用。阶段递增、实际复活扣次，保命和普通治疗沿用本次生命。
#[derive(Clone, Copy, PartialEq, Eq)]
struct LifeVersion {
    phase: u32,
    revivals_left: u8,
}

type LifeRef = InstanceRef<LifeVersion>;

/// 一次执行绑定的单位及其生命池。部位换命或改绑主体，先前取得的身份随即失效。
/// 监听器、行动和命中共用相同的版本判定，各自决定是否允许原生命已经倒下。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct UnitLife {
    unit: LifeRef,
    pool: LifeRef,
}

impl UnitLife {
    pub(in crate::engine) fn id(self) -> UnitId {
        self.unit.id()
    }

    pub(in crate::engine) fn pool(self) -> UnitId {
        self.pool.id()
    }

    /// 单位和生命池须仍在原阶段，且至少一方已消耗复活次数。
    pub(in crate::engine) fn revived_as(self, next: Self) -> bool {
        let compatible = |old: LifeRef, new: LifeRef| {
            old.id() == new.id()
                && old.version.phase == new.version.phase
                && old.version.revivals_left >= new.version.revivals_left
        };
        self != next && compatible(self.unit, next.unit) && compatible(self.pool, next.pool)
    }

    pub(in crate::engine) fn same_life<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self == state.unit_life(self.id())
    }

    pub(in crate::engine) fn living<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.same_life(state) && state.units[self.id()].alive()
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 主体和部位的阶段、复活次数可能相同，两方都保留原单位编号。
    pub(in crate::engine) fn unit_life(&self, id: UnitId) -> UnitLife {
        UnitLife {
            unit: self.life_ref(id),
            pool: self.life_ref(self.hp_recipient(id)),
        }
    }
}

impl<F> State<'_, F> {
    /// 单方版本只用于组成完整绑定。跨回调传递 [`UnitLife`]，避免遗漏共享生命池。
    fn life_ref(&self, id: UnitId) -> LifeRef {
        let unit = &self.units[id];
        LifeVersion {
            phase: unit.phase,
            revivals_left: unit.revivals_left,
        }
        .bind(id)
    }
}

impl InstanceVersion for LifeVersion {
    type Id = UnitId;
    type Position = UnitId;

    fn locate<F>(id: UnitId, state: &State<'_, F>) -> Option<(UnitId, Self)> {
        Some((id, state.life_ref(id).version))
    }
}

/// 安装序号和槽号均由状态簿独立分配。召唤轴持有自己的状态簿。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct ModifierAddress {
    pub(in crate::engine) holder: UnitId,
    pub(in crate::engine) summon: Option<SummonId>,
    slot: ModifierSlot,
}

impl<'a, F> State<'a, F> {
    /// 监听召唤轴的状态归该轴所有，单位与召唤轴可以同时拥有同序号的状态。
    pub(in crate::engine) fn modifier_book(
        &self,
        holder: UnitId,
        summon: Option<SummonId>,
    ) -> &ModifierBook<'a> {
        match summon {
            Some(id) => &self.summons[id.0].modifiers,
            None => &self.units[holder].modifiers,
        }
    }

    /// 按效果绑定的单位和召唤轴选择写入的状态簿。
    pub(super) fn effect_modifiers(
        &mut self,
        holder: UnitId,
        summon: Option<SummonId>,
    ) -> &mut ModifierBook<'a> {
        match summon {
            Some(id) => &mut self.summons[id.0].modifiers.book,
            None => &mut self.units[holder].modifiers.book,
        }
    }
}

/// 同一槽位的安装、技能持续伤害和击破各有独立的序号，共用槽位查找。
pub(in crate::engine) trait ModifierVersion: Copy + Eq {
    fn read(instance: &ModifierInstance<'_>) -> Option<Self>;
}

impl<V: ModifierVersion> InstanceVersion for V {
    type Id = ModifierAddress;
    type Position = usize;

    fn locate<F>(id: ModifierAddress, state: &State<'_, F>) -> Option<(usize, V)> {
        let book = state.modifier_book(id.holder, id.summon);
        let position = book.slot_position(id.slot)?;
        Some((position, V::read(&book.instances[position])?))
    }
}

/// 同源叠层延续原安装序号，移除重施、转入和原位替换取得新序号。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct Installation(u64);

impl ModifierVersion for Installation {
    fn read(instance: &ModifierInstance<'_>) -> Option<Self> {
        Some(Self(instance.serial))
    }
}

pub(in crate::engine) type ModifierRef = InstanceRef<Installation>;

/// 状态响应绑定收集时的持有者生命和安装实例。施加者与联动出手者独立判定。
#[derive(Clone, Copy)]
pub(in crate::engine) struct ModifierBinding {
    holder: UnitLife,
    pub(in crate::engine) instance: ModifierRef,
}

impl ModifierBinding {
    /// 濒死响应可在死亡判定前消耗状态。离场或换命后，即使状态簿仍保留原件也跳过。
    pub(in crate::engine) fn current<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        allow_pending: bool,
    ) -> bool {
        let holder = &state.units[self.holder.id()];
        (holder.alive() || allow_pending && holder.pending_zero_on_field())
            && self.holder.same_life(state)
            && self.instance.is_current(state)
    }
}

impl ModifierRef {
    pub(in crate::engine) fn bind_holder<F: DamageFormula>(
        self,
        state: &State<'_, F>,
    ) -> ModifierBinding {
        ModifierBinding {
            holder: state.unit_life(self.id.holder),
            instance: self,
        }
    }

    /// 在持有者的单位或召唤轴状态簿中登记当前安装，忽略后续层数和时钟变化。
    pub(in crate::engine) fn capture(
        holder: UnitId,
        summon: Option<SummonId>,
        instance: &ModifierInstance<'_>,
    ) -> Self {
        Installation(instance.serial).bind(ModifierAddress {
            holder,
            summon,
            slot: instance.slot,
        })
    }

    /// 指定持有者和状态簿必须与通知对象一致。先前回调已撤销或更换实例时移除数为零。
    pub(super) fn remove_from<'a, F>(
        self,
        state: &mut State<'a, F>,
        holder: UnitId,
        summon: Option<SummonId>,
        on_removed: impl FnOnce(&ModifierInstance<'a>),
    ) -> (usize, bool) {
        if self.id.holder != holder || self.id.summon != summon {
            return (0, false);
        }
        let Some(position) = self.position(state) else {
            return (0, false);
        };
        state
            .effect_modifiers(holder, summon)
            .remove_at(position, on_removed)
    }

    /// 仅用于按施加先后排序，实例复查使用完整引用。
    pub(in crate::engine) fn serial(self) -> u64 {
        self.version.0
    }
}

/// 同源重写可保留原伤害快照，实际层数在每次命中前读取。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct DotVersion(u64);

impl ModifierVersion for DotVersion {
    fn read(instance: &ModifierInstance<'_>) -> Option<Self> {
        Some(Self(instance.dot.as_ref()?.serial))
    }
}

pub(in crate::engine) type DotRef = InstanceRef<DotVersion>;

/// 风化叠层可能沿用安装序号，每次击破独立登记跳伤。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct BreakVersion(u64);

impl ModifierVersion for BreakVersion {
    fn read(instance: &ModifierInstance<'_>) -> Option<Self> {
        Some(Self(instance.break_tick.as_ref()?.serial))
    }
}

pub(in crate::engine) type BreakRef = InstanceRef<BreakVersion>;

impl<V: ModifierVersion> InstanceRef<V> {
    /// 从单位的状态中绑定指定的周期效果。该状态没有这种效果时返回空。
    pub(in crate::engine) fn on_unit(
        holder: UnitId,
        instance: &ModifierInstance<'_>,
    ) -> Option<Self> {
        Some(V::read(instance)?.bind(ModifierAddress {
            holder,
            summon: None,
            slot: instance.slot,
        }))
    }

    /// 版本匹配时读取当前状态，包含回调刚更新的层数和时钟。
    pub(in crate::engine) fn get<'s, 'a, F>(
        self,
        state: &'s State<'a, F>,
    ) -> Option<&'s ModifierInstance<'a>> {
        let position = self.position(state)?;
        let book = state.modifier_book(self.id.holder, self.id.summon);
        Some(&book.instances[position])
    }

    /// 仅借用登记时的实例，适用于推进时钟和确认命中后的加层。
    pub(super) fn get_mut<'s, 'a, F>(
        self,
        state: &'s mut State<'a, F>,
    ) -> Option<&'s mut ModifierInstance<'a>> {
        let position = self.position(state)?;
        let book = state.effect_modifiers(self.id.holder, self.id.summon);
        Some(&mut book.instances[position])
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests;
