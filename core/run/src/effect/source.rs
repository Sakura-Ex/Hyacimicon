//! 运行中保留每个来源的持续贡献。重建事件索引时保留计数，跳过首次发放和已安排的任务。
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// 规则的提供者。同定义多次登场或重复穿戴时，用 [EffectHandle] 区分本局实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectSource {
    /// 本局已获得的投资。
    Investment(crate::InvestmentId),
    /// 实际生效的环境，蓝海使用转入后的编号。
    Environment(crate::environment::EnvironmentId),
    /// 购买时确认的阿哈神迹。重复购买分别登记。
    Miracle(crate::Miracle),
    /// 主角光环的定义 ID。
    Spotlight(u32),
    /// 本局装备的实例 ID。
    Equipment(u32),
    /// 本次买入开拓商店属性的商品编号，重复购买使用独立句柄。
    TrailblazeGood(u32),
    /// 本局羁绊目录中的条目。
    Trait(crate::TraitId),
    /// 已确认解锁的优势布局条目。
    Advantage(u32),
}

impl From<crate::InvestmentId> for EffectSource {
    fn from(id: crate::InvestmentId) -> Self {
        Self::Investment(id)
    }
}

/// 同一局面中一批效果的登记编号。分叉保留分叉前的编号，分叉后新增的编号只在本分支使用。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct EffectHandle {
    index: usize,
    instance: u64,
}

impl EffectHandle {
    fn new(index: usize) -> Self {
        // 分叉后同一登记位置可能出现两个不同实例，不能仅凭数组下标启停。
        static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(1);
        Self {
            index,
            instance: NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl std::fmt::Debug for EffectHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("EffectHandle").field(&self.index).finish()
    }
}

/// 只读的来源记录。停用只影响持续规则，已发放的收益和已排程的独立任务保留。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectRecord {
    /// 局内登记编号。
    pub handle: EffectHandle,
    /// 提供这些效果的定义或实例。
    pub source: EffectSource,
    /// 当前是否参与事件监听与规则计算。
    pub active: bool,
}

/// 持续规则的有效状态。是否持有某枚光环及其难度由光环位独立决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum EffectStatus {
    Active,
    /// 手动暂停。恢复时沿用原计数。
    Suspended,
    /// 同一角色的新光环暂时覆盖此来源。解除覆盖时保留原先的暂停或到期状态。
    Suppressed,
    /// 限期效果已经兑现，仍可占据光环位并被重选。
    Expired,
    /// 已移除，保留登记历史。
    Retired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lifetime {
    Active,
    Suspended,
    Expired,
    Retired,
}

#[derive(Clone, Copy)]
enum Change {
    Enable(bool),
    Cover(bool),
    Expire,
    Retire,
}

#[derive(Clone, Debug)]
pub(super) struct Registration {
    handle: EffectHandle,
    source: EffectSource,
    rules: Vec<Contribution>,
    lifetime: Lifetime,
    covered: bool,
}

impl Registration {
    fn status(&self) -> EffectStatus {
        match self.lifetime {
            Lifetime::Retired => EffectStatus::Retired,
            _ if self.covered => EffectStatus::Suppressed,
            Lifetime::Active => EffectStatus::Active,
            Lifetime::Suspended => EffectStatus::Suspended,
            Lifetime::Expired => EffectStatus::Expired,
        }
    }
    fn record(&self) -> EffectRecord {
        EffectRecord {
            handle: self.handle,
            source: self.source,
            active: self.status() == EffectStatus::Active,
        }
    }

    fn transition(&mut self, change: Change) -> bool {
        if self.lifetime == Lifetime::Retired {
            return false;
        }
        match change {
            Change::Enable(true) if self.covered || self.lifetime == Lifetime::Expired => {
                return false;
            }
            Change::Enable(false) if self.lifetime == Lifetime::Expired => return true,
            Change::Enable(enabled) => {
                self.lifetime = if enabled {
                    Lifetime::Active
                } else {
                    Lifetime::Suspended
                }
            }
            Change::Cover(covered) => self.covered = covered,
            Change::Expire | Change::Retire => {
                self.lifetime = match change {
                    Change::Retire => Lifetime::Retired,
                    _ => Lifetime::Expired,
                };
                self.rules.clear();
            }
        }
        true
    }
}

