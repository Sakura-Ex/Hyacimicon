//! 行动条维护排期。角色和召唤物关联战斗实体，独立事件直接执行。
use crate::engine::state::instance::{InstanceRef, InstanceVersion};
use crate::engine::*;

/// 第一个轴位始终为倒计时，速度为 1，距离直接使用 AV。
pub(in crate::engine) const COUNTDOWN: usize = 0;
pub(in crate::engine) enum Next {
    Boundary,
    /// 只结算到期效果，保留已经回答过的插入窗口。
    Continue,
    Act(DueAxis),
}

/// 由自然推进签发。调用方不能用观测到的轴位构造下一次行动。
#[derive(Clone, Copy)]
pub(in crate::engine) struct DueAxis(pub(super) AxisRef);

impl DueAxis {
    pub(super) fn resolve<F>(self, state: &State<'_, F>) -> Option<usize> {
        let slot = self.0.slot();
        (self.0.is_current(state)
            && state.axes[slot].can_advance(&state.units, state.enemy_timeline_suspension.active()))
        .then_some(slot)
    }
}

/// 群拉期间就绪组可能增减。分开保存组内名次和登记编号，同刻顺序才能跨回调比较。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::engine) enum AxisTieOrder {
    Ready(usize),
    Registered(usize),
}

/// 轴位用于查表，同一轴位的两次部署有不同的身份。只有时间线能签发它。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct Deployment {
    slot: usize,
    generation: u64,
}

impl Deployment {
    pub(in crate::engine) fn slot(self) -> usize {
        self.slot
    }

    pub(in crate::engine) fn is_current<F>(self, state: &State<'_, F>) -> bool {
        let axis = &state.axes[self.slot];
        axis.generation == self.generation && !(axis.summon().is_some() && axis.dormant)
    }
}

/// 就绪和待执行行动绑定一次排期。延后、重排或消费会让旧引用失效，批前排期仍属于原部署。
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::engine) struct ReadyVersion(u64);

pub(in crate::engine) type AxisRef = InstanceRef<ReadyVersion>;

impl InstanceVersion for ReadyVersion {
    type Id = Deployment;
    type Position = usize;

    fn locate<F>(id: Deployment, state: &State<'_, F>) -> Option<(usize, Self)> {
        id.is_current(state)
            .then(|| (id.slot, state.axes[id.slot].version))
    }
}

impl AxisRef {
    pub(in crate::engine) fn slot(self) -> usize {
        self.id().slot
    }
}

/// 本场战斗的传统召唤物表下标。
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub(in crate::engine) struct SummonId(pub(in crate::engine) usize);

/// 轴位只维护排期，种类决定到达行动点后交给谁处理。
///
/// 普通轴和召唤轴可解析到战斗单位。计时条借主人判断在场状态，归零后由计时条
/// 模块结算。独立轴通过本场注册表找到行为。轮次始终占用第一个轴位，绑定独立
/// 实体后仍在轮次边界结算，避免重复选取或被重置为普通行动距离。
#[derive(Clone, Copy)]
pub(in crate::engine) enum AxisKind {
    Normal(UnitId),
    Summon { owner: UnitId, summon: SummonId },
    Independent(IndependentId),
    Timer { owner: UnitId, slot: usize },
    Countdown,
}

/// 同一场景的运行和分支共享公开名称、可见性和战斗事件编号。
pub(in crate::engine) struct NamedAxis {
    id: EventId,
    key: EventNameId,
    event: Option<u32>,
    visibility: AxisVisibility,
}

impl NamedAxis {
    pub(in crate::engine) fn new(name: &str, key: EventNameId, rules: &Mechanics) -> Self {
        let id = EventId::Axis(name.into());
        let visibility = rules
            .axis_visibility
            .iter()
            .find(|rule| rule.id == id)
            .map_or(AxisVisibility::Automatic, |r| r.visibility);
        Self {
            event: rules.battle_event_id(&id),
            id,
            key,
            visibility,
        }
    }
}

#[derive(Clone)]
enum Identity {
    Local(EventId),
    Named(std::sync::Arc<NamedAxis>),
}

#[derive(Clone)]
pub(in crate::engine) struct Axis {
    generation: u64,
    version: ReadyVersion,
    identity: Identity,
    pub(super) kind: AxisKind,
    pub speed: f64,
    pub(super) remaining: f64,
    pub(super) next_shift: f64,
    pub(super) dormant: bool,
}

impl Axis {
    pub fn new(id: EventId, speed: f64, kind: AxisKind) -> Self {
        Self::with_identity(Identity::Local(id), speed, kind)
    }

