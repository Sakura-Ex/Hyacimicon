//! 战斗拥有的可变状态、运行时实例和开场初始化。
mod dynamic;
mod field;
use crate::model::performers::ResourceId;
mod memosprites;
mod status_links;
use super::*;
use field::FieldIndex;
use memosprites::HpInheritance;

type ElementProfiles = std::collections::BTreeMap<String, crate::elements::ElementProfile>;

fn has_finite_wait(distance: f64, speed: f64) -> bool {
    speed.is_finite() && speed > 0.0 && (distance / speed).is_finite()
}

/// 忆灵的入场能量可以超过基础上限，须按继承后的上限判断。
fn valid_initial_energy(unit: &Unit, effective_max: f64) -> bool {
    unit.max_energy >= 0.0
        && effective_max.is_finite()
        && (0.0..=effective_max).contains(&unit.initial_energy)
}

pub(super) fn validate_action_energy(id: &str, actions: &[Action]) -> Result<(), String> {
    for action in actions {
        for (field, value) in [
            ("energy_cost", action.energy_cost),
            ("energy_gain", action.energy_gain),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!(
                    "{field} for unit {:?} action {:?} must be finite and non-negative",
                    id, action.id
                ));
            }
        }
    }
    Ok(())
}

/// 分派事件前固定攻击统计，嵌套攻击结束后恢复原值。
#[derive(Clone, Copy, Default)]
pub(super) struct AttackSnapshot {
    pub(super) id: u64,
    pub(super) segment_index: u32,
    pub(super) hit_index: u32,
    pub(super) target_count: usize,
    pub(super) damage_total: f64,
    pub(super) toughness_loss: f64,
}

/// 收尾责任由动作、显式实例或旧式手动标记中的一方承担。
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) enum AttackBoundary {
    #[default]
    Action,
    Instance,
    /// 旧式作用域尚未执行手动标记，退出时不自动收尾。
    Legacy,
    Manual,
}

/// 嵌套攻击整帧保存和恢复。攻击编号计数器属于整场战斗，独立保存在 State。
#[derive(Clone, Default)]
pub(super) struct AttackFrame {
    /// 前台攻击在命中时见到的敌方状态。击杀转移和收尾回调不能倒改本次命中。
    pub(super) hit_modifiers: Vec<ModifierId>,
    /// 同时监听分组和完整攻击时，保留先前分组命中过的状态。
    pub(super) prior_hit_modifiers: Vec<ModifierId>,
    pub(super) owner: Option<usize>,
    pub(super) depth: u32,
    pub(super) snapshot: Option<AttackSnapshot>,
    /// 攻击开启时的主目标。分段选敌只改变后续效果的当前绑定。
    pub(super) original_target: Option<usize>,
    /// 完整攻击保留起始目标的命中记录。每组单独记录最后实际命中的主目标。
    pub(super) original_hit: bool,
    pub(super) group_primary_hit: Option<usize>,
    /// 分组结束事件可多次派发，完整攻击在尾部效果前或动作结束时只结算一次。
    pub(super) completed: bool,
    /// 兼容先削韧、后以首次伤害开启隐式攻击的动作。
    pub(super) opening_toughness_loss: f64,
    pub(super) in_segment: bool,
    /// 此帧由施放者的搭档执行。后续段仅在原出手实例仍可行动时继续。
    pub(super) linked: bool,
    pub(super) boundary: AttackBoundary,
    /// 首次命中顺序。收尾回调仅能在末尾追加，恢复时截去临时追加的部分。
    pub(super) targets: Vec<usize>,
    /// 破盾之前可能已经命中，首次实际损血单独记录。
    pub(super) hp_loss_targets: Vec<usize>,
    /// 动作直接攻击已通知的目标。实际受击前可能退场，故与命中名单分开。
    pub(super) announced_targets: Vec<usize>,
    /// 有受击监听时按首次命中顺序累计各目标本组原伤害。
    pub(super) segment_targets: Option<Vec<(usize, f64)>>,
    /// 本组首次受击前的（持盾者、施加者、盾编号），破盾不改写快照。
    pub(super) hit_shields: Vec<(usize, usize, u32)>,
    /// 旧式手动收尾可在同一攻击编号下重复，前台两类通知各自只派发一次。
    pub(super) front_character_notified: bool,
    pub(super) insert_hit: bool,
    /// 已结束各组的追击标记，供完整攻击监听器读取。
    pub(super) any_insert_hit: bool,
    pub(super) front_target_notified: bool,
    /// 逐人展开选人组时保留最低生命比例候选。独立攻击使用自己的名单。
    pub(super) guard_candidate: Option<usize>,
    pub(super) guard_offered: bool,
    pub(super) guarded_target: Option<usize>,
    /// AfterAttack 回调期间原始名单占据的前缀长度，含零目标的攻击。
    pub(super) finished_len: Option<usize>,
}

impl AttackFrame {
    pub(super) fn hit_primary(&self) -> Option<usize> {
        if self.completed {
            self.original_target.filter(|_| self.original_hit)
        } else {
            self.group_primary_hit
        }
    }

    pub(super) fn is_current(&self, actor: usize, depth: u32) -> bool {
        self.depth == depth && self.owner == Some(actor)
    }

    pub(super) fn insert_target(&mut self, target: usize) -> bool {
        if self.targets.contains(&target) {
            return false;
        }
        self.targets.push(target);
        true
    }

    /// 普通动作复用两份名单的容量，嵌套攻击已经在退出时恢复外层。
    pub(super) fn clear_action(&mut self) {
        debug_assert!(self.depth == 0 && !self.in_segment && self.finished_len.is_none());
        self.owner = None;
        self.snapshot = None;
        self.original_target = None;
        self.original_hit = false;
        self.group_primary_hit = None;
        self.completed = false;
        self.insert_hit = false;
        self.any_insert_hit = false;
        self.opening_toughness_loss = 0.;
        self.guard_candidate = None;
        self.guard_offered = false;
        self.guarded_target = None;
        self.boundary = AttackBoundary::Action;
        self.targets.clear();
        self.hp_loss_targets.clear();
        self.announced_targets.clear();
        self.hit_shields.clear();
        self.hit_modifiers.clear();
        self.prior_hit_modifiers.clear();
        if let Some(segment) = &mut self.segment_targets {
            segment.clear();
            self.front_character_notified = false;
            self.front_target_notified = false;
        }
    }
}

/// 选人时固定中心和序号。中心退场后，后续目标仍沿用原格。
#[derive(Clone, Copy)]
pub(super) struct TargetFrame {
    pub(super) primary: Option<usize>,
    /// 当前选人以动作主目标为中心。遍历全体或随机选人即使落在同一单位也不继承。
    pub(super) from_primary: bool,
    pub(super) anchor: Option<BattlePosition>,
    pub(super) target_index: usize,
    pub(super) hit_index: Option<usize>,
    pub(super) bounce: Option<BounceFrame>,
}

#[derive(Clone, Copy)]
pub(super) struct BounceFrame {
    /// 逐段扩散使用落点原格，直接伤害的参照仍由 TargetFrame 保存。
    pub(super) landing: usize,
    pub(super) anchor: Option<BattlePosition>,
    pub(super) index: u8,
    pub(super) previous_hits: u8,
    pub(super) repeat_factor: f64,
}

/// 角色和独立事件共用的只读视图，动作和效果由场景持有。
#[derive(Clone)]
pub(super) struct UnitSpec<'a> {
    pub(super) id: &'a str,
    pub(super) stats: &'a Stats,
    pub(super) actions: ActionTable<'a>,
    pub(super) max_energy: f64,
    pub(super) revival: Option<&'a Revival>,
}

/// 建场时将参演者的动态余额绑定到本人资源编号，其他动态余额沿用场景键。
#[derive(Clone, Copy)]
pub(super) enum BalanceStorage<'a> {
    Direct(f64),
    Dynamic(&'a str),
    Bound(ResourceId),
}

/// 入场时绑定施放条件。动作权限、表达式和观测均从同一存储位置读取余额。
#[derive(Clone, Copy)]
pub(super) struct UltimateBalance<'a> {
    pub(super) storage: BalanceStorage<'a>,
    maximum: f64,
    promoted_maximum: Option<f64>,
    threshold: f64,
    cost: Option<f64>,
    form: Option<&'a UltimateForm>,
    form_modifier: Option<ModifierId>,
}