#[derive(Clone, Debug)]
struct Contribution {
    rule: Effect,
    // 同一条规则在登记时连续分配变量。重建时沿用同一段槽位，避开首次发奖分配的计时器。
    counters: variables::VariableCursor,
}

impl RunState {
    /// 按本局登记顺序读取来源和生效状态。查询保留所有计数与待发收益。
    pub fn effect_records(&self) -> impl ExactSizeIterator<Item = EffectRecord> + '_ {
        self.effects.sources.iter().map(Registration::record)
    }

    /// 查询本局来源的具体状态。其他分支独立登记的编号返回 None。
    pub fn effect_status(&self, handle: EffectHandle) -> Option<EffectStatus> {
        self.registration(handle).map(Registration::status)
    }

    fn registration(&self, handle: EffectHandle) -> Option<&Registration> {
        self.effects
            .sources
            .get(handle.index)
            .filter(|entry| entry.handle == handle)
    }

    // 被覆盖时保留原有的暂停或到期状态。只读试算恢复覆盖后的效果。
    pub(crate) fn active_if_uncovered(&self, handle: EffectHandle) -> bool {
        self.registration(handle)
            .is_some_and(|entry| entry.lifetime == Lifetime::Active)
    }

    pub(crate) fn retire_effect(&mut self, handle: EffectHandle) {
        self.change_effect(handle, Change::Retire);
    }

    pub(crate) fn expire_effect(&mut self, handle: EffectHandle) {
        self.change_effect(handle, Change::Expire);
    }

    pub(crate) fn suppress_effect(&mut self, handle: EffectHandle, covered: bool) {
        self.change_effect(handle, Change::Cover(covered));
    }

    /// 当前局面中该批持续效果是否仍生效。编号须来自本局。
    pub fn effect_active(&self, handle: EffectHandle) -> bool {
        self.effect_status(handle) == Some(EffectStatus::Active)
    }

    /// 交易已完成即时结算。此处只登记监听、修正、替换并处理首次登记时的动作。
    pub(crate) fn bind_effects<'a>(
        &mut self,
        source: EffectSource,
        effects: impl IntoIterator<Item = &'a Effect>,
    ) -> EffectHandle {
        let handle = EffectHandle::new(self.effects.sources.len());
        let record = EffectRecord {
            handle,
            source,
            active: true,
        };
        let mut rules = Vec::new();
        for &rule in effects {
            if !matches!(rule, Effect::On(_) | Effect::Modify(_) | Effect::Replace(_)) {
                continue;
            }
            let state = &mut self.effects;
            let counters = state.vars.cursor();
            Arc::make_mut(&mut state.bindings)
                .compile(record, rule, |initial| state.vars.declare(initial));
            rules.push(Contribution { rule, counters });
            self.on_install(rule);
        }
        Arc::make_mut(&mut self.effects.sources).push(Registration {
            handle,
            source,
            rules,
            lifetime: Lifetime::Active,
            covered: false,
        });
        handle
    }

    // 首次登记产生的资源变更和独立任务只执行一次。重建索引时不会调用这里。
    fn on_install(&mut self, rule: Effect) {
        use Effect::{On, Replace};
        use Trigger::*;
        match rule {
            On(AfterNodes(nodes, reward)) => {
                self.effects.schedule(nodes, Expiration::Grant(reward))
            }
            On(LevelEquipment(level, id)) => {
                if self.shop_level() >= level {
                    self.grant_equipment(id)
                } else {
                    self.effects.timed.levels.push((level, id))
                }
            }
            On(LevelGold { level, gold }) if self.shop_level() < level => {
                self.effects.timed.gold_levels.push((level, gold))
            }
            On(OwnedCopies { .. }) => self.check_ownership(None),
            On(NextRewardCrystal(id)) => self.effects.pending.crystals.push(id),
            On(PlaneShop { .. }) => self.effects.pending.open_shop = true,
            On(ExpireRefreshes(seconds)) => {
                self.effects.pending.expiry =
                    Some(self.effects.vars.declare(u32::from(seconds) * 1000))
            }
            On(ExpireEmployees) => self.effects.pending.employees = true,
            Replace(Replacement::ShopLock { nodes, gold }) => {
                self.effects.schedule(nodes, Expiration::Unlock(gold))
            }
            Replace(Replacement::BenchLimit {
                nodes,
                seats,
                items,
            }) => self.limit_bench(nodes, seats, items),
            Replace(Replacement::Dissolve(_) | Replacement::FuseEquipment) => {
                self.apply_equipment_rules()
            }
            Effect::Modify(Modifier::Population(_)) => self.sync_field_slots(),
            Replace(Replacement::TraitCap(_)) => self.refresh_trait_thresholds(),
            Replace(Replacement::LevelCap(level)) => {
                self.enforce_level_cap(self.effects.shop().level_cap.unwrap_or(level))
            }
            _ => {}
        }
    }

    /// 在局面试算中切换同一实例的持续规则。编号不存在或来自另一个分支的独立登记时返回 false。
    ///
    /// 已撤销、到期或仍被覆盖的效果无法手动启用。仅使用本局 [Self::effect_records] 提供的编号。重复设置保留进度。停用期间按事件计数的
    /// 监听暂停，已排程的节点奖励和已发放的限时次数仍按期兑现或到期。重新启用会立即应用更低的商店等级上限。
    /// 玩家动作由各玩法校验，实际对局应通过会话提交选择。
    pub fn set_effect_active(&mut self, handle: EffectHandle, active: bool) -> bool {
        self.change_effect(handle, Change::Enable(active))
    }

    // 保留同一批变量。只有参与监听的规则改变或终止时才重建绑定。
    fn change_effect(&mut self, handle: EffectHandle, change: Change) -> bool {
        let state = &mut self.effects;
        let Some(entry) = state
            .sources
            .get(handle.index)
            .filter(|e| e.handle == handle)
        else {
            return false;
        };
        let before = entry.record();
        let entry = &mut Arc::make_mut(&mut state.sources)[handle.index];
        let old_count = entry.rules.len();
        if !entry.transition(change) {
            return false;
        }
        let after = entry.record();
        if after.active == before.active && old_count == entry.rules.len() {
            return true;
        }
        self.rebuild_bindings();
        if before.active != after.active && matches!(before.source, EffectSource::Spotlight(_)) {
            self.sync_spotlight_effect(handle, after.active);
        }
        true
    }

    fn rebuild_bindings(&mut self) {
        let state = &mut self.effects;
        let mut bindings = Bindings::default();
        for entry in state.sources.iter() {
            for rule in &entry.rules {
                let mut counters = rule.counters;
                bindings.compile(entry.record(), rule.rule, |_| counters.take());
            }
        }
        let previous_cap = state.shop().level_cap;
        let previous_trait_cap = state.trait_cap();
        let population_changed =
            state.bindings.modifiers.population != bindings.modifiers.population;
        let changed = (state.dissolution().is_none() && bindings.modifiers.dissolution.is_some())
            || (!state.fusion() && bindings.modifiers.fusion);
        state.bindings = Arc::new(bindings);
        let trait_cap_changed = previous_trait_cap != state.trait_cap();
        if let Some(level) = state.shop().level_cap
            && previous_cap.is_none_or(|n| level < n)
        {
            self.enforce_level_cap(level);
        }
        if changed {
            self.apply_equipment_rules();
        }
        if population_changed {
            self.sync_field_slots();
        }
        if trait_cap_changed {
            self.refresh_trait_thresholds();
        }
    }
}