    pub(in crate::engine) fn named_axis(
        name: &str,
        names: &independent::AxisDefinitions<'_>,
        speed: f64,
        kind: AxisKind,
    ) -> Self {
        Self::with_identity(Identity::Named(names.axis(name)), speed, kind)
    }

    /// 公开编号用于观测、诊断与建场校验。
    pub(in crate::engine) fn id(&self) -> &EventId {
        match &self.identity {
            Identity::Local(id) => id,
            Identity::Named(axis) => &axis.id,
        }
    }

    pub(in crate::engine) fn name(&self) -> Option<EventNameId> {
        match &self.identity {
            Identity::Local(_) => None,
            Identity::Named(axis) => Some(axis.key),
        }
    }

    pub(in crate::engine) fn battle_event_id(&self) -> Option<u32> {
        match &self.identity {
            Identity::Local(_) => None,
            Identity::Named(axis) => axis.event,
        }
    }

    pub(in crate::engine) fn visibility(&self) -> Option<AxisVisibility> {
        match &self.identity {
            Identity::Local(_) => None,
            Identity::Named(axis) => Some(axis.visibility),
        }
    }

    fn with_identity(identity: Identity, speed: f64, kind: AxisKind) -> Self {
        Self {
            generation: 0,
            version: ReadyVersion::default(),
            identity,
            kind,
            speed,
            remaining: DISTANCE,
            next_shift: 0.0,
            dormant: false,
        }
    }

    pub(in crate::engine) fn initially_dormant(mut self, dormant: bool) -> Self {
        self.dormant = dormant;
        self
    }

    pub(in crate::engine) fn remaining(&self) -> f64 {
        self.remaining
    }
    pub(in crate::engine) fn dormant(&self) -> bool {
        self.dormant
    }
    pub(in crate::engine) fn kind(&self) -> AxisKind {
        self.kind
    }

    pub(in crate::engine) fn countdown(
        budget: f64,
        names: &independent::AxisDefinitions<'_>,
    ) -> Self {
        Self {
            remaining: budget,
            ..Self::named_axis(independent::COUNTDOWN_NAME, names, 1., AxisKind::Countdown)
        }
    }

    pub(super) fn deployment(&self, slot: usize) -> Deployment {
        Deployment {
            slot,
            generation: self.generation,
        }
    }