impl<'a> UltimateBalance<'a> {
    pub(super) fn dynamic_key(&self) -> Option<&'a str> {
        match self.storage {
            BalanceStorage::Direct(_) | BalanceStorage::Bound(_) => None,
            BalanceStorage::Dynamic(key) => Some(key),
        }
    }

    pub(super) fn amount(&self, unit: &CombatUnit<'_>) -> f64 {
        match self.storage {
            BalanceStorage::Direct(value) => value,
            BalanceStorage::Dynamic(key) => unit
                .dynamic_values
                .get(key)
                .copied()
                .expect("validated resource"),
            BalanceStorage::Bound(id) => unit.dynamic_values[id],
        }
    }

    /// 上限按写入时的提拔状态选择，状态变化本身不触发写入。
    pub(super) fn clamp(&self, value: f64, promoted: impl FnOnce() -> bool) -> f64 {
        let max = self
            .promoted_maximum
            .filter(|_| promoted())
            .unwrap_or(self.maximum);
        value.clamp(0., max)
    }

    /// 仅在通过门槛检查后调用一次。无费用的终结技由角色效果决定何时清算。
    pub(super) fn spend(&mut self) -> Option<f64> {
        let BalanceStorage::Direct(amount) = &mut self.storage else {
            return None;
        };
        let cost = self.cost?;
        *amount -= cost;
        Some(cost)
    }

    fn active_form(&self, unit: &CombatUnit<'_>) -> Option<&UltimateForm> {
        self.form.filter(|_| {
            self.form_modifier
                .is_some_and(|id| unit.modifiers.contains(id))
        })
    }

    pub(super) fn threshold(&self, unit: &CombatUnit<'_>) -> f64 {
        match self.form {
            Some(form) if self.active_form(unit).is_none() => form.initial_threshold,
            _ => self.threshold,
        }
    }

    fn allows(&self, unit: &CombatUnit<'_>, action: &Action) -> bool {
        let Some(form) = self.form else {
            return true;
        };
        match action.kind {
            ActionKind::Basic => {
                (action.id == form.enhanced_basic) == self.active_form(unit).is_some()
            }
            ActionKind::Skill => self.active_form(unit).is_none(),
            _ => true,
        }
    }
}

/// 每个入场实例独立维护击破与资源，主行动条可为空。
#[derive(Clone)]
pub(super) struct CombatUnit<'a> {
    pub(super) spec: UnitSpec<'a>,
    pub(super) form_owner: Option<usize>,
    pub(super) phase: u32,
    pub(super) max_toughness: Option<f64>,
    /// 入场或直接设定的速度，不含活动状态。
    pub(super) unmodified_speed: f64,
    pub(super) axis: Option<usize>,
    /// 入场时确定格号，敌人补位或换波退场后清空。
    pub(super) position: Option<BattlePosition>,
    pub(super) toughness_broken: bool,
    /// 是否属于我方。
    pub(super) ally: bool,
    /// 当前生命值。
    pub(super) hp: f64,
    pub(super) health: crate::expression::HealthValues,
    /// 含最新继承值的生命上限，退场后保留最后一次同步的数值。
    hp_basis: f64,
    converted_hp: f64,
    /// 当前阶段已占据的生命上限比例，按运行实例保存。
    pub(super) occupied_hp: f64,
    pub(super) shields: shield::ShieldBook,
    /// 当前能量。
    pub(super) energy: f64,
    pub(super) ultimate_resource: Option<UltimateBalance<'a>>,
    /// 单位当前韧性或按单位关联的初始韧性。
    pub(super) toughness: f64,
    /// 单位持久变量表或按单位关联的初始变量。
    pub(super) dynamic_values: dynamic::DynamicValues,
    /// 只绑定到实际持有者，写入与伤害缓存共用同一组规则。
    pub(super) value_rules: &'static [DynamicValueRule],
    pub(super) amplification: Option<&'a dyn crate::model::performers::registration::Amplification>,
    /// 当前施放期间借用的专属面板。
    pub(super) borrowed: Option<Box<AhaBonuses>>,
    /// 当前活动属性状态。
    pub(super) modifiers: ModifierBook<'a>,
    /// 本场剩余即时复活次数。
    pub(super) revivals_left: u8,
    pub(super) absent: bool,
    /// 归零后等待保命结算。恢复或进入无法战斗即清除，避免嵌套伤害重复结算。
    pub(super) pending_zero: bool,
    /// Most recent photo mark, stored by runtime instance.
    pub(super) reporter_killer: Option<usize>,
}

impl<'a> CombatUnit<'a> {
    /// 初始布阵和动态入场均在登记前解析终结技形态所需的状态编号。
    fn bind_form_modifier(&mut self, index: &super::modifier_index::ModifierIndex<'_>) {
        if let Some(balance) = &mut self.ultimate_resource {
            balance.form_modifier = balance.form.and_then(|form| index.resolve(&form.modifier));
        }
    }

    /// 按所属类型的初始配置建立独立运行状态。
    fn new(unit: &'a Unit, ally: bool, position: BattlePosition, mechanics: &'a Mechanics) -> Self {
        let spec = UnitSpec {
            id: &unit.id,
            stats: &unit.stats,
            actions: ActionTable::new(&unit.actions),
            max_energy: unit.max_energy,
            revival: unit.revival.as_ref(),
        };
        let mut instance = Self::from_spec(
            spec,
            ally,
            position,
            unit.initial_hp,
            unit.initial_energy,
            mechanics,
        );
        instance.ultimate_resource =
            mechanics
                .resources
                .get(&unit.id)
                .map(|rule| UltimateBalance {
                    storage: rule.dynamic_key.as_deref().map_or(
                        BalanceStorage::Direct(rule.initial),
                        BalanceStorage::Dynamic,
                    ),
                    maximum: rule.maximum,
                    promoted_maximum: rule.promoted_maximum,
                    threshold: rule.threshold,
                    cost: rule.cost,
                    form: mechanics.resource_forms.get(&unit.id),
                    form_modifier: None,
                });
        instance
    }

    #[cfg(feature = "diagnostics")]
    pub(super) fn request_balance(&self, kind: RequestKind) -> f64 {
        match (kind, self.ultimate_resource) {
            (RequestKind::Ultimate | RequestKind::FreeUltimate, Some(balance)) => {
                balance.amount(self)
            }
            _ => self.energy,
        }
    }

    fn enemy(unit: &'a Unit, slot: usize, mechanics: &'a Mechanics) -> Self {
        Self::new(
            unit,
            false,
            BattlePosition::Line {
                row: BattleRow::Front,
                slot,
            },
            mechanics,
        )
    }

    /// 独立事件使用一个无资源消耗的追加动作。
    pub(super) fn auxiliary(
        id: &'a str,
        stats: &'a Stats,
        action: &'a Action,
        index: usize,
        mechanics: &Mechanics,
    ) -> Self {
        let spec = UnitSpec {
            id,
            stats,
            actions: ActionTable::new(std::slice::from_ref(action)),
            max_energy: 0.0,
            revival: None,
        };
        // 保留独立事件作为邻位选择中心时的原有行内序号。
        let row = mechanics.ally_row(index);
        let slot = (0..index).filter(|&i| mechanics.ally_row(i) == row).count();
        Self::from_spec(
            spec,
            true,
            BattlePosition::Line { row, slot },
            0.0,
            0.0,
            mechanics,
        )
    }

    pub(super) fn from_spec(
        spec: UnitSpec<'a>,
        ally: bool,
        position: BattlePosition,
        hp: f64,
        energy: f64,
        mechanics: &Mechanics,
    ) -> Self {
        Self {
            form_owner: None,
            hp_basis: spec.stats.max_hp,
            converted_hp: 0.,
            phase: 1,
            max_toughness: mechanics.max_toughness.get(spec.id).copied(),
            occupied_hp: 0.,
            health: crate::expression::HealthValues {
                initial_max_hp: spec.stats.max_hp,
                max_hp: spec.stats.max_hp,
                recoverable_hp_cap: spec.stats.max_hp,
                accumulated_hp_loss: 0.0,
            },
            unmodified_speed: spec.stats.speed,
            axis: None,
            position: Some(position),
            toughness_broken: spec.stats.toughness_broken,
            ally,
            hp,
            shields: Default::default(),
            energy,
            ultimate_resource: None,
            toughness: mechanics.toughness.get(spec.id).copied().unwrap_or(0.0),
            dynamic_values: mechanics
                .dynamic_values
                .get(spec.id)
                .cloned()
                .unwrap_or_default()
                .into(),
            value_rules: &[],
            amplification: None,
            borrowed: None,
            modifiers: ModifierBook::default(),
            revivals_left: spec.revival.map_or(0, |r| r.charges),
            spec,
            absent: false,
            pending_zero: false,
            reporter_killer: None,
        }
    }

    /// 新阶段按自己的生命上限折算占据量。普通换波和补位从下限开始。
    fn initialize_occupation(
        &mut self,
        rule: &HpOccupation,
        history: &[Self],
    ) -> Result<(), String> {
        if rule.excluded.contains(self.spec.id) {
            return Ok(());
        }
        let mut ratio = rule.minimum;
        if let Some(previous) = rule.previous_phase.get(self.spec.id) {
            let prior = history
                .iter()
                .find(|u| !u.ally && u.spec.id == previous.as_str() && !u.alive())
                .ok_or_else(|| format!("missing completed enemy phase {previous:?}"))?;
            ratio = prior.retained_occupation(rule);
        }
        if ratio > 0. {
            self.occupied_hp = ratio;
            self.refresh_hp_limits()?;
        }
        Ok(())
    }

    fn retained_occupation(&self, rule: &HpOccupation) -> f64 {
        (self.occupied_hp * rule.phase_retention).clamp(rule.minimum, rule.phase_limit)
    }

    /// 占据与其他回复限制分别计算，取较低的可回复上限。
    pub(super) fn apply_occupation_cap(&mut self) {
        let cap = self.health.max_hp * (1. - self.occupied_hp);
        self.health.recoverable_hp_cap = self.health.recoverable_hp_cap.min(cap);
        self.hp = self.hp.min(self.health.recoverable_hp_cap);
    }

    /// 上限变化只截断超出部分，不产生耗血、治疗或死亡事件。
    pub(super) fn refresh_hp_limits(&mut self) -> Result<(), String> {
        let base = self.hp_basis;
        let initial = self.health.initial_max_hp;
        let ratio = self.modifiers.delta(Property::MaxHpRatio)?;
        let flat = self.modifiers.delta(Property::MaxHpFlat)? + self.converted_hp;
        let reduction = self.modifiers.delta(Property::RecoverableHpReduction)?;
        // 自身百分比和可回复上限扣减始终以入场上限为基数。
        let maximum = if base == initial {
            initial * (1.0 + ratio) + flat
        } else {
            base + initial * ratio + flat
        };
        let maximum = finite(maximum, "modified max HP")?;
        if maximum <= 0.0 {
            return Err(format!(
                "nonpositive modified max HP for {:?}",
                self.spec.id
            ));
        }
        self.health.max_hp = maximum;
        self.health.recoverable_hp_cap =
            finite(maximum - initial * reduction, "recoverable HP cap")?.max(1.0);
        self.apply_occupation_cap();
        Ok(())
    }

    pub(super) fn alive(&self) -> bool {
        self.hp > 0.0 && !self.absent
    }

    pub(super) fn on_row(&self, row: BattleRow) -> bool {
        matches!(self.position, Some(BattlePosition::Line { row: current, .. }) if current == row)
    }

    // 复用上一轮的键和字符串，数值、层数和剩余时间始终按当前实例重写。
    fn refresh_snapshot_lists(
        &self,
        previous: &mut UnitResult,
        index: &super::modifier_index::ModifierIndex<'_>,
    ) {
        self.dynamic_values.snapshot(&mut previous.dynamic_values);
        let active = &self.modifiers.instances;
        let states = &mut previous.modifiers;
        if active.is_empty() {
            states.clear();
            return;
        }
        states.truncate(active.len());
        for (old, current) in states.iter_mut().zip(active) {
            let state = current.state;
            index[state.id].name.clone_into(&mut old.id);
            state.source.clone_into(&mut old.source);
            old.stacks = state.stacks;
            old.remaining_ticks = state.remaining_ticks;
        }
        states.extend(
            active[states.len()..]
                .iter()
                .map(|m| index.snapshot(m.state)),
        );
    }
}
/// 选敌规则与动作的支付方式相互独立。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetPolicy {
    Normal,
    /// 交权者获得的可插入额外回合，恢复选招时保留来源。
    AssistTurn,
    /// 同一反击在队列中去重，原攻击者失效时取消。
    Counter,
    /// 同一代反击按攻击实例去重，保留同一动作内的不同攻击。
    AllyCounter {
        attack: u64,
        on_invalid: CounterFallback,
    },
    /// 优先使用原主目标，缺失或失效时从当前可选敌人中等概率重选。
    EnemyOrRandom,
}

#[derive(Clone)]
/// 完整动作结束后等待调度的插入请求。
pub(super) struct Pending {
    /// 本场执行者索引或回放中的执行者 ID。
    pub(super) actor: usize,
    /// 本次请求的调度方式。
    pub(super) kind: RequestKind,
    pub(super) summon: Option<SummonId>,
    /// 可选动作标识或该执行者动作列表中的索引。
    pub(super) action: Option<ActionId>,
    /// 登记时的主目标实例，可能已经退场。
    pub(super) primary_target: Option<usize>,
    pub(super) target_policy: TargetPolicy,
}

/// 自然回合在插入期间保留当前轴位和选招进度。
#[derive(Clone, Copy)]
pub(super) enum NaturalTurn {
    Selecting(usize),
    Resolving(usize),
}
impl NaturalTurn {
    pub(super) fn axis(self) -> usize {
        match self {
            Self::Selecting(axis) | Self::Resolving(axis) => axis,
        }
    }
}

enum ReadyRequest {
    Turn(usize),
    Action,
}

/// 额外回合优先，随后按入队顺序执行追击和额外战技。
#[derive(Clone, Default)]
pub(super) struct PendingQueue {
    turns: std::collections::VecDeque<Pending>,
    direct_actions: std::collections::VecDeque<Pending>,
}

impl PendingQueue {
    pub(super) const LIMIT: usize = 10_000;

    pub(super) fn push(&mut self, request: Pending) {
        match request.kind {
            RequestKind::Ultimate | RequestKind::FreeUltimate | RequestKind::ExtraTurn => {
                self.turns.push_back(request)
            }
            RequestKind::FollowUp | RequestKind::ExtraSkill | RequestKind::EmergencyHeal => {
                self.direct_actions.push_back(request)
            }
        }
    }

    pub(super) fn len(&self) -> usize {
        self.turns.len() + self.direct_actions.len()
    }

    pub(super) fn has_ultimate(&self, actor: usize) -> bool {
        self.turns
            .iter()
            .any(|p| p.actor == actor && p.kind == RequestKind::Ultimate)
    }
    pub(super) fn has_follow_up(&self, actor: usize, action: ActionId) -> bool {
        self.direct_actions.iter().any(|p| {
            p.kind == RequestKind::FollowUp
                && p.actor == actor
                && p.summon.is_none()
                && p.action == Some(action)
        })
    }

    pub(super) fn duplicate(&self, request: &Pending) -> bool {
        use TargetPolicy::{AllyCounter, Counter};
        match request.target_policy {
            _ if request.kind == RequestKind::EmergencyHeal => self
                .direct_actions
                .iter()
                .any(|p| p.kind == RequestKind::EmergencyHeal && p.actor == request.actor),
            Counter | AllyCounter { .. } => self.direct_actions.iter().any(|p| {
                p.actor == request.actor
                    && p.action == request.action
                    && match (p.target_policy, request.target_policy) {
                        (Counter, Counter) => true,
                        (AllyCounter { attack: a, .. }, AllyCounter { attack: b, .. }) => a == b,
                        _ => false,
                    }
            }),
            _ if request.kind == RequestKind::FreeUltimate => self.turns.iter().any(|p| {
                p.kind == RequestKind::FreeUltimate
                    && p.actor == request.actor
                    && p.action == request.action
            }),
            _ => request.kind == RequestKind::Ultimate && self.has_ultimate(request.actor),
        }
    }
}

/// A free action that retains the defeated runtime owner and lethal source.
#[derive(Clone)]
pub(super) struct PendingDeathRattle {
    pub(super) owner: usize,
    pub(super) action: ActionId,
    pub(super) source: usize,
}

/// Runtime participants of the current instance-owned reaction.
#[derive(Clone)]
pub(super) enum Reaction {
    Guard,
    HpLoss {
        recipient: usize,
    },
    Prevention {
        recipient: usize,
        form_heal: Option<f64>,
    },
    Received {
        recipient: usize,
        source: Source,
    },
    FrontAttacked,
    DeathRattle {
        recipient: usize,
        source: Source,
    },
}
/// 同一事件分别索引触发和到期，链尾使用监听器总数。
#[derive(Clone, Copy)]
pub(super) struct EventHooks {
    pub(super) first: usize,
    pub(super) expiry: usize,
    pub(super) ticks_modifiers: bool,
}

impl EventHooks {
    pub(super) fn active(self, end: usize) -> bool {
        self.first < end || self.expiry < end || self.ticks_modifiers
    }
}