    pub(super) fn redeploy(&mut self) -> Result<(), String> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("summon deployment overflow")?;
        self.dormant = false;
        Ok(())
    }

    pub(super) fn invalidate_ready_position(&mut self) -> Result<(), String> {
        self.version.0 = self
            .version
            .0
            .checked_add(1)
            .ok_or("axis schedule version overflow")?;
        Ok(())
    }

    /// 普通轴和召唤轴能以单位身份出手。控制权转移后从当前轴重新读取。
    pub(in crate::engine) fn combatant(&self) -> Option<UnitId> {
        match self.kind {
            AxisKind::Normal(id) | AxisKind::Summon { owner: id, .. } => Some(id),
            AxisKind::Timer { .. } | AxisKind::Independent(_) | AxisKind::Countdown => None,
        }
    }

    /// 自然回合和召唤动作已确认轴种类，必须有出手单位。
    pub fn unit(&self) -> UnitId {
        match self.combatant() {
            Some(id) => id,
            None => unreachable!("unit-owned axis"),
        }
    }

    /// 排期还要跟随计时条主人的在场状态。
    pub(in crate::engine) fn owner(&self) -> Option<UnitId> {
        match self.kind {
            AxisKind::Timer { owner, .. } => Some(owner),
            _ => self.combatant(),
        }
    }
    pub fn is_enemy(&self, units: &[state::CombatUnit<'_>]) -> bool {
        match self.kind {
            AxisKind::Independent(id) => id.is_enemy(),
            _ => self.owner().is_some_and(|id| !units[id].ally),
        }
    }
    /// 未计入暂停的自然等待。无速度时没有可到达的行动点。
    pub(in crate::engine) fn travel_av(&self) -> Option<f64> {
        (self.speed > 0.).then(|| self.wait_av())
    }

    fn wait_av(&self) -> f64 {
        self.remaining.max(0.) / self.speed
    }

    pub fn active(&self, units: &[state::CombatUnit<'_>]) -> bool {
        self.speed > 0.
            && !self.dormant
            && self.owner_present(units)
            && !matches!(self.kind, AxisKind::Normal(id)
                if units[id].modifiers.restricted(Permission::NaturalTurn))
    }

    pub(super) fn can_advance(&self, units: &[state::CombatUnit<'_>], enemy_locked: bool) -> bool {
        (!enemy_locked || !self.is_enemy(units)) && self.active(units)
    }

    pub(in crate::engine) fn owner_present(&self, units: &[state::CombatUnit<'_>]) -> bool {
        self.owner().is_none_or(|id| units[id].alive())
    }

    pub fn summon(&self) -> Option<SummonId> {
        match self.kind {
            AxisKind::Summon { summon, .. } => Some(summon),
            _ => None,
        }
    }
}

/// 召唤物的局部状态只作用于该轴位，独立于主人的战斗状态。
#[derive(Clone)]
pub(in crate::engine) struct SummonAxis<'a> {
    /// 声明序号。未参战的主人不会创建运行时召唤轴。
    pub declaration: usize,
    /// 多个模板可共用动作编号，选择时另查当前主人和部署状态。
    pub action_name: EventNameId,
    /// 召唤物随变身转移，执行时再核对当前主人的规则编号。
    pub designation: Option<(UnitId, &'a DesignationRules)>,
    pub axis: usize,
    /// 该轴可被主人控制出入场，并随变身转移。
    pub controlled: bool,
    /// 召唤物自行改速时更新，主人加速结束后恢复到这个值。
    pub base_speed: f64,
    /// 记录施加时在场的召唤轴所关联的主人状态与施加者。
    pub speed_links: Vec<(ModifierId, UnitId)>,
    pub action: &'a Action,
    pub modifiers: state::ActiveModifiers<'a>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn primary(&self, actor: UnitId) -> usize {
        self.units[actor]
            .axis
            .expect("scheduled unit has a primary axis")
    }

    pub(super) fn axis_ref(&self, index: usize) -> AxisRef {
        let axis = &self.axes[index];
        axis.version.bind(axis.deployment(index))
    }

    pub(in crate::engine) fn ready_slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.timeline
            .ready
            .iter()
            .copied()
            .filter(|&entry| self.ready_for_queue(entry))
            .map(AxisRef::slot)
    }

    pub(in crate::engine) fn axes_in_tie_order(&self) -> impl Iterator<Item = (usize, &Axis)> {
        self.ready_slots()
            .chain(self.field.axes()[1..].iter().copied().filter(|&i| {
                self.axes[i].remaining != 0. || !self.ready_slots().any(|slot| slot == i)
            }))
            .map(|i| (i, &self.axes[i]))
    }

    pub(in crate::engine) fn active_axes(&self) -> impl Iterator<Item = (usize, &Axis)> {
        self.axes_in_tie_order()
            .filter(|(_, axis)| axis.active(&self.units))
    }

    /// 推进时和轮次归零时共用同一组候选。暂停不会隐藏观测中的敌方轴。
    fn advancing_axes(&self) -> impl Iterator<Item = (usize, &Axis)> {
        let locked = self.enemy_timeline_suspension.active();
        self.axes_in_tie_order()
            .filter(move |(_, axis)| axis.can_advance(&self.units, locked))
    }

    pub(in crate::engine) fn has_due_axis(&self) -> bool {
        self.advancing_axes().any(|(_, axis)| axis.remaining == 0.)
    }

    pub(super) fn ready_for_queue(&self, reference: AxisRef) -> bool {
        let index = reference.slot();
        reference.is_current(self)
            && self.axes[index].remaining == 0.
            && self.axes[index].active(&self.units)
            && !self.is_turn_axis(index)
    }

    /// 观测按规则编号匹配，队列补位和重召使用各自的公开实例编号输出。
    pub(in crate::engine) fn axis_visibility(&self, id: &EventId) -> AxisVisibility {
        self.rules()
            .axis_visibility
            .iter()
            .find(|rule| match (&rule.id, id) {
                (EventId::Unit(a), EventId::Unit(b)) => *a == self.rule_id(*b),
                (EventId::Timer { owner: a, key: x }, EventId::Timer { owner: b, key: y }) => {
                    *a == self.rule_id(*b) && x == y
                }
                _ => &rule.id == id,
            })
            .map_or(AxisVisibility::Automatic, |r| r.visibility)
    }

    /// 调度以暂停边界分步推进，选人和观测则直接读取包含暂停的预计等待。
    pub(in crate::engine) fn axis_wait(&self, index: usize) -> Option<f64> {
        let axis = &self.axes[index];
        if !axis.active(&self.units) {
            return None;
        }
        let delay = if index == COUNTDOWN && axis.remaining > 0. {
            self.cycle_suspension.remaining_av
        } else if axis.is_enemy(&self.units) {
            self.enemy_timeline_suspension.remaining_av
        } else {
            0.
        };
        Some(axis.wait_av() + delay)
    }

    /// 同刻优先组先于普通轴，其他轴沿用入场登记次序。
    pub(in crate::engine) fn axis_tie_order(&self, index: usize) -> AxisTieOrder {
        if self.axes[index].remaining == 0. {
            if let Some(rank) = self.ready_slots().position(|i| i == index) {
                return AxisTieOrder::Ready(rank);
            }
        }
        AxisTieOrder::Registered(index)
    }

    /// 一次选人期间就绪组固定，按其长度把登记编号排在组内名次之后。
    pub(in crate::engine) fn axis_tie_rank(&self, index: usize) -> usize {
        match self.axis_tie_order(index) {
            AxisTieOrder::Ready(rank) => rank,
            AxisTieOrder::Registered(axis) => self.timeline.ready.len() + axis,
        }
    }

    pub(in crate::engine) fn cycle_av(&self) -> f64 {
        self.axes[COUNTDOWN].remaining
    }
    /// 选取最近的行动、变身回合、轮次截止或暂停结束时刻。
    ///
    /// 暂停只阻止对应目标自然推进。两项暂停独立到期，解除时先重查等待中的请求。
    /// 同刻轮次与普通行动按 `unit_before_cycle` 仲裁。先结算计时条，再交出行动权。
    pub(in crate::engine) fn advance_to_next_axis(&mut self) -> Result<Next, String> {
        let enemy_locked = self.enemy_timeline_suspension.active();
        let cycle_locked = self.cycle_suspension.active();
        let enemy_unlock = self.enemy_timeline_suspension.deadline();
        let cycle_unlock = self.cycle_suspension.deadline();
        let unlock = enemy_unlock.min(cycle_unlock);
        let cycle = if cycle_locked {
            f64::INFINITY
        } else {
            self.cycle_av()
        };
        let mut delta = cycle.min(unlock);
        let unit_first = self.rules().unit_before_cycle && cycle < unlock;
        let mut due = None;
        for (i, axis) in self.advancing_axes() {
            let wait = axis.wait_av();
            if wait < delta || (unit_first && due.is_none() && wait == delta) {
                delta = wait;
                due = Some(DueAxis(self.axis_ref(i)));
            }
        }
        // 同刻行动权与插入回答分开仲裁。敌方解锁会释放积压请求，单纯到期或恢复轮次计时
        // 仍沿用本次回答，换轮时再由 CycleStart 开放新窗口。
        let mut next = match due {
            Some(axis) => Next::Act(axis),
            None if delta == enemy_unlock => Next::Boundary,
            None => Next::Continue,
        };
        if let Some(wait) = self.form_wait()?.filter(|&wait| wait <= delta) {
            delta = wait;
            next = Next::Boundary;
        }
        self.advance_form(delta);
        self.timeline.advance(delta)?;
        let clamp_ties = (unit_first && delta == cycle) || enemy_locked || cycle_locked;
        for &i in self.field.axes() {
            let axis = &mut self.axes[i];
            if (cycle_locked && i == COUNTDOWN) || !axis.can_advance(&self.units, enemy_locked) {
                continue;
            }
            axis.remaining = if clamp_ties && axis.remaining / axis.speed <= delta {
                0.
            } else {
                (axis.remaining - delta * axis.speed).max(0.)
            };
        }
        self.cycle_suspension.elapse(delta);
        self.enemy_timeline_suspension.elapse(delta);
        if enemy_locked && !self.enemy_timeline_suspension.active() {
            trace!(
                self,
                "enemy_timeline_suspension_end",
                TraceAxis(COUNTDOWN),
                None
            );
        }

        // 同刻先结清到期效果，再让会话重查行动权、候选与轮次边界。
        let expired = self.settle_timers(enemy_locked)?;
        let notified = self.notify_elapsed(delta)?;
        Ok(expired.unwrap_or(if notified { Next::Boundary } else { next }))
    }

    pub(in crate::engine) fn summon_snapshots(&self) -> Vec<SummonAxisResult> {
        self.summons
            .iter()
            .map(|summon| {
                let axis = &self.axes[summon.axis];
                let EventId::Axis(id) = axis.id() else {
                    unreachable!("summon has a named axis")
                };
                SummonAxisResult {
                    id: id.clone(),
                    owner: self.public_ids.unit(axis.unit()),
                    speed: axis.speed,
                    remaining_distance: axis.remaining,
                    present: axis.active(&self.units),
                    modifiers: self
                        .modifier_index
                        .states(&summon.modifiers, &self.public_ids),
                }
            })
            .collect()
    }
}