/// 单位按场景 ID 匹配当前实例，传统召唤物按本场登记的轴位绑定。
#[derive(Clone, Copy)]
pub(super) enum HookOwner {
    UnitById,
    Summon(SummonId),
}

/// 一条监听规则在本场的剩余次数与寿命。
#[derive(Clone)]
pub(super) struct Hook<'a> {
    /// 场景中的只读触发条件与效果。
    pub(super) spec: &'a Trigger,
    pub(super) source_name: Option<EventNameId>,
    pub(super) owner: HookOwner,
    pub(super) next: usize,
    pub(super) next_expiry: usize,
    /// 召唤轴的时钟，或每个单位实例入场时使用的初值。
    pub(super) clock: HookClock,
    /// 按运行时下标独立计时，补位和跨波次均使用新下标。
    pub(super) instance_clocks: std::collections::BTreeMap<usize, HookClock>,
}

#[derive(Clone, Copy)]
pub(super) struct HookClock {
    /// 剩余触发次数，None 表示无限，Some(0) 表示停用。
    pub(super) remaining: Option<u32>,
    /// 剩余或初始寿命事件计数。
    pub(super) duration: u32,
}

impl HookClock {
    pub(super) fn tick(&mut self) {
        if self.remaining != Some(0) {
            self.duration -= 1;
            if self.duration == 0 {
                self.remaining = Some(0);
            }
        }
    }
}

impl<'a> Hook<'a> {
    fn index(
        mechanics: &'a Mechanics,
        names: &mut EventNames<'a>,
    ) -> Result<(Vec<Self>, [EventHooks; BattleEvent::COUNT]), String> {
        for (index, trigger) in mechanics.triggers.iter().enumerate() {
            if trigger.expires_on.is_some() && trigger.duration == 0 {
                return Err(format!(
                    "mechanics.triggers[{index}].duration must be positive when expires_on is set (owner {:?})",
                    trigger.owner
                ));
            }
        }
        let end = mechanics.triggers.len();
        let mut by_event = [EventHooks {
            first: end,
            expiry: end,
            ticks_modifiers: false,
        }; BattleEvent::COUNT];
        if !mechanics.turn_ticks_on_action.is_empty() || !mechanics.turn_ticks_on_actor.is_empty() {
            by_event[BattleEvent::ActionEnd as usize].ticks_modifiers = true;
        }
        for (id, definition) in &mechanics.modifier_definitions {
            let Some(life) = &definition.lifetime else {
                continue;
            };
            by_event[life.event as usize].ticks_modifiers = true;
            if life.ticks == 0 {
                return Err(format!(
                    "mechanics.modifier_definitions[{id:?}].lifetime.ticks must be positive"
                ));
            }
        }
        // 倒序插入链首，保证每条链按场景声明顺序执行。
        let mut hooks = Vec::with_capacity(end);
        for t in mechanics.triggers.iter().rev() {
            let index = hooks.len();
            let next = std::mem::replace(&mut by_event[t.event as usize].first, index);
            let next_expiry = t.expires_on.map_or(end, |event| {
                std::mem::replace(&mut by_event[event as usize].expiry, index)
            });
            hooks.push(Hook {
                spec: t,
                source_name: t.action.as_deref().map(|name| names.bind(name)),
                owner: HookOwner::UnitById,
                next,
                next_expiry,
                clock: HookClock {
                    remaining: (t.uses != 0).then_some(t.uses),
                    duration: t.duration,
                },
                instance_clocks: std::collections::BTreeMap::new(),
            });
        }

        Ok((hooks, by_event))
    }

    pub(super) fn clock_for(&mut self, owner: usize) -> &mut HookClock {
        if matches!(self.owner, HookOwner::Summon(_))
            || (self.spec.uses == 0 && self.spec.expires_on.is_none())
        {
            return &mut self.clock;
        }
        self.instance_clocks.entry(owner).or_insert(self.clock)
    }
}

/// 本场单位、资源、时钟、监听器和随机流的统一存储。
#[derive(Clone)]
pub(super) struct State<'a, F> {
    pub(super) form: Option<super::runtime::Form<'a>>,
    pub(super) form_actions: super::runtime::FormActions<'a>,
    pub(super) defeated_enemies: u32,
    pub(super) companions: Vec<Companion<'a>>,
    pub(super) performers: std::sync::Arc<super::performers::Index<'a>>,
    /// 借用的组装后配置。
    pub(super) input: &'a Scenario,
    pub(super) element_profiles: std::borrow::Cow<'a, ElementProfiles>,
    #[cfg(feature = "diagnostics")]
    pub(super) recorded_random: Option<super::recorded_rng::RecordedRandom>,
    /// 已经入场的单位，死亡记录保留。
    pub(super) units: Vec<CombatUnit<'a>>,
    pub(super) occupation_owner: Option<usize>,
    pub(super) control: Option<(usize, &'a MindControl)>,
    /// 场上单位、行动轴和候选操作，与稳定的历史下标分开管理。
    pub(super) field: FieldIndex,
    pub(super) axes: Vec<Axis<'a>>,
    pub(super) timers: Vec<timeline::timer::Timer>,
    pub(super) summons: Vec<SummonAxis<'a>>,
    /// 本场时钟及各轮剩余额度。
    pub(super) timeline: Timeline,
    pub(super) enemy_timeline_suspension: TimelineSuspension,
    pub(super) cycle_suspension: TimelineSuspension,
    /// 按登记顺序排队的后续动作。
    pub(super) pending: PendingQueue,
    /// Permanent-death actions settle before refill and terminal checks.
    pub(super) death_rattles: std::collections::VecDeque<PendingDeathRattle>,
    /// 按归零顺序登记，在动作或独立结算结束后统一换血条。
    pub(super) pending_phases: Vec<usize>,
    /// 独立开场事件在执行者表中的索引。
    opening_event_actor: Option<usize>,
    pub(super) independents: Independents,
    /// 当前自然回合。
    pub(super) turn: Option<NaturalTurn>,
    // 额外回合可能插入尚未确认的自然回合，分别保留费用预览。
    pub(super) normal_tier: u8,
    pub(super) extra_tier: u8,
    /// 当前动作是否要求在同一回合重新选招。
    pub(super) continue_turn: bool,
    /// 插队可能嵌套，按相反顺序恢复选招点、执行者和费用预览。
    pub(super) continuations: Vec<(DecisionPoint, usize, u8, bool)>,
    /// 完成选招和动作后，等待终结技插入窗口关闭的额外回合主人。
    pub(super) closing_extra_turn: Option<usize>,
    /// Turn owner during its opening effects, before selection or action.
    pub(super) opening_turn: Option<usize>,
    /// 本场监听器的剩余次数和寿命。
    pub(super) hooks: Vec<Hook<'a>>,
    pub(super) event_names: EventNames<'a>,
    pub(super) by_event: [EventHooks; BattleEvent::COUNT],
    /// 嵌套事件的当前深度。
    pub(super) event_depth: u32,
    /// 嵌套效果的当前深度。
    pub(super) effect_depth: u32,
    /// 当前顶层效果调用链已执行的节点数。
    pub(super) effect_steps: u32,
    pub(super) speed_targets: Vec<usize>,
    /// 场上动态继承主人生命上限的忆灵。
    has_team_hp_conversion: bool,
    hp_inheritance: Vec<HpInheritance>,
    /// 同一场战斗及其所有分支共享状态名称和关联规则。
    pub(super) modifier_index: super::modifier_index::ModifierIndex<'a>,
    status_links: Vec<status_links::ActiveLink<'a>>,
    /// 触发后保护同一行动内的持有者，按控制来源区分嵌套攻击。
    pub(super) resisted_controls: Vec<(usize, usize)>,
    /// 本行动受保护的单位。首次免死取走治疗比例，余下各段保留生命下限。
    pub(super) protected_allies: Vec<(usize, Option<super::effects::DeathProtection>)>,
    pub(super) spent_death_guards: Vec<(usize, ModifierId)>,
    /// 从 ActionStart 到 ActionEnd 保留施放者、动作定义和执行方式。
    pub(super) current_action: Option<operations::ActiveAction<'a>>,
    /// 最终 Cycle 已结束且额度耗尽的标记。
    pub(super) exhausted: bool,
    /// 已启动终结技的下一段执行位置。
    pub(super) segment: Option<operations::Segment>,
    /// Action 入口绑定的技能目标。
    pub(super) bound_target: Option<usize>,
    /// 临时重选作用域中的目标。
    pub(super) context_target: Option<usize>,
    pub(super) target_frame: Option<TargetFrame>,
    pub(super) attack_serial: u64,
    pub(super) attack: AttackFrame,
    /// 当前召唤物的身份用于自身调速、拉条及再次排队。
    pub(super) current_summon: Option<SummonId>,
    /// Runtime participants for the current reaction event only.
    pub(super) reaction: Option<Reaction>,
    pub(super) event: EventContext,
    pub(super) limits: EventLimits,
    /// 已执行的完整 Action 数。
    pub(super) actions: u32,
    /// 当前敌方波次的内部索引。
    pub(super) wave: usize,
    /// 双方当前战技点，零索引为我方。
    pub(super) sp: [u8; 2],
    #[cfg(feature = "diagnostics")]
    /// 是否启用本场诊断回放。
    pub(super) trace: bool,
    #[cfg(feature = "diagnostics")]
    /// 按执行顺序保存的诊断回放。
    pub(super) events: Vec<crate::diagnostics::Event>,
    #[cfg(feature = "diagnostics")]
    /// 诊断回放是否达到条数上限。
    pub(super) trace_truncated: bool,
    /// 目标选择专用的独立随机流。
    pub(super) targets: ChaCha8Rng,
    /// Reporter retarget draws leave ordinary targets' seed sequence intact.
    pub(super) reporter_targets: Option<ChaCha8Rng>,
    /// 暴击专用随机流。
    pub(super) criticals: ChaCha8Rng,
    pub(super) effect_chances: ChaCha8Rng,
    pub(super) lucky_hits: Option<ChaCha8Rng>,
    pub(super) formula: F,
    /// 元素选择专用随机流。
    pub(super) elements: ChaCha8Rng,
    /// Seeded birth-delay draws are separate from action-time random streams.
    pub(super) enemy_spawn_delays: Option<ChaCha8Rng>,
    /// 当前伤害的显式元素上下文。
    pub(super) damage_element: Option<Element>,
    /// 正在计算的伤害类别。
    pub(super) damage_attack_type: Option<AttackType>,

    /// Active aliases scoped to a runtime source, in order of entry.
    pub(super) attack_type_aliases: Vec<(usize, AttackType, AttackType)>,
    /// Whether the assembled rules use the natural turn's opening-phase end.
    pub(super) has_normal_turn_start_end: bool,
    /// Whether assembled rules subscribe to the permanent-death event.
    pub(super) has_death_rattle: bool,
    /// 能力与任务模板临时变量帧栈。
    pub(super) dynamic_scopes: crate::dynamic_scope::ScopeFrames,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn can_act(&self, actor: usize) -> bool {
        let unit = &self.units[actor];
        unit.alive()
            && !unit.modifiers.restricted(Permission::Action)
            && (unit.ally || !self.enemy_timeline_suspension.active())
    }

    /// 插入终结技也能触发这类请求，先执行再恢复原选招。
    pub(super) fn uninterrupted_turn(&self) -> Option<usize> {
        let ids = &self.input.mechanics.uninterruptible_extra_turns;
        if ids.is_empty() {
            return None;
        }
        self.pending.turns.iter().position(|p| {
            p.kind == RequestKind::ExtraTurn
                && ids.contains(self.units[p.actor].spec.id)
                && (self.units[p.actor].ally || !self.enemy_timeline_suspension.active())
        })
    }

    /// 锁定期间保留敌方主动回合。队首普通额外回合须等自然回合收尾。
    fn ready_request(&self) -> Option<ReadyRequest> {
        if let Some(i) = self.uninterrupted_turn() {
            return Some(ReadyRequest::Turn(i));
        }
        let turns = &self.pending.turns;
        // 同回合续选前可以插入终结技和追击，普通额外回合等本回合结束。
        let index = if !self.continuations.is_empty() {
            turns.iter().position(|p| {
                matches!(p.kind, RequestKind::Ultimate | RequestKind::FreeUltimate)
                    && (!self.enemy_timeline_suspension.active()
                        || self.units[p.actor].ally
                        || !self.units[p.actor].alive())
            })
        } else if self.enemy_timeline_suspension.active() {
            turns
                .iter()
                .position(|p| self.units[p.actor].ally || !self.units[p.actor].alive())
        } else {
            (!turns.is_empty()).then_some(0)
        };
        if let Some(i) = index {
            return (self.turn.is_none()
                || matches!(
                    turns[i].kind,
                    RequestKind::Ultimate | RequestKind::FreeUltimate
                ))
            .then_some(ReadyRequest::Turn(i));
        }
        if self.continuations.is_empty() && matches!(self.turn, Some(NaturalTurn::Selecting(_))) {
            return None;
        }
        (!self.pending.direct_actions.is_empty()).then_some(ReadyRequest::Action)
    }
    pub(super) fn has_ready_request(&self) -> bool {
        self.ready_request().is_some()
    }

    pub(super) fn take_ending_extra_turn(&mut self) -> Option<usize> {
        let actor = self.closing_extra_turn?;
        if let Some(ReadyRequest::Turn(i)) = self.ready_request() {
            if matches!(
                self.pending.turns[i].kind,
                RequestKind::Ultimate | RequestKind::FreeUltimate
            ) {
                return None;
            }
        }
        self.closing_extra_turn = None;
        Some(actor)
    }

    pub(super) fn pop_ready_request(&mut self) -> Option<Pending> {
        match self.ready_request()? {
            ReadyRequest::Turn(i) => self.pending.turns.remove(i),
            ReadyRequest::Action => self.pending.direct_actions.pop_front(),
        }
    }

    /// Read the actor's current stat for a damage, heal, or shield effect.
    pub(super) fn scale(&self, actor: usize, scale: Scale) -> Result<f64, String> {
        match scale {
            Scale::Attack => self.total(actor, Attribute::Attack),
            Scale::Defense => self.effective_defense(actor),
            Scale::MaxHp => Ok(self.units[actor].health.max_hp),
        }
    }

    pub(super) fn effective_defense(&self, actor: usize) -> Result<f64, String> {
        self.total(actor, Attribute::Defense)
    }

    /// 防御力百分比按单位自己的白值计算。
    pub(super) fn modified_defense(
        &self,
        actor: usize,
        defense: f64,
        ratio: f64,
    ) -> Result<f64, String> {
        let id = self.units[self.roster_index(actor)].spec.id;
        let defense = if ratio == 0.0 {
            defense
        } else {
            let base = self
                .input
                .mechanics
                .base_defense
                .get(id)
                .ok_or_else(|| format!("missing base defense for unit {id}"))?;
            if !base.is_finite() || *base < 0.0 {
                return Err(format!(
                    "base defense for unit {id} must be finite and non-negative"
                ));
            }
            defense + base * ratio
        };
        let defense = finite(defense, "modified defense")?;
        if defense < 0.0 {
            return Err(format!(
                "modified defense for unit {id} must be non-negative"
            ));
        }
        Ok(defense)
    }

    /// 按所属类型的初始配置建立独立运行状态。
    pub(super) fn new(
        input: &'a Scenario,
        seed: u64,
        formula: F,
        #[cfg(feature = "diagnostics")] trace: bool,
    ) -> Result<Self, String> {
        let s = input;
        let first_wave = s
            .waves
            .first()
            .ok_or("scenario requires at least one wave")?;
        if s.waves.iter().any(Vec::is_empty) {
            return Err("each wave requires at least one enemy".into());
        }
        if let Some(capacity) = s.mechanics.queue_capacity {
            if capacity == 0 || s.waves.len() != 1 {
                return Err(
                    "queue_capacity requires positive capacity and exactly one wave".into(),
                );
            }
        }
        s.validate_opposing_ids()?;
        s.mechanics.validate_positions(s.allies.len())?;
        s.mechanics.validate_action_targets(&s.allies)?;
        s.validate_ultimate_resources()?;
        s.validate_basic_enhancements()?;
        let form_actions = Self::bind_transformations(s)?;
        for (owner, id) in &s.mechanics.skill_point_substitutes {
            let marker = s.mechanics.modifier_definitions.get(id);
            if !s.allies.iter().any(|unit| unit.id == *owner)
                || !marker.is_some_and(|m| m.properties.is_empty() && m.burn_ratio.is_none())
                || s.mechanics.modifier_weaknesses.contains_key(id)
                || s.mechanics
                    .memosprite_status_links
                    .iter()
                    .any(|link| link.modifier == *id)
            {
                return Err(format!(
                    "invalid skill point substitute {id:?} for {owner:?}"
                ));
            }
        }
        s.validate_enemy_phases()?;
        let control = Self::prepare_control(s)?;
        for (id, phases) in &s.mechanics.enemy_phases {
            for actions in phases.iter().filter_map(|p| p.actions.as_deref()) {
                validate_action_energy(id, actions)?;
            }
        }
        let companions = Companion::prepare(s)?;
        let occupation_owner = s
            .mechanics
            .hp_occupation
            .as_ref()
            .map(|rule| rule.validate(s))
            .transpose()?;
        for unit in s.allies.iter().chain(s.waves.iter().flatten()) {
            if !valid_initial_energy(unit, unit.max_energy) {
                return Err(format!(
                    "invalid initial_energy or max_energy for unit {:?}",
                    unit.id
                ));
            }
            validate_action_energy(&unit.id, &unit.actions)?;
        }
        for id in Element::ALL.map(super::effects::break_status_id) {
            if s.mechanics.modifier_definitions.contains_key(id) {
                return Err(format!("reserved break status ID: {id}"));
            }
        }
        let rules = &s.mechanics;
        for id in &rules.turn_ticks_on_actor {
            if id.trim().is_empty()
                || !(rules.memosprites.iter().any(|m| m.unit.id == *id)
                    || s.allies
                        .iter()
                        .chain(s.waves.iter().flatten())
                        .any(|u| u.id == *id)
                    || rules.transformations.values().any(|r| r.entity_id == *id))
            {
                return Err(format!("turn_ticks_on_actor for unknown unit {id:?}"));
            }
        }
        for (id, ratio) in rules.damage_shares.iter().chain(&rules.death_guards).chain(
            rules
                .team_damage_shares
                .iter()
                .filter_map(|(id, r)| r.as_ref().map(|ratio| (id, ratio))),
        ) {
            if !(0.0 < *ratio && *ratio <= 1.0) {
                return Err(format!("invalid protection ratio for {id}"));
            }
        }
        for id in rules
            .damage_shares
            .keys()
            .chain(rules.team_damage_shares.keys())
            .chain(&rules.control_resists)
            .chain(rules.death_guards.keys())
        {
            if !rules.modifier_definitions.contains_key(id) {
                return Err(format!("unknown protection modifier {id}"));
            }
        }
        for id in &rules.heal_first_death_guards {
            if !rules.death_guards.contains_key(id) {
                return Err(format!("heal-first order for unknown death guard {id}"));
            }
        }
        for (id, rule) in &s.mechanics.status_rules {
            if !s.mechanics.modifier_definitions.contains_key(id) {
                return Err(format!("unknown status rule {id}"));
            }
            if let Some(chance) = rule.chance {
                chance.validate()?;
            }
        }
        for (id, attack) in &s.mechanics.base_attack {
            if !attack.is_finite() || *attack < 0.0 {
                return Err(format!(
                    "base_attack for {id:?} must be finite and nonnegative"
                ));
            }
            if id.is_empty()
                || !s
                    .allies
                    .iter()
                    .chain(s.waves.iter().flatten())
                    .any(|unit| unit.id == *id)
            {
                return Err(format!("base_attack for unknown unit {id:?}"));
            }
        }
        for (id, speed) in &s.mechanics.base_speed {
            // Match prepare_speed for dormant sprites included in team speed buffs.
            if *speed == 0.
                && s.mechanics.inactive_turns.contains(id)
                && s.mechanics
                    .memosprites
                    .iter()
                    .any(|sprite| sprite.unit.id == *id && sprite.unit.stats.speed == 0.)
            {
                continue;
            }
            if !speed.is_finite() || *speed <= 0.0 {
                return Err(format!("base_speed for {id:?} must be positive and finite"));
            }
        }
        let percentages = &s.mechanics.ally_damage_percent;
        if !percentages.is_empty() && percentages.len() != s.allies.len() {
            return Err("ally_damage_percent must be empty or match allies".into());
        }
        let timeline = Timeline::new(s.max_av, &s.mechanics.cycles)?;
        let mut event_names = EventNames::default();
        let (hooks, by_event) = Hook::index(&s.mechanics, &mut event_names)?;
        Self::validate_reporter_photos(s)?;
        for (id, cost) in &s.mechanics.support_costs {
            if !s.allies.iter().any(|unit| unit.id == *id) || !cost.is_valid() {
                return Err(format!("invalid support cost for {id:?}"));
            }
        }
        Self::validate_toughness_recovery(s)?;
        let spawn_delays = &s.mechanics.enemy_spawn_delay_ratios;
        let mut max_spawn_distance = DISTANCE;
        for &ratio in spawn_delays {
            let distance = DISTANCE * (1.0 + ratio);
            if ratio < 0.0 || !distance.is_finite() {
                return Err(
                    "enemy spawn delay ratios must be nonnegative and give finite distances".into(),
                );
            }
            max_spawn_distance = max_spawn_distance.max(distance);
        }
        if !spawn_delays.is_empty() {
            for enemy in s.waves.iter().flatten() {
                if !has_finite_wait(max_spawn_distance, enemy.stats.speed) {
                    return Err(format!(
                        "enemy spawn delay requires positive speed and finite waiting AV for {:?}",
                        enemy.id
                    ));
                }
            }
        }
        let modifier_index = super::modifier_index::ModifierIndex::new(&s.mechanics);
        let initial_count = s
            .mechanics
            .queue_capacity
            .unwrap_or(first_wave.len())
            .min(first_wave.len());
        let mut units = Vec::with_capacity(s.allies.len() + initial_count);
        let mut next_slot = [0; 2];
        for (i, ally) in s.roster() {
            let pos = s
                .mechanics
                .ally_positions
                .get(i)
                .copied()
                .unwrap_or_else(|| {
                    let row = s.mechanics.ally_row(i);
                    let next = &mut next_slot[usize::from(row == BattleRow::Back)];
                    let slot = *next;
                    *next += 1;
                    BattlePosition::Line { row, slot }
                });
            let mut unit = CombatUnit::new(ally, true, pos, &s.mechanics);
            unit.absent = !s.is_participant(i);
            units.push(unit);
        }
        let performers =
            std::sync::Arc::new(super::performers::bind(s, &mut units, &modifier_index)?);
        let element_profiles = Self::prepare_memosprites(s, &units)?;
        for (slot, enemy) in first_wave.iter().take(initial_count).enumerate() {
            let mut unit = CombatUnit::enemy(enemy, slot, &s.mechanics);
            if let Some(rule) = &s.mechanics.hp_occupation {
                unit.initialize_occupation(rule, &units)?;
            }
            units.push(unit);
        }
        for unit in &mut units {
            unit.bind_form_modifier(&modifier_index);
        }
        let (field, axes) = FieldIndex::initial(s, &mut units, timeline.budget())?;
        let end = hooks.len();
        let observes = |event: BattleEvent| by_event[event as usize].active(end);
        Ok(Self {
            input,
            element_profiles,
            #[cfg(feature = "diagnostics")]
            recorded_random: None,
            field,
            units,
            occupation_owner,
            control,
            axes,
            timers: Vec::new(),
            summons: Vec::with_capacity(s.mechanics.traditional_summons.len()),
            timeline,
            enemy_timeline_suspension: TimelineSuspension::default(),
            cycle_suspension: TimelineSuspension::default(),
            form: None,
            form_actions,
            defeated_enemies: 0,
            companions,
            performers,
            pending: Default::default(),
            death_rattles: Default::default(),
            pending_phases: Vec::new(),
            turn: None,
            normal_tier: 0,
            extra_tier: 0,
            continue_turn: false,
            continuations: Vec::new(),
            closing_extra_turn: None,
            opening_turn: None,
            hooks,
            event_names,
            by_event,
            event_depth: 0,
            opening_event_actor: None,
            independents: Independents::default(),
            effect_depth: 0,
            speed_targets: Vec::new(),
            has_team_hp_conversion: s.mechanics.modifier_definitions.values().any(|def| {
                def.properties
                    .iter()
                    .any(|p| p.property == Property::TeamMaxHpConversion)
            }),
            hp_inheritance: Vec::new(),
            modifier_index,
            status_links: Vec::new(),
            effect_steps: 0,
            resisted_controls: Vec::new(),
            protected_allies: Vec::new(),
            spent_death_guards: Vec::new(),
            current_action: None,
            exhausted: false,
            segment: None,
            bound_target: None,
            context_target: None,
            target_frame: None,
            attack_serial: 0,
            attack: AttackFrame {
                segment_targets: (observes(BattleEvent::AfterBeingAttacked)
                    || observes(BattleEvent::UnitAttacked)
                    || observes(BattleEvent::AfterFrontCharacterAttacked)
                    || observes(BattleEvent::AfterFrontTargetAttacked))
                .then(Vec::new),
                ..Default::default()
            },
            current_summon: None,
            reaction: None,
            event: EventContext::default(),
            limits: EventLimits::default(),
            actions: 0,
            wave: 0,
            sp: [s.ally_skill_points.initial, s.enemy_skill_points.initial],
            #[cfg(feature = "diagnostics")]
            trace,
            #[cfg(feature = "diagnostics")]
            events: Vec::new(),
            #[cfg(feature = "diagnostics")]
            trace_truncated: false,
            targets: stream(seed, b"targets"),
            reporter_targets: (!s.mechanics.reporter_photos.is_empty())
                .then(|| stream(seed, b"reporter-photo-targets")),
            criticals: stream(seed, b"criticals"),
            effect_chances: stream(seed, b"effect-chances"),
            lucky_hits: (!s.mechanics.currency_wars.is_empty())
                .then(|| stream(seed, b"lucky-hits")),
            formula,
            elements: stream(seed, b"elements"),
            enemy_spawn_delays: (spawn_delays.len() > 1)
                .then(|| stream(seed, b"enemy-spawn-delay")),
            damage_element: None,
            damage_attack_type: None,

            attack_type_aliases: Vec::new(),
            has_normal_turn_start_end: observes(BattleEvent::NormalTurnStartEnd),
            has_death_rattle: observes(BattleEvent::DeathRattle),
            dynamic_scopes: Default::default(),
        })
    }

    /// 仅初始化首批单位。后续补位、换波和复活沿用常规入场流程。
    pub(super) fn apply_opening_effects(&mut self) -> Result<(), String> {
        let mechanics = &self.input.mechanics;
        let first_wave_end = self.units.len();
        let shields = &mechanics.opening_ally_shield_percent;
        let allies = self.input.allies.len();
        if !shields.is_empty() && shields.len() != allies {
            return Err("opening_ally_shield_percent must be empty or match allies".into());
        }
        for (index, &percent) in shields.iter().enumerate() {
            let unit = &mut self.units[index];
            if percent == 0 || !unit.alive() {
                continue;
            }
            let shield = finite(
                unit.health.max_hp * (f64::from(percent) / 100.0),
                "opening shield",
            )?;
            if self.convert_support(index, "opening_shield", shield)? {
                continue;
            }
            self.units[index].shields.opening = shield;
            trace!(
                self,
                "opening_shield",
                index,
                Some(index),
                None,
                Some(shield),
                None
            );
        }
        let loss = f64::from(mechanics.opening_enemy_hp_loss_percent) / 100.0;
        if loss == 0.0 {
            return Ok(());
        }
        for index in allies..first_wave_end {
            let unit = &mut self.units[index];
            if !unit.alive() {
                continue;
            }
            let amount = (unit.health.max_hp * loss).min(unit.hp);
            unit.hp -= amount;
            trace!(
                self,
                "opening_hp_loss",
                index,
                Some(index),
                None,
                Some(amount),
                None
            );
            let context = EventContext {
                target: Some(index),
                change: EventResult::DirectLoss(amount),
                ..Default::default()
            };
            self.settle_hp_loss(index, context, "opening_hp_loss", &[])?;
        }
        Ok(())
    }

    /// Instantiate opening summons after the normal roster, preserving queue slot indexes.
    pub(super) fn spawn_opening_summons(&mut self) -> Result<(), String> {
        let summons = &self.input.mechanics.traditional_summons;
        if summons.is_empty() {
            return Ok(());
        }
        let mut ids: std::collections::HashSet<_> = self
            .input
            .allies
            .iter()
            .chain(self.input.waves.iter().flatten())
            .map(|unit| unit.id.as_str())
            .collect();
        for summon in summons {
            let id = &summon.id;
            if id.is_empty() || !ids.insert(id.as_str()) {
                return Err(format!(
                    "invalid or duplicate traditional summon ID: {id:?}"
                ));
            }
            let mut matching_owners = self
                .input
                .allies
                .iter()
                .enumerate()
                .filter(|(_, unit)| unit.id == summon.owner);
            let (owner, _) = matching_owners.next().ok_or_else(|| {
                format!(
                    "traditional summon {id} has unknown ally owner {}",
                    summon.owner
                )
            })?;
            if matching_owners.next().is_some() {
                return Err(format!(
                    "traditional summon {id} has ambiguous ally owner {}",
                    summon.owner
                ));
            }
            let action = &summon.action;
            if action.kind != ActionKind::FollowUp
                || action.sp_cost != 0
                || action.sp_gain != 0
                || action.energy_cost != 0.0
                || action.energy_gain != 0.0
            {
                return Err(format!(
                    "traditional summon {id} needs a resource-free follow-up"
                ));
            }
            let stats = &summon.stats;
            if !stats.speed.is_finite() || stats.speed <= 0.0 {
                return Err(format!(
                    "traditional summon {id} needs finite positive speed"
                ));
            }
            if !self.units[owner].alive() {
                continue;
            }
            let index = SummonId(self.summons.len());
            for hook in &mut self.hooks {
                if hook.spec.owner == *id {
                    hook.owner = HookOwner::Summon(index);
                }
            }
            let mut slot = Axis::new(
                id,
                stats.speed,
                AxisKind::Summon {
                    owner: UnitId(owner),
                    summon: index,
                },
            );
            slot.dormant = matches!(action.effects.last(), Some(Effect::DismissSummon))
                || self.input.mechanics.controlled_summons.get(id) == Some(&false);
            let axis = self.append_axis(slot);
            self.summons.push(SummonAxis {
                axis,
                action,
                modifiers: ModifierBook::default(),
            });
            if self.axes[axis].dormant {
                continue;
            }
            trace!(
                self,
                "summon_spawn",
                TraceAxis(axis),
                Some(owner),
                None,
                None,
                None
            );
        }
        Ok(())
    }

    /// 在开场监听器处理完毕后登记独立战斗事件。
    pub(super) fn queue_opening_battle_event(&mut self) -> Result<(), String> {
        let Some(event) = &self.input.mechanics.opening_battle_event else {
            return Ok(());
        };
        let id = event.id.as_str();
        let mut ids = self
            .input
            .allies
            .iter()
            .chain(self.input.waves.iter().flatten())
            .map(|unit| unit.id.as_str())
            .chain(
                self.input
                    .mechanics
                    .traditional_summons
                    .iter()
                    .map(|summon| summon.id.as_str()),
            );
        if id.is_empty() || ids.any(|unit_id| unit_id == id) {
            return Err(format!(
                "invalid or duplicate opening battle event ID: {id:?}"
            ));
        }
        let action = &event.action;
        if action.kind != ActionKind::FollowUp
            || action.sp_cost != 0
            || action.sp_gain != 0
            || action.energy_cost != 0.0
            || action.energy_gain != 0.0
        {
            return Err(format!(
                "opening battle event {id} needs a resource-free follow-up"
            ));
        }
        if !self.allies_present() || !self.enemies_present() {
            return Ok(());
        }

        // The shared action code needs a stable actor index. With no life pool,
        // the event is excluded from combatant targeting and the natural axis.
        let actor = self.units.len();
        self.units.push(CombatUnit::auxiliary(
            id,
            &event.stats,
            action,
            actor,
            &self.input.mechanics,
        ));
        self.opening_event_actor = Some(actor);
        self.enqueue(Pending {
            summon: None,
            actor,
            kind: RequestKind::FollowUp,
            action: Some(ActionId(0)),
            primary_target: None,
            target_policy: TargetPolicy::Normal,
        })
    }

    /// 区分独立伤害来源与参战单位。
    pub(super) fn is_opening_event(&self, actor: usize) -> bool {
        self.opening_event_actor == Some(actor)
    }

    /// 将执行者索引转换为公开单位列表中的位置。
    pub(super) fn observed_actor_index(&self, actor: usize) -> usize {
        actor - usize::from(self.opening_event_actor.is_some_and(|event| event < actor))
    }

    /// 将已核对的公开操作索引还原为内部执行者位置。
    pub(super) fn runtime_actor_index(&self, actor: usize) -> usize {
        actor + usize::from(self.opening_event_actor.is_some_and(|event| event <= actor))
    }

    /// 首波结束时清除尚未执行的开场请求，保留其他已登记动作。
    pub(super) fn expire_opening_battle_event(&mut self) {
        if let Some(actor) = self.opening_event_actor {
            self.pending
                .direct_actions
                .retain(|request| request.actor != actor);
        }
    }

    /// 开场事件的单次预登记请求仅能在首波执行。
    pub(super) fn can_execute_request(&self, actor: usize) -> bool {
        if self.is_opening_event(actor) {
            self.wave == 0
        } else {
            self.can_act(actor)
        }
    }

    /// 临时实体沿用原主的队伍配置，运行状态和动作按自身下标读取。
    pub(super) fn roster_index(&self, actor: usize) -> usize {
        self.units[actor].form_owner.unwrap_or(actor)
    }

    /// 临时实体代表原主参战，忆灵和独立事件没有阵容角色身份。
    pub(super) fn is_participating_character(&self, actor: usize) -> bool {
        self.input.is_participant(self.roster_index(actor))
    }

    /// 原阵容中仍在场且存活的参战队员。
    pub(super) fn living_participants(&self) -> impl Iterator<Item = usize> + '_ {
        self.input
            .participants()
            .map(|(i, _)| i)
            .filter(|&i| self.units[i].alive())
    }

    /// 当前存活的友方，包含入场的忆灵和临时实体。
    pub(super) fn living_allies(&self) -> impl Iterator<Item = usize> + '_ {
        self.field
            .side(true)
            .iter()
            .copied()
            .filter(|&i| self.units[i].alive())
    }

    /// 临时实体可维持战斗，忆灵不能单独维持战斗。
    pub(super) fn allies_present(&self) -> bool {
        self.living_participants().next().is_some()
            || self
                .form
                .as_ref()
                .is_some_and(|f| self.units[f.entity].alive())
    }

    /// 返回显式命中类别或来源的默认类别。
    pub(super) fn hit_attack_type(&self, actor: usize) -> AttackType {
        self.damage_attack_type.unwrap_or_else(|| {
            if self.is_opening_event(actor) {
                AttackType::Insert
            } else if self.event_depth == 0
                && self.current_summon.is_none()
                && self.action_caster() == Some(actor)
                && self
                    .current_action
                    .is_some_and(|a| a.kind == ActionKind::Ultimate)
            {
                AttackType::Ultimate
            } else {
                AttackType::Direct
            }
        })
    }

    /// 优先使用当前来源最内层的显式别名，再检查持有者的终结技状态。
    pub(super) fn regarded_hit_attack_type(
        &self,
        actor: usize,
        original: AttackType,
    ) -> Option<AttackType> {
        self.attack_type_aliases
            .iter()
            .rev()
            .find_map(|&(source, from, to)| (source == actor && from == original).then_some(to))
            .or_else(|| {
                (original == AttackType::Ultimate
                    && self.units[actor].modifiers.instances.iter().any(|m| {
                        m.values
                            .iter()
                            .any(|&(p, v)| p == Property::UltimateAsFollowUp && v > 0.)
                    }))
                .then_some(AttackType::Insert)
            })
    }

    /// Retain departed instances for snapshots and invalidate their pending requests.
    pub(super) fn dismiss_summons(&mut self, owner: usize) {
        if self.summons.is_empty() {
            return;
        }
        #[cfg(feature = "diagnostics")]
        for i in 0..self.summons.len() {
            let axis = self.summons[i].axis;
            if self.axes[axis].unit() == owner && !self.axes[axis].dormant {
                trace!(
                    self,
                    "summon_despawn",
                    TraceAxis(axis),
                    Some(owner),
                    None,
                    None,
                    None
                );
            }
        }
        self.pending
            .direct_actions
            .retain(|p| p.actor != owner || p.summon.is_none());
    }

    /// 新建条目和会话复用的条目共用一份实时字段更新逻辑。
    fn refresh_unit_snapshot(&self, index: usize, out: &mut UnitResult) -> Result<(), String> {
        let unit = &self.units[index];
        debug_assert_eq!(out.id, unit.spec.id);
        let axis = unit.axis.map(|i| &self.axes[i]);
        let retention = self.damage_retention(index)? * self.formula.retention(index);
        out.ally = unit.ally;
        out.phase = unit.phase;
        out.hp = unit.hp;
        out.max_hp = unit.health.max_hp;
        out.recoverable_hp_cap = unit.health.recoverable_hp_cap;
        out.accumulated_hp_loss = unit.health.accumulated_hp_loss;
        out.shield = unit.shields.total();
        out.energy = unit.energy;
        out.ultimate_resource = unit.ultimate_resource.map(|balance| balance.amount(unit));
        out.damage_reduction = 1.0 - retention;
        out.alive = unit.hp > 0.;
        out.absent = unit.absent;
        out.form_owner = unit.form_owner.map(|i| self.units[i].spec.id.to_owned());
        out.revivals_left = unit.revivals_left;
        out.remaining_distance = axis.map_or(0., |a| a.remaining);
        out.speed = axis.map_or(0., |a| a.speed);
        out.toughness = unit.toughness;
        Ok(())
    }

    #[inline(always)]
    fn unit_snapshot<const FINAL: bool>(&self, index: usize) -> Result<UnitResult, String> {
        let unit = &self.units[index];
        let mut out = UnitResult {
            id: unit.spec.id.to_owned(),
            weaknesses: self.weakness_state(index),
            ..Default::default()
        };
        self.refresh_unit_snapshot(index, &mut out)?;
        if !FINAL {
            unit.dynamic_values.snapshot(&mut out.dynamic_values);
            out.modifiers = self.modifier_index.states(&unit.modifiers);
        }
        Ok(out)
    }

    /// 公开单位按入场顺序追加。会话只对外借出决策，回收的每个槽仍对应原实例。
    pub(super) fn unit_snapshots(
        &self,
        mut units: Vec<UnitResult>,
    ) -> Result<Vec<UnitResult>, String> {
        let count = self.observed_actor_index(self.units.len());
        debug_assert!(units.len() <= count);
        for (i, old) in units.iter_mut().enumerate() {
            let index = self.runtime_actor_index(i);
            self.refresh_weaknesses(index, &mut old.weaknesses);
            self.refresh_unit_snapshot(index, old)?;
            self.units[index].refresh_snapshot_lists(old, &self.modifier_index);
        }
        units.reserve(count - units.len());
        for i in units.len()..count {
            units.push(self.unit_snapshot::<false>(self.runtime_actor_index(i))?);
        }
        self.project_characters(&mut units);
        Ok(units)
    }

    /// 分步会话继续复用已有观测。直接结算时，把实例的变量和状态文本移入结果。
    pub(super) fn take_unit_snapshots(
        &mut self,
        units: Vec<UnitResult>,
    ) -> Result<Vec<UnitResult>, String> {
        if !units.is_empty() {
            return self.unit_snapshots(units);
        }
        let count = self.observed_actor_index(self.units.len());
        // 动态继承和跨单位转化依赖其他单位的状态，全部读完后再移走。
        let mut snapshots = Vec::with_capacity(count);
        for i in 0..count {
            snapshots.push(self.unit_snapshot::<true>(self.runtime_actor_index(i))?);
        }
        for (i, snapshot) in snapshots.iter_mut().enumerate() {
            let index = self.runtime_actor_index(i);
            let unit = &mut self.units[index];
            snapshot.dynamic_values = std::mem::take(&mut unit.dynamic_values).into_map();
            snapshot.modifiers = std::mem::take(&mut unit.modifiers.instances)
                .into_iter()
                .map(|modifier| self.modifier_index.snapshot(modifier.state))
                .collect();
        }
        self.project_characters(&mut snapshots);
        Ok(snapshots)
    }

    /// 返回执行者所属资源侧的索引，零为我方。
    pub(super) fn side(&self, actor: usize) -> usize {
        usize::from(!self.units[actor].ally)
    }

    /// 按资源侧索引取得共享战技点上限。
    pub(super) fn sp_max(&self, side: usize) -> u8 {
        if side == 0 {
            self.input.ally_skill_points.maximum
        } else {
            self.input.enemy_skill_points.maximum
        }
    }

    /// 选招和出队共用同一余额检查。专属终结技在建场时已排除双重能量费用。
    pub(super) fn affordable(&self, actor: usize, action: &Action, mode: CastMode) -> bool {
        let unit = &self.units[actor];
        let free = mode == CastMode::FreeUltimate && action.kind == ActionKind::Ultimate;
        let can_pay = free
            || action.energy_cost <= unit.energy
                && self.sp_payment(actor, action, mode).0 <= self.sp[self.side(actor)];
        can_pay
            && unit
                .ultimate_resource
                .is_none_or(|balance| balance.allows(unit, action))
            && self.character_allows(actor, action)
            && !self.mutual_controlled(actor)
            && match action.kind {
                ActionKind::Basic => true,
                ActionKind::Skill => !unit.modifiers.restricted(Permission::Skill),
                ActionKind::Ultimate => {
                    unit.ultimate_resource.is_none_or(|balance| {
                        (free && balance.cost.is_some())
                            || balance.amount(unit) >= balance.threshold(unit)
                    }) && !unit.modifiers.restricted(Permission::Ultimate)
                }
                ActionKind::FollowUp => !unit.modifiers.restricted(Permission::FollowUp),
                ActionKind::Elation => false,
            }
    }
}
