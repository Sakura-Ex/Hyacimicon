//! 战斗拥有的可变状态、运行时实例和开场初始化。
mod dynamic;
pub(super) use dynamic::ValueSlot;
mod field;
use crate::model::performers::ResourceId;

mod memosprites;
mod scheduler;
mod scope;
pub(super) use scheduler::{Ability, PendingQueue};
pub(super) use scope::{DamageContext, TargetContext};
mod status_links;
use super::*;
use field::FieldIndex;
use memosprites::HpInheritance;

// 仅为声明了替换动作的阶段分配表。下标与 enemy_phases 中的顺序一致，分支共享绑定结果。
type PhaseActions<'a> =
    std::sync::Arc<std::collections::BTreeMap<(UnitId, usize), ActionTable<'a>>>;

type ElementProfiles = std::collections::BTreeMap<UnitId, crate::elements::ElementProfile>;

fn has_finite_wait(distance: f64, speed: f64) -> bool {
    speed.is_finite() && speed > 0.0 && (distance / speed).is_finite()
}

/// 忆灵的入场能量可以超过基础上限，须按继承后的上限判断。
fn valid_initial_energy(unit: &Unit, effective_max: f64) -> bool {
    unit.max_energy >= 0.0
        && effective_max.is_finite()
        && (0.0..=effective_max).contains(&unit.initial_energy)
}

pub(super) fn validate_action_energy(id: UnitId, actions: &[Action]) -> Result<(), String> {
    for action in actions {
        if action.kind == ActionKind::InsertEffects
            && (!action.valid_insert_effects()
                || actions.iter().filter(|a| a.id == action.id).count() != 1)
        {
            return Err(format!(
                "invalid or duplicate inserted effect {id:?}/{:?}",
                action.id
            ));
        }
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

/// 收尾责任由动作、显式实例或手动标记中的一方承担。
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) enum AttackBoundary {
    #[default]
    Action,
    Instance,
    /// 监听器中的伤害独立记录目标，完整攻击由显式实例负责收尾。
    Listener,
    Manual,
}

/// 同一面板下的击破基础伤害和击破特攻。攻击组超击破的来源倍率已计入基础值。
#[derive(Clone, Copy)]
pub(super) struct BreakPart {
    pub(super) base: f64,
    pub(super) base_break_effect: f64,
}

/// 按受击者和生命池的本次生命累计攻击组超击破。每个来源独立扣血一次。
#[derive(Clone)]
pub(super) struct GroupSuperBreak {
    pub(super) victim: UnitId,
    pub(super) life: combat::DamageLife,
    pub(super) element: Element,
    pub(super) skill: Vec<BreakPart>,
    pub(super) trace: Vec<BreakPart>,
    pub(super) team: Vec<(UnitId, Vec<BreakPart>)>,
}

/// 嵌套攻击整帧保存和恢复。攻击编号计数器属于整场战斗，独立保存在 State。
#[derive(Clone, Default)]
pub(super) struct AttackFrame {
    /// 前台攻击在命中时见到的敌方状态。击杀转移和收尾回调不能倒改本次命中。
    pub(super) hit_modifiers: Vec<ModifierId>,
    // 本组命中时的施加者、状态与追击分类。目标被击杀后仍可结算。
    pub(super) group_marks: Vec<(UnitId, ModifierId, bool)>,
    /// 同时监听分组和完整攻击时，保留先前分组命中过的状态。
    pub(super) prior_hit_modifiers: Vec<ModifierId>,
    pub(super) owner: Option<UnitId>,
    pub(super) depth: u32,
    pub(super) snapshot: Option<AttackSnapshot>,
    /// 攻击开启时的主目标。分段选敌只改变后续效果的当前绑定。
    pub(super) original_target: Option<UnitId>,
    /// 完整攻击保留起始目标的命中记录。每组单独记录最后实际命中的主目标。
    pub(super) original_hit: bool,
    pub(super) group_primary_hit: Option<UnitId>,
    /// 分组结束事件可多次派发，完整攻击在尾部效果前或动作结束时只结算一次。
    pub(super) completed: bool,
    /// 首次伤害开启隐式攻击时，一并计入先前的削韧。
    pub(super) opening_toughness_loss: f64,
    /// 按首次可转化的削韧顺序记录，每次攻击组收尾时取走。
    pub(super) group_super_breaks: Vec<GroupSuperBreak>,
    pub(super) in_segment: bool,
    /// 此帧由施放者的搭档执行。后续段仅在原出手实例仍可行动时继续。
    pub(super) linked: bool,
    pub(super) boundary: AttackBoundary,
    /// 首次命中顺序。收尾回调仅能在末尾追加，恢复时截去临时追加的部分。
    pub(super) targets: Vec<UnitId>,
    /// 破盾之前可能已经命中，首次实际损血单独记录。
    pub(super) hp_loss_targets: Vec<UnitId>,
    /// 动作直接攻击已通知的目标。实际受击前可能退场，故与命中名单分开。
    pub(super) announced_targets: Vec<UnitId>,
    /// 有受击监听时按首次命中顺序累计各目标本组原伤害。
    pub(super) segment_targets: Option<Vec<(UnitId, f64)>>,
    /// 本组首次受击前的（持盾者、施加者、盾编号），破盾不改写快照。
    pub(super) hit_shields: Vec<(UnitId, UnitId, u32)>,
    /// 手动收尾可在同一攻击编号下重复，前台两类通知各自只派发一次。
    pub(super) front_character_notified: bool,
    pub(super) insert_hit: bool,
    /// 已结束各组的追击标记，供完整攻击监听器读取。
    pub(super) any_insert_hit: bool,
    pub(super) front_target_notified: bool,
    /// 逐人展开选人组时保留最低生命比例候选。独立攻击使用自己的名单。
    pub(super) guard_candidate: Option<UnitId>,
    pub(super) guard_offered: bool,
    pub(super) guarded_target: Option<UnitId>,
    /// 本攻击组实际触发屏障的受击者。独立攻击帧分别记录。
    pub(super) blocked_targets: Vec<UnitId>,
    /// AfterAttack 回调期间原始名单占据的前缀长度，含零目标的攻击。
    pub(super) finished_len: Option<usize>,
}

impl AttackFrame {
    pub(super) fn hit_primary(&self) -> Option<UnitId> {
        if self.completed {
            self.original_target.filter(|_| self.original_hit)
        } else {
            self.group_primary_hit
        }
    }

    pub(super) fn is_current(&self, actor: UnitId, depth: u32) -> bool {
        self.depth == depth && self.owner == Some(actor)
    }

    pub(super) fn insert_target(&mut self, target: UnitId) -> bool {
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
        self.group_super_breaks.clear();
        self.guard_candidate = None;
        self.guard_offered = false;
        self.guarded_target = None;
        self.blocked_targets.clear();
        self.boundary = AttackBoundary::Action;
        self.targets.clear();
        self.hp_loss_targets.clear();
        self.announced_targets.clear();
        self.hit_shields.clear();
        self.hit_modifiers.clear();
        self.group_marks.clear();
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
    pub(super) primary: Option<UnitId>,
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
    pub(super) landing: UnitId,
    pub(super) anchor: Option<BattlePosition>,
    pub(super) index: u8,
    pub(super) previous_hits: u8,
    pub(super) repeat_factor: f64,
}

/// 角色和独立事件共用的只读视图，动作和效果由场景持有。
#[derive(Clone)]
pub(super) struct UnitSpec<'a> {
    /// 读取场景规则的首个预留编号。再次召唤或变身沿用规则，实际实例由单位表下标标识。
    pub(super) rule_id: UnitId,
    pub(super) stats: &'a Stats,
    pub(super) actions: ActionTable<'a>,
    pub(super) max_energy: f64,
    pub(super) revival: Option<&'a Revival>,
}

/// 建场时将参演者的动态余额绑定到本人资源编号，其他动态余额绑定持有者槽号。
#[derive(Clone, Copy)]
pub(super) enum BalanceStorage {
    Direct(f64),
    Dynamic(ValueSlot),
    Bound(ResourceId),
}

/// 入场时绑定施放条件。动作权限、表达式和观测均从同一存储位置读取余额。
#[derive(Clone, Copy)]
pub(super) struct UltimateBalance<'a> {
    pub(super) storage: BalanceStorage,
    maximum: f64,
    promoted_maximum: Option<f64>,
    threshold: f64,
    cost: Option<f64>,
    form: Option<&'a UltimateForm>,
    form_modifier: Option<ModifierId>,
    overflow: Option<(ModifierId, f64)>,
}

impl<'a> UltimateBalance<'a> {
    pub(super) fn dynamic_slot(&self) -> Option<ValueSlot> {
        match self.storage {
            BalanceStorage::Direct(_) | BalanceStorage::Bound(_) => None,
            BalanceStorage::Dynamic(key) => Some(key),
        }
    }

    pub(super) fn amount(&self, unit: &CombatUnit<'_>) -> f64 {
        match self.storage {
            BalanceStorage::Direct(value) => value,
            BalanceStorage::Dynamic(slot) => {
                unit.dynamic_values.read(slot).expect("validated resource")
            }
            BalanceStorage::Bound(id) => unit.dynamic_values[id],
        }
    }

    /// 按写入时的提拔与额外容量修饰取最高上限，状态撤回时由角色规则决定余额处理。
    pub(super) fn clamp(
        &self,
        unit: &CombatUnit<'_>,
        value: f64,
        promoted: impl FnOnce() -> bool,
    ) -> f64 {
        value.clamp(0., self.current_maximum(unit, promoted))
    }
    pub(super) fn current_maximum(
        &self,
        unit: &CombatUnit<'_>,
        promoted: impl FnOnce() -> bool,
    ) -> f64 {
        let max = self
            .promoted_maximum
            .filter(|_| promoted())
            .unwrap_or(self.maximum);
        self.overflow
            .filter(|(id, _)| unit.modifiers.contains(*id))
            .map_or(max, |(_, capacity)| max.max(capacity))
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

    fn allows(&self, unit: &CombatUnit<'_>, id: ActionId) -> bool {
        let Some(_) = self.form else {
            return true;
        };
        match unit.spec.actions.get(id).kind {
            ActionKind::Basic => {
                unit.spec.actions.choices.selections[id.0].enhanced_form_basic
                    == self.active_form(unit).is_some()
            }
            ActionKind::Skill => self.active_form(unit).is_none(),
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
/// 当前生命与阶段内的额外韧性。恢复原韧性或转阶段时清空。
pub(super) struct ExoToughness {
    pub(super) current: f64,
    pub(super) next: f64,
    pub(super) multiplier: f64,
    pub(super) cap: f64,
    pub(super) remaining: u16,
}

/// 每个入场实例独立维护击破与资源，主行动条可为空。
#[derive(Clone)]
pub(super) struct CombatUnit<'a> {
    pub(super) spec: UnitSpec<'a>,
    pub(super) form_owner: Option<UnitId>,
    pub(super) phase: u32,
    pub(super) toughness_basis: Option<f64>,
    pub(super) secret_weakness: Option<(Element, bool)>,
    pub(super) max_toughness: Option<f64>,
    /// 入场或直接设定的速度，不含活动状态。
    pub(super) unmodified_speed: f64,
    pub(super) axis: Option<usize>,
    /// 入场时确定格号，敌人补位或换波退场后清空。
    pub(super) position: Option<BattlePosition>,
    pub(super) return_slot: Option<usize>,
    pub(super) toughness_broken: bool,
    pub(super) toughness_bars: u8,
    pub(super) exo: ExoToughness,
    /// 是否属于我方。
    pub(super) ally: bool,
    /// 当前生命值。
    pub(super) hp: f64,
    pub(super) health: crate::expression::HealthValues,
    /// 含最新继承值的生命上限，退场后保留最后一次同步的数值。
    pub(super) hp_owner: Option<UnitId>,
    hp_basis: f64,
    base_hp: Option<f64>,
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
    pub(super) reporter_killer: Option<UnitId>,
    /// 公开战斗记录中的入场位置，退场后仍保留。待入场单位和独立事件没有位置。
    pub(super) entry: Option<usize>,
}

impl<'a> CombatUnit<'a> {
    /// 初始布阵和动态入场时，解析终结技形态及额外容量的修饰编号。
    fn bind_resource_modifiers(
        &mut self,
        index: &super::modifier_index::ModifierIndex<'_>,
        mechanics: &Mechanics,
    ) {
        if let Some(balance) = &mut self.ultimate_resource {
            balance.form_modifier = balance.form.and_then(|form| index.resolve(&form.modifier));
            balance.overflow = mechanics
                .resource_overflow
                .get(&self.spec.rule_id)
                .map(|(name, maximum)| (index.known(name), *maximum));
        }
    }

    /// 按所属类型的初始配置建立独立运行状态。
    fn new(unit: &'a Unit, ally: bool, position: BattlePosition, mechanics: &'a Mechanics) -> Self {
        Self::with_actions(
            unit,
            ally,
            position,
            mechanics,
            ActionTable::new(&unit.actions),
        )
    }
    fn with_actions(
        unit: &'a Unit,
        ally: bool,
        position: BattlePosition,
        mechanics: &'a Mechanics,
        actions: ActionTable<'a>,
    ) -> Self {
        let spec = UnitSpec {
            rule_id: unit.id,
            stats: &unit.stats,
            actions,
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
                    storage: rule
                        .dynamic_key
                        .as_ref()
                        .map_or(BalanceStorage::Direct(rule.initial), |key| {
                            BalanceStorage::Dynamic(instance.dynamic_values.reserve(key))
                        }),
                    maximum: rule.maximum,
                    promoted_maximum: rule.promoted_maximum,
                    threshold: rule.threshold,
                    cost: rule.cost,
                    form: mechanics.resource_forms.get(&unit.id),
                    form_modifier: None,
                    overflow: None,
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
        id: UnitId,
        stats: &'a Stats,
        action: &'a Action,
        mechanics: &Mechanics,
    ) -> Self {
        let index = id.index();
        let spec = UnitSpec {
            rule_id: id,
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
        let toughness = mechanics
            .toughness
            .get(&spec.rule_id)
            .copied()
            .unwrap_or(0.);
        Self {
            form_owner: None,
            hp_owner: None,
            base_hp: mechanics.base_hp.get(&spec.rule_id).copied(),
            hp_basis: spec.stats.max_hp,
            converted_hp: 0.,
            phase: 1,
            toughness_basis: mechanics.max_toughness.get(&spec.rule_id).copied(),
            secret_weakness: None,
            max_toughness: mechanics.max_toughness.get(&spec.rule_id).copied(),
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
            return_slot: None,
            toughness_broken: spec.stats.toughness_broken,
            toughness_bars: if toughness > 0. {
                mechanics
                    .toughness_bars
                    .get(&spec.rule_id)
                    .copied()
                    .unwrap_or(1)
            } else {
                0
            },
            exo: ExoToughness::default(),
            ally,
            hp,
            shields: Default::default(),
            energy,
            ultimate_resource: None,
            toughness,
            dynamic_values: dynamic::DynamicValues::for_owner(mechanics, spec.rule_id),
            value_rules: &[],
            amplification: None,
            borrowed: None,
            modifiers: ModifierBook::default(),
            revivals_left: spec.revival.map_or(0, |r| r.charges),
            spec,
            absent: false,
            pending_zero: false,
            reporter_killer: None,
            entry: None,
        }
    }

    /// 首次入场、换波和补位均从下限开始。原地转阶段由 retained_occupation 折算。
    fn initialize_occupation(&mut self, rule: &HpOccupation) -> Result<(), String> {
        if rule.excluded.contains(&self.spec.rule_id) {
            return Ok(());
        }
        let ratio = rule.minimum;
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
        self.refresh_toughness_limit()?;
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
        let base_ratio = self.modifiers.delta(Property::BaseHpRatio)?;
        let maximum = if base_ratio == 0. {
            maximum
        } else {
            let white = self
                .base_hp
                .ok_or_else(|| format!("missing base_hp for {:?}", self.spec.rule_id))?;
            maximum + white * base_ratio
        };
        let maximum = maximum * (1. + self.modifiers.delta(Property::MaxHpMultiplier)?);
        let maximum = finite(maximum, "modified max HP")?;
        if maximum <= 0.0 {
            return Err(format!(
                "nonpositive modified max HP for {:?}",
                self.spec.rule_id
            ));
        }
        self.health.max_hp = maximum;
        self.health.recoverable_hp_cap =
            finite(maximum - initial * reduction, "recoverable HP cap")?.max(1.0);
        self.apply_occupation_cap();
        Ok(())
    }

    /// 首次入场时同时登记两个方向的对应关系。
    fn enter(&mut self, id: UnitId, order: &mut Vec<UnitId>) {
        debug_assert!(self.entry.is_none());
        self.entry = Some(order.len());
        order.push(id);
    }

    pub(super) fn alive(&self) -> bool {
        self.entry.is_some() && self.hp > 0.0 && !self.absent
    }

    /// 本段已经扣至零，尚未结算死亡或退场。仅供保命和同段防护检查。
    pub(super) fn pending_zero_on_field(&self) -> bool {
        self.pending_zero && self.entry.is_some() && !self.absent
    }

    pub(super) fn on_row(&self, row: BattleRow) -> bool {
        matches!(self.position, Some(BattlePosition::Line { row: current, .. }) if current == row)
    }

    // 复用上一轮的键和字符串，数值、层数和剩余时间始终按当前实例重写。
    fn refresh_snapshot_lists(
        &self,
        previous: &mut UnitResult,
        ids: &PublicIds,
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
            let name = index[state.id].name;
            if old.id != name {
                name.clone_into(&mut old.id);
            }
            if let (None, EventId::Unit(source)) = (&ids.opening, &mut old.source) {
                *source = state.source;
            } else {
                old.source = ids.source(state.source);
            }
            old.stacks = state.stacks;
            old.remaining_ticks = state.remaining_ticks;
        }
        states.extend(
            active[states.len()..]
                .iter()
                .map(|m| index.snapshot(m.state, ids)),
        );
    }
}
/// 选敌规则与动作的支付方式相互独立。
#[derive(Clone, Copy, PartialEq)]
pub(super) enum TargetPolicy {
    Normal,
    /// 出队时无法执行的额外回合改为给持有者添加状态。
    SaveTurn(ModifierId),
    /// 队伍和行动者在本次额外回合内使用的暂借资源。
    ElationTurn {
        source: UnitId,
        bonus: ElationTurnBonus,
    },
    /// 复用终结技原主目标，目标失效时重新选取。
    ReplayUltimate,
    /// 交权者获得的可插入额外回合，恢复选招时保留来源。
    AssistTurn,
    /// 接续已开始的攻击。同一执行者只保留一个续放回合，普通额外回合独立排队。
    ResumeTurn,
    /// 按召唤物实例合并尚未执行的续击，保留首次请求的队列位置。
    ResumeSummon,
    /// 同一反击在队列中去重，原攻击者失效时取消。
    Counter,
    /// 同一代反击按攻击实例去重，保留同一动作内的不同攻击。
    AllyCounter {
        attack: u64,
        on_invalid: CounterFallback,
    },
    /// 优先使用原主目标，缺失或失效时从当前可选敌人中等概率重选。
    EnemyOrRandom,
    /// 副本派生的额外战技可重选敌人，不能再次派生。
    ExtraSkillFromCopy,
}

#[derive(Clone)]
/// 完整动作结束后等待调度的插入请求。
pub(super) struct Pending {
    /// 本场执行者索引或回放中的执行者 ID。
    pub(super) actor: UnitId,
    /// 本次请求的调度方式。
    pub(super) kind: RequestKind,
    pub(super) summon: Option<SummonId>,
    /// 可选动作标识或该执行者动作列表中的索引。
    pub(super) action: Option<ActionId>,
    /// 登记时的主目标实例，可能已经退场。
    pub(super) primary_target: Option<UnitId>,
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

/// 每次额外回合独立记录持有人和我方阵容角色实付的战技点，直到结束监听完成。
#[derive(Clone)]
pub(super) struct ExtraTurn<'a> {
    pub(super) owner: UnitId,
    pub(super) elation: Option<elation::TurnCredit>,
    pub(super) roster_spent: u32,
    pub(super) preparations: Vec<(&'a Action, u8)>,
}

/// 退场者的免费追击。仅定向亡语保留击杀者作为主目标。
#[derive(Clone)]
pub(super) struct PendingDeathRattle {
    pub(super) owner: UnitId,
    pub(super) action: ActionId,
    pub(super) source: Option<UnitId>,
}

/// Runtime participants of the current instance-owned reaction.
#[derive(Clone)]
pub(super) enum Reaction {
    BeforeActionCopy,
    Guard,
    HpGuardCheck,
    HpLoss {
        recipient: UnitId,
    },
    Prevention {
        recipient: UnitId,
        form_heal: Option<f64>,
    },
    Received {
        blocked: bool,
        recipient: UnitId,
        source: Source,
    },
    FrontAttacked,
    DeathRattle {
        recipient: UnitId,
        source: Source,
    },
}
/// 开场事件在实例表中占一个内部执行槽。公开编号只跳过这个槽，
/// 即使首次入场时机不同，同一战斗里的预留编号和历史编号也保持稳定。
#[derive(Clone)]
pub(super) struct PublicIds {
    pub(super) opening: Option<(UnitId, String)>,
}

impl PublicIds {
    pub(super) fn unit(&self, id: UnitId) -> UnitId {
        match &self.opening {
            Some((slot, _)) if id > *slot => UnitId(id.index() - 1),
            _ => id,
        }
    }

    pub(super) fn source(&self, actor: UnitId) -> EventId {
        match &self.opening {
            Some((slot, name)) if *slot == actor => EventId::Axis(name.clone()),
            _ => EventId::Unit(self.unit(actor)),
        }
    }

    pub(super) fn axis(&self, id: &EventId) -> EventId {
        match id {
            EventId::Unit(actor) => self.source(*actor),
            EventId::Timer { owner, key } => key.timer_axis_id(self.unit(*owner)),
            EventId::Axis(name) => EventId::Axis(name.clone()),
        }
    }

    #[cfg(feature = "diagnostics")]
    pub(super) fn internal(&self, id: UnitId) -> Option<UnitId> {
        match &self.opening {
            Some((slot, _)) if id >= *slot => id.index().checked_add(1).map(UnitId),
            _ => Some(id),
        }
    }
}

/// 已完成校验和绑定的初始布阵。此时尚未创建随机流，也没有派发入场事件。
/// 各场共享动作和修饰器等只读索引，复制单位初值、时钟及监听次数。
#[derive(Clone)]
pub(super) struct Opening<'a, F> {
    input: &'a Scenario,
    formula: F,
    units: Vec<CombatUnit<'a>>,
    field: FieldIndex,
    public_order: Vec<UnitId>,
    public_ids: PublicIds,
    axes: Vec<Axis>,
    timeline: Timeline,
    control: Option<(UnitId, operations::ControlActions<'a>)>,
    companions: super::companions::Links,
    element_profiles: std::borrow::Cow<'a, ElementProfiles>,
    form_actions: super::runtime::FormActions,
    action_profiles: std::sync::Arc<operations::ActionProfiles>,
    phase_actions: Option<PhaseActions<'a>>,
    listeners: listeners::Registry<'a, F>,
    modifier_index: super::modifier_index::ModifierIndex<'a>,
    tracked_group_marks: Vec<ModifierId>,
    has_hit_healing: bool,
    has_slow_crit: bool,
    has_team_hp_conversion: bool,
    track_segments: bool,
}

/// 本场单位、资源、时钟、监听器和随机流的统一存储。
#[derive(Clone)]
pub(super) struct State<'a, F> {
    pub(super) resolutions: ResolutionBudget<'a>,
    pub(super) form: Option<super::runtime::Form<'a>>,
    pub(super) action_profiles: std::sync::Arc<operations::ActionProfiles>,
    phase_actions: Option<PhaseActions<'a>>,
    pub(super) form_actions: super::runtime::FormActions,
    pub(super) defeated_enemies: u32,
    pub(super) companions: super::companions::Links,
    /// 借用的组装后配置。
    pub(super) input: &'a Scenario,
    pub(super) builtin_keys: &'static crate::variables::BuiltinKeys,
    pub(super) element_profiles: std::borrow::Cow<'a, ElementProfiles>,
    #[cfg(feature = "diagnostics")]
    pub(super) recorded_random: Option<super::recorded_rng::RecordedRandom>,
    /// 按预分配编号索引的单位表。死亡和退场实例保留，编号不复用。
    pub(super) units: Vec<CombatUnit<'a>>,
    pub(super) team_shields: [shield::ShieldBook; 2],
    /// 已入场且对策略公开的单位，按入场顺序排列。隐藏开场事件不在其中。
    pub(super) public_order: Vec<UnitId>,
    pub(super) public_ids: PublicIds,
    pub(super) occupation: Option<&'a HpOccupation>,
    pub(super) control: Option<(UnitId, operations::ControlActions<'a>)>,
    /// 场上单位、行动轴和候选操作，与稳定的历史下标分开管理。
    pub(super) field: FieldIndex,
    pub(super) axes: Vec<Axis>,
    pub(super) timers: Vec<timeline::timer::Timer>,
    pub(super) summons: Vec<SummonAxis<'a>>,
    /// 同刻按技能指定顺序行动的轴。开始自然回合时消费，常规同速顺序保持原样。
    pub(super) ready_group: Vec<usize>,
    /// 本场时钟及各轮剩余额度。
    pub(super) timeline: Timeline,
    pub(super) enemy_timeline_suspension: TimelineSuspension,
    pub(super) cycle_suspension: TimelineSuspension,
    /// 按登记顺序排队的后续动作。
    pub(super) pending: PendingQueue,
    /// Permanent-death actions settle before refill and terminal checks.
    pub(super) death_rattles: std::collections::VecDeque<PendingDeathRattle>,
    /// 存在受击治疗定义时，即使没有角色监听器也要收集整次攻击的受击者。
    pub(super) has_hit_healing: bool,
    pub(super) has_slow_crit: bool,
    /// 可能从角色、护盾或场地取得加成的属性。实际值随战况读取。
    pub(super) bonus_mask: u32,
    /// 按归零顺序登记，在动作或独立结算结束后统一换血条。
    pub(super) pending_phases: Vec<UnitId>,
    pub(super) independents: Independents,
    /// 当前自然回合。
    pub(super) turn: Option<NaturalTurn>,
    /// 本次自然回合内我方阵容角色实付的战技点，嵌套额外回合期间保留。
    pub(super) natural_roster_spent: u32,
    pub(super) natural_preparations: Vec<(&'a Action, u8)>,
    /// 预备输入借用战技的目的阵列，完整动作和施放事件留给最终选择。
    pub(super) preparing: Option<UnitId>,
    // 额外回合可能插入尚未确认的自然回合，分别保留费用预览。
    pub(super) normal_tier: u8,
    pub(super) extra_tier: u8,
    /// 当前动作是否要求在同一回合重新选招。
    pub(super) continue_turn: bool,
    /// 插队可能嵌套，按相反顺序恢复选招点、执行者和费用预览。
    pub(super) continuations: Vec<(DecisionPoint, UnitId, u8, bool)>,
    /// 从额外回合开始监听到结束监听，最内层回合持有人优先于被打断的自然回合。
    /// 终结技和追击插入时保留原回合归属。
    pub(super) extra_turns: Vec<ExtraTurn<'a>>,
    /// 完成选招和动作后，等待终结技插入窗口关闭的额外回合主人。
    pub(super) closing_extra_turn: Option<UnitId>,
    /// Turn owner during its opening effects, before selection or action.
    pub(super) opening_turn: Option<UnitId>,
    /// 本场监听器的剩余次数和寿命。
    pub(super) listeners: listeners::Registry<'a, F>,
    /// 嵌套事件的当前深度。
    pub(super) event_depth: u32,
    /// 嵌套效果的当前深度。
    pub(super) effect_depth: u32,
    /// 当前顶层效果调用链已执行的节点数。
    pub(super) effect_steps: u32,
    /// 仅登记需要追踪峰值的运行时实例和属性。
    pub(super) attribute_peaks: Vec<(UnitId, Attribute, f64)>,
    pub(super) speed_targets: Vec<UnitId>,
    /// 场上动态继承主人生命上限的忆灵。
    has_team_hp_conversion: bool,
    hp_inheritance: Vec<HpInheritance>,
    /// 建场时收集需要在命中瞬间记录的修饰器，供攻击结束时查询。
    pub(super) tracked_group_marks: Vec<ModifierId>,
    /// 同一场战斗及其所有分支共享状态名称和关联规则。
    pub(super) modifier_index: super::modifier_index::ModifierIndex<'a>,
    status_links: Vec<status_links::ActiveLink<'a>>,
    /// 免控回调期间待投射的生命上限，按原持有者、原件序号和接收者登记。
    pending_mirrors: Vec<(UnitId, u64, UnitId)>,
    /// 触发后保护同一行动内的持有者，按控制来源区分嵌套攻击。
    pub(super) resisted_controls: Vec<(UnitId, UnitId)>,
    /// 本行动受保护的单位。首次免死取走治疗比例，余下各段保留生命下限。
    pub(super) protected_allies: Vec<(UnitId, Option<super::effects::DeathProtection>)>,
    pub(super) spent_death_guards: Vec<(UnitId, ModifierId)>,
    /// 从 ActionStart 到 ActionEnd 保留施放者、动作定义和执行方式。
    pub(super) current_action: Option<operations::ActiveAction<'a>>,
    /// 最终 Cycle 已结束且额度耗尽的标记。
    pub(super) exhausted: bool,
    /// 已启动终结技的下一段执行位置。
    pub(super) segment: Option<operations::Segment>,
    /// Action 入口绑定的技能目标。
    pub(super) bound_target: Option<UnitId>,
    /// 受控普攻尚未使用主目标，也未到达选人点。
    pub(super) controlled_opening_pending: bool,
    pub(super) target_context: TargetContext,
    pub(super) attack_serial: u64,
    pub(super) attack: AttackFrame,
    /// 联合攻击的事件深度与逐目标累计值。嵌套监听的独立攻击使用自己的统计。
    pub(super) joint_damage: Option<(u32, Vec<(UnitId, f64)>)>,
    /// 只在订阅动作目标结算时收集。攻击帧独立进出，整次施放的预告名单保留到收尾。
    pub(super) action_targets: Vec<UnitId>,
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
    capacity_bonus: [Vec<(u32, UnitId, u8)>; 2],
    capacity: [u8; 2],
    pub(super) player_control: bool,
    #[cfg(feature = "diagnostics")]
    pub(super) interval_trace: bool,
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
    /// 当前命中的显式元素和伤害类别，未指定时按动作推导。
    pub(super) damage_context: DamageContext,
    pub(super) modifier_snapshot: Option<std::sync::Arc<(Element, crate::model::Stats)>>,

    /// Active aliases scoped to a runtime source, in order of entry.
    pub(super) attack_type_aliases: Vec<(UnitId, AttackType, AttackType)>,
    /// Whether the assembled rules use the natural turn's opening-phase end.
    pub(super) has_normal_turn_start_end: bool,
    /// Whether assembled rules subscribe to the permanent-death event.
    pub(super) has_death_rattle: bool,
    /// 能力与任务模板临时变量帧栈。
    pub(super) dynamic_scopes: crate::dynamic_scope::ScopeFrames,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn can_act(&self, actor: UnitId) -> bool {
        let unit = &self.units[actor.index()];
        unit.alive()
            && !unit.modifiers.restricted(Permission::Action)
            && (unit.ally || !self.enemy_timeline_suspension.active())
    }

    /// Read the actor's current stat for a damage, heal, or shield effect.
    pub(super) fn scale(&self, actor: UnitId, scale: Scale) -> Result<f64, String> {
        match scale {
            Scale::Attack => self.total(actor, Attribute::Attack),
            Scale::Defense => self.effective_defense(actor),
            Scale::MaxHp => Ok(self.units[actor.index()].health.max_hp),
        }
    }

    pub(super) fn effective_defense(&self, actor: UnitId) -> Result<f64, String> {
        self.total(actor, Attribute::Defense)
    }

    /// 防御力百分比按单位自己的白值计算。
    pub(super) fn modified_defense(
        &self,
        actor: UnitId,
        defense: f64,
        ratio: f64,
    ) -> Result<f64, String> {
        let id = self.owner_id(actor);
        let defense = if ratio == 0.0 {
            defense
        } else {
            let base = self
                .input
                .mechanics
                .base_defense
                .get(&id)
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

    /// 校验场景并绑定所有声明。只在完成绑定后才允许按种子启动。
    pub(super) fn prepare(s: &'a Scenario, formula: F) -> Result<Opening<'a, F>, String> {
        if s.waves.is_empty() {
            return Err("scenario requires at least one wave".into());
        }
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
        let declared = s.validate_lineup_ids()?;
        s.mechanics.validate_positions(s.allies.len())?;
        s.mechanics.validate_action_targets(&s.allies)?;
        s.validate_ultimate_resources()?;
        s.validate_basic_enhancements()?;
        let mut modifier_index = super::modifier_index::ModifierIndex::new(&s.mechanics);
        let form_actions = Self::bind_transformations(s)?;
        for (owner, id) in &s.mechanics.skill_point_substitutes {
            let marker = s.mechanics.modifier_definitions.get(id);
            if owner.index() >= s.allies.len()
                || !marker.is_some_and(|m| m.properties.is_empty())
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
        scheduler::validate_priorities(s)?;
        let control = Self::prepare_control(s, &modifier_index)?;
        let companions = Bindings::links(&s.mechanics.characters, s)?;
        for unit in s.allies.iter().chain(s.waves.iter().flatten()) {
            if !valid_initial_energy(unit, unit.max_energy) {
                return Err(format!(
                    "invalid initial_energy or max_energy for unit {:?}",
                    unit.id
                ));
            }
            validate_action_energy(unit.id, &unit.actions)?;
        }
        for id in Element::ALL.map(super::effects::break_status_id) {
            if s.mechanics.modifier_definitions.contains_key(id) {
                return Err(format!("reserved break status ID: {id}"));
            }
        }
        let rules = &s.mechanics;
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
        for id in rules.attack_damage_shares.keys() {
            if !rules.damage_shares.contains_key(id) {
                return Err(format!("missing damage share for attack protection {id}"));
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
        for (id, hp) in &s.mechanics.base_hp {
            if !hp.is_finite() || *hp < 0. {
                return Err(format!("base_hp for {id:?} must be finite and nonnegative"));
            }
        }
        for (id, attack) in &s.mechanics.base_attack {
            if !attack.is_finite() || *attack < 0.0 {
                return Err(format!(
                    "base_attack for {id:?} must be finite and nonnegative"
                ));
            }
            if !s
                .allies
                .iter()
                .chain(s.waves.iter().flatten())
                .any(|unit| unit.id == *id)
            {
                return Err(format!("base_attack for unknown unit {id:?}"));
            }
        }
        for (id, speed) in &s.mechanics.base_speed {
            // 休眠的零速实体没有自然回合，速度加成与行动条变化都沿用停用规则。
            if *speed == 0.
                && s.mechanics.inactive_turns.contains(id)
                && (s.enemy(*id).is_some_and(|u| u.stats.speed == 0.)
                    || s.mechanics
                        .memosprites
                        .iter()
                        .any(|sprite| sprite.unit.id == *id && sprite.unit.stats.speed == 0.))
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
        Self::validate_reporter_photos(s)?;
        for (id, cost) in &s.mechanics.support_costs {
            if id.index() >= s.allies.len() || !cost.is_valid() {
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
        for enemy in s.waves.iter().flatten() {
            if enemy.stats.speed == 0. && s.mechanics.inactive_turns.contains(&enemy.id) {
                continue;
            }
            if !has_finite_wait(max_spawn_distance, enemy.stats.speed) {
                return Err(format!(
                    "enemy spawn delay requires positive speed and finite waiting AV for {:?}",
                    enemy.id
                ));
            }
        }

        let first_wave = s.regular_wave(0);
        let initial_count = s
            .mechanics
            .queue_capacity
            .unwrap_or(first_wave.len())
            .min(first_wave.len());
        let instances = declared + usize::from(rules.opening_battle_event.is_some());
        let mut units = Vec::with_capacity(instances);
        let mut public_order = Vec::with_capacity(s.allies.len() + initial_count);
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
            unit.enter(ally.id, &mut public_order);
            units.push(unit);
        }
        for (wave_index, wave) in s.waves.iter().enumerate() {
            for (slot, enemy) in wave.iter().enumerate() {
                let mut unit = CombatUnit::enemy(enemy, slot, &s.mechanics);
                if wave_index == 0 && slot < initial_count {
                    unit.enter(enemy.id, &mut public_order);
                    if let Some(rule) = &s.mechanics.hp_occupation {
                        unit.initialize_occupation(rule)?;
                    }
                } else {
                    unit.position = None;
                }
                units.push(unit);
            }
        }
        for sprite in &s.mechanics.memosprites {
            let mut unit = CombatUnit::new(&sprite.unit, true, sprite.position, &s.mechanics);
            unit.position = None;
            units.push(unit);
        }
        for (owner, rule) in &s.mechanics.transformations {
            let owner_unit = &s.allies[owner.index()];
            let spec = UnitSpec {
                rule_id: rule.entity_id,
                stats: &owner_unit.stats,
                actions: ActionTable::new(&rule.entity_actions),
                max_energy: 0.,
                revival: None,
            };
            let mut unit =
                CombatUnit::from_spec(spec, true, BattlePosition::Support, 0., 0., &s.mechanics);
            unit.position = None;
            units.push(unit);
        }
        let listeners = listeners::Registry::new(s, &mut units, &modifier_index)?;
        let super::declarations::References {
            requests,
            target_attack_damage,
            modifiers,
            implants,
            group_marks,
            ..
        } = super::declarations::References::collect(s, &modifier_index)?;
        modifier_index.bind(&modifiers, &implants)?;
        let mut action_ids = 1u32..;
        let mut phase_actions = std::collections::BTreeMap::new();
        for (&id, phases) in &rules.enemy_phases {
            for (offset, phase) in phases.iter().enumerate() {
                if let Some(actions) = phase.actions.as_deref() {
                    validate_action_energy(id, actions)?;
                    let mut table = ActionTable::new(actions);
                    table.bind(
                        id,
                        rules,
                        &modifier_index,
                        &listeners.names,
                        &requests,
                        &mut action_ids,
                    )?;
                    phase_actions.insert((id, offset + 2), table);
                }
            }
        }
        let element_profiles = Self::prepare_memosprites(s, &units[..s.allies.len()])?;
        let opening = s.mechanics.opening_battle_event.as_ref().map(|event| {
            let id = UnitId(units.len());
            units.push(CombatUnit::auxiliary(
                id,
                &event.stats,
                &event.action,
                &s.mechanics,
            ));
            (id, event.id.clone())
        });
        for unit in &mut units {
            unit.spec.actions.bind(
                unit.spec.rule_id,
                rules,
                &modifier_index,
                &listeners.names,
                &requests,
                &mut action_ids,
            )?;
            unit.bind_resource_modifiers(&modifier_index, &s.mechanics);
        }
        // 以实际阶段号为键，保留已绑定的首阶段技能供重召使用。
        for &id in rules.enemy_reserves.keys() {
            phase_actions.insert((id, 1), units[id.index()].spec.actions.clone());
        }
        let (field, axes) = FieldIndex::initial(s, &mut units, timeline.budget())?;
        let observes = |event| listeners.observes(event);
        let has_hit_healing = s.mechanics.modifier_definitions.values().any(|definition| {
            definition.properties.iter().any(|change| {
                matches!(
                    change.property,
                    crate::modifiers::Property::HealingOnHit
                        | crate::modifiers::Property::LimitedHealingOnHit { .. }
                )
            })
        });
        let action_profiles = std::sync::Arc::new(operations::ActionProfiles::bind(
            &units,
            rules,
            &listeners.names,
            action_ids,
        ));
        Ok(Opening {
            action_profiles,
            input: s,
            formula,
            units,
            field,
            public_order,
            public_ids: PublicIds { opening },
            axes,
            timeline,
            control,
            companions,
            element_profiles,
            form_actions,
            phase_actions: (!phase_actions.is_empty()).then(|| std::sync::Arc::new(phase_actions)),
            modifier_index,
            tracked_group_marks: group_marks,
            track_segments: has_hit_healing
                || target_attack_damage
                || observes(BattleEvent::BeforeGroupHit)
                || observes(BattleEvent::AfterBeingAttacked)
                || observes(BattleEvent::UnitAttacked)
                || observes(BattleEvent::AfterFrontCharacterAttacked)
                || observes(BattleEvent::AfterFrontTargetAttacked),
            listeners,
            has_team_hp_conversion: s.mechanics.modifier_definitions.values().any(|def| {
                def.properties
                    .iter()
                    .any(|p| p.property == Property::TeamMaxHpConversion)
            }),
            has_hit_healing,
            has_slow_crit: s.mechanics.modifier_definitions.values().any(|definition| {
                definition.properties.iter().any(|change| {
                    matches!(
                        change.property,
                        crate::modifiers::Property::SkillOrUltimateCritRateAgainstSlowed
                            | crate::modifiers::Property::SkillOrUltimateCritDamageAgainstSlowed
                    )
                })
            }),
        })
    }

    /// 用一份独立的布阵和种子建立本场状态，开战效果稍后由会话执行。
    pub(super) fn new(
        opening: Opening<'a, F>,
        seed: u64,
        #[cfg(feature = "diagnostics")] trace: bool,
    ) -> Self {
        let Opening {
            input: s,
            formula,
            units,
            field,
            public_order,
            public_ids,
            axes,
            timeline,
            control,
            companions,
            element_profiles,
            form_actions,
            action_profiles,
            phase_actions,
            modifier_index,
            tracked_group_marks,
            track_segments,
            listeners,
            has_team_hp_conversion,
            has_hit_healing,
            has_slow_crit,
        } = opening;
        let observes = |event| listeners.observes(event);
        // 联动可查询任意属性。护盾层在战斗中动态授予。
        let mut bonus_mask = if companions.is_empty() {
            listeners.performers.bonus_mask()
                | (1 << Attribute::CritDamage as u8)
                | (1 << Attribute::EffectRes as u8)
        } else {
            u32::MAX
        };
        if s.mechanics.aha_moment.is_some() {
            bonus_mask |= 1 << Attribute::Elation as u8;
        }
        Self {
            bonus_mask,
            builtin_keys: crate::variables::BuiltinKeys::shared(),
            has_hit_healing,
            has_slow_crit,
            input: s,
            element_profiles,
            #[cfg(feature = "diagnostics")]
            recorded_random: None,
            field,
            units,
            team_shields: Default::default(),
            public_order,
            public_ids,
            occupation: s.mechanics.hp_occupation.as_ref(),
            control,
            axes,
            timers: Vec::new(),
            summons: Vec::with_capacity(s.mechanics.traditional_summons.len()),
            ready_group: Vec::new(),
            timeline,
            enemy_timeline_suspension: TimelineSuspension::default(),
            cycle_suspension: TimelineSuspension::default(),
            form: None,
            form_actions,
            action_profiles,
            phase_actions,
            defeated_enemies: 0,
            companions,
            pending: Default::default(),
            death_rattles: Default::default(),
            pending_phases: Vec::new(),
            turn: None,
            natural_roster_spent: 0,
            natural_preparations: Vec::new(),
            preparing: None,
            normal_tier: 0,
            extra_tier: 0,
            continue_turn: false,
            continuations: Vec::new(),
            extra_turns: Vec::new(),
            closing_extra_turn: None,
            opening_turn: None,
            event_depth: 0,
            independents: Independents::default(),
            effect_depth: 0,
            attribute_peaks: Vec::new(),
            speed_targets: Vec::new(),
            has_team_hp_conversion,
            hp_inheritance: Vec::new(),
            tracked_group_marks,
            modifier_index,
            status_links: Vec::new(),
            pending_mirrors: Vec::new(),
            effect_steps: 0,
            resisted_controls: Vec::new(),
            protected_allies: Vec::new(),
            spent_death_guards: Vec::new(),
            current_action: None,
            exhausted: false,
            segment: None,
            bound_target: None,
            controlled_opening_pending: false,
            target_context: Default::default(),
            attack_serial: 0,
            action_targets: Vec::new(),
            joint_damage: None,
            attack: AttackFrame {
                segment_targets: track_segments.then(Vec::new),
                ..Default::default()
            },
            current_summon: None,
            reaction: None,
            event: EventContext::default(),
            limits: EventLimits::default(),
            resolutions: ResolutionBudget::default(),
            actions: 0,
            wave: 0,
            sp: [s.ally_skill_points.initial, s.enemy_skill_points.initial],
            capacity_bonus: Default::default(),
            capacity: [s.ally_skill_points.maximum, s.enemy_skill_points.maximum],
            #[cfg(feature = "diagnostics")]
            trace,
            player_control: false,
            #[cfg(feature = "diagnostics")]
            interval_trace: false,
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
            enemy_spawn_delays: (s.mechanics.enemy_spawn_delay_ratios.len() > 1)
                .then(|| stream(seed, b"enemy-spawn-delay")),
            damage_context: DamageContext::default(),
            modifier_snapshot: None,

            attack_type_aliases: Vec::new(),
            has_normal_turn_start_end: observes(BattleEvent::NormalTurnStartEnd),
            has_death_rattle: observes(BattleEvent::DeathRattle),
            listeners,
            dynamic_scopes: Default::default(),
        }
    }

    /// 仅初始化首批单位。后续补位、换波和复活沿用常规入场流程。
    pub(super) fn apply_opening_effects(&mut self) -> Result<(), String> {
        let mechanics = &self.input.mechanics;
        let first_wave_end = self.public_order.len();
        let shields = &mechanics.opening_ally_shield_percent;
        let allies = self.input.allies.len();
        if !shields.is_empty() && shields.len() != allies {
            return Err("opening_ally_shield_percent must be empty or match allies".into());
        }
        for (index, &percent) in shields.iter().enumerate() {
            let index = UnitId(index);
            let unit = &mut self.units[index.index()];
            if percent == 0 || !unit.alive() {
                continue;
            }
            let shield = finite(
                unit.health.max_hp * (f64::from(percent) / 100.0),
                "opening shield",
            )?;
            if self.convert_support(index, "opening_shield".into(), shield)? {
                continue;
            }
            self.units[index.index()].shields.opening = shield;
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
            let index = UnitId(index);
            let unit = &mut self.units[index.index()];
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
            self.settle_hp_loss(index, context, "opening_hp_loss".into(), &[])?;
        }
        Ok(())
    }

    /// Instantiate opening summons after the normal roster, preserving queue slot indexes.
    pub(super) fn spawn_opening_summons(&mut self) -> Result<(), String> {
        let summons = &self.input.mechanics.traditional_summons;
        if summons.is_empty() {
            return Ok(());
        }
        let mut ids = std::collections::HashSet::new();
        for (declaration, summon) in summons.iter().enumerate() {
            let id = &summon.id;
            if id.is_empty() || !ids.insert(id.as_str()) {
                return Err(format!(
                    "invalid or duplicate traditional summon ID: {id:?}"
                ));
            }
            let owner = summon.owner;
            if owner.index() >= self.input.allies.len() {
                return Err(format!(
                    "traditional summon {id} has unknown ally owner {owner}"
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
            let speed = summon.speed;
            if !speed.is_finite() || speed <= 0.0 {
                return Err(format!(
                    "traditional summon {id} needs finite positive speed"
                ));
            }
            if !self.units[owner.index()].alive() {
                continue;
            }
            let index = SummonId(self.summons.len());
            self.listeners.bind_summon(id, index);
            let mut slot = Axis::new(
                EventId::Axis(id.clone()),
                speed,
                AxisKind::Summon {
                    owner,
                    summon: index,
                },
            );
            let control = self.input.mechanics.controlled_summons.get(id);
            slot.dormant = matches!(action.effects.last(), Some(Effect::DismissSummon))
                || control == Some(&false);
            let axis = self.append_axis(slot);
            self.summons.push(SummonAxis {
                declaration,
                designation: self.input.mechanics.finale.as_ref().and_then(|f| {
                    f.designation
                        .as_ref()
                        .filter(|r| r.action == action.id)
                        .map(|r| (f.owner, r))
                }),
                axis,
                controlled: control.is_some(),
                base_speed: speed,
                speed_links: Vec::new(),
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
        // 开场事件也通过 EventId::Axis 公开，监听器必须能唯一定位来源。
        if id.is_empty()
            || self
                .axes
                .iter()
                .any(|axis| matches!(&axis.id, EventId::Axis(name) if name == id))
            || self
                .input
                .mechanics
                .traditional_summons
                .iter()
                .any(|s| s.id == id)
        {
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

        let actor = self
            .public_ids
            .opening
            .as_ref()
            .expect("opening event has an execution slot")
            .0;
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
    pub(super) fn is_opening_event(&self, actor: UnitId) -> bool {
        self.public_ids
            .opening
            .as_ref()
            .is_some_and(|(slot, _)| *slot == actor)
    }

    /// 按入场先后遍历全部历史实例，涵盖暂离、退场和倒下的单位。
    pub(super) fn entrants(&self) -> impl Iterator<Item = (UnitId, &CombatUnit<'a>)> {
        self.public_order
            .iter()
            .map(|&id| (id, &self.units[id.index()]))
    }

    /// 将已入场执行者的实例号转换为公开列表中的位置。
    pub(super) fn observed_actor_index(&self, actor: UnitId) -> usize {
        self.units[actor.index()]
            .entry
            .expect("actor has entered the battle")
    }

    /// 将已核对的公开操作索引还原为内部单位身份。
    pub(super) fn runtime_actor_index(&self, actor: usize) -> UnitId {
        self.public_order[actor]
    }

    /// 公开单位数量，不含隐藏开场事件和尚未入场的预分配单位。
    pub(super) fn public_unit_count(&self) -> usize {
        self.public_order.len()
    }

    /// 开场事件的单次预登记请求仅能在首波执行。
    pub(super) fn can_execute_request(&self, actor: UnitId) -> bool {
        if self.is_opening_event(actor) {
            self.wave == 0
        } else {
            self.can_act(actor)
        }
    }

    /// 临时形态沿用原主的身份与队伍配置。
    pub(super) fn owner_id(&self, actor: UnitId) -> UnitId {
        let unit = &self.units[actor.index()];
        unit.form_owner.unwrap_or(unit.spec.rule_id)
    }

    /// 单位在原阵容中的输入位置。忆灵和独立事件没有阵容角色身份。
    pub(super) fn roster_position(&self, actor: UnitId) -> Option<usize> {
        let owner = self.owner_id(actor);
        (owner.index() < self.input.allies.len()).then_some(owner.index())
    }

    /// 临时实体代表原主参战，忆灵和独立事件没有阵容角色身份。
    pub(super) fn is_participating_character(&self, actor: UnitId) -> bool {
        self.roster_position(actor)
            .is_some_and(|index| self.input.is_participant(index))
    }

    /// 原阵容中仍在场且存活的参战队员。
    pub(super) fn living_participants(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.input
            .participants()
            .map(|(_, ally)| ally.id)
            .filter(|&id| self.units[id.index()].alive())
    }

    /// 当前存活的友方，包含入场的忆灵和临时实体。
    pub(super) fn living_allies(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.field
            .side(true)
            .iter()
            .copied()
            .filter(|&i| self.units[i.index()].alive())
    }

    /// 临时实体可维持战斗，忆灵不能单独维持战斗。
    pub(super) fn allies_present(&self) -> bool {
        self.living_participants().next().is_some()
            || self
                .form
                .as_ref()
                .is_some_and(|f| self.units[f.entity.index()].alive())
    }

    // 仅供受击方追击效果及分组标记查询，保留原动作向其他监听器报告的命中类型。
    pub(super) fn implicit_follow_up(&self, actor: UnitId) -> bool {
        self.damage_context.attack_type.is_none()
            && self.attack.depth == 0
            && self.attack.owner == Some(actor)
            && self.action_caster() == Some(actor)
            && self
                .current_action
                .is_some_and(|a| a.kind == ActionKind::FollowUp)
    }

    /// 返回显式命中类别或来源的默认类别。
    pub(super) fn hit_attack_type(&self, actor: UnitId) -> AttackType {
        self.damage_context.attack_type.unwrap_or_else(|| {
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

    /// 在本次攻击可见的别名中优先使用当前来源最内层的声明，再检查持有者的终结技状态。
    pub(super) fn regarded_hit_attack_type(
        &self,
        actor: UnitId,
        original: AttackType,
    ) -> Option<AttackType> {
        self.attack_type_aliases[self.damage_context.alias_start()..]
            .iter()
            .rev()
            .find_map(|&(source, from, to)| (source == actor && from == original).then_some(to))
            .or_else(|| {
                (original == AttackType::Ultimate
                    && self.units[actor.index()]
                        .modifiers
                        .instances
                        .iter()
                        .any(|m| {
                            m.values
                                .iter()
                                .any(|&(p, v)| p == Property::UltimateAsFollowUp && v > 0.)
                        }))
                .then_some(AttackType::Insert)
            })
    }

    /// Retain departed instances for snapshots and invalidate their pending requests.
    pub(super) fn dismiss_summons(&mut self, owner: UnitId) {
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
        self.pending.remove_summons(owner);
    }

    /// 公开顺序只在尾部追加，复用位置始终对应同一实例。
    fn write_unit_snapshot(
        &self,
        index: UnitId,
        slot: usize,
        out: &mut Vec<UnitResult>,
    ) -> Result<(), String> {
        let unit = &self.units[index.index()];
        let axis = unit.axis.map(|i| &self.axes[i]);
        let retention = self.damage_retention(index)? * self.formula.retention(index);
        let strength = self.formula.unconverted_strength(index, &self.units)?;
        let mut previous = out.get_mut(slot);
        let (weaknesses, dynamic_values, modifiers) = if let Some(old) = previous.as_deref_mut() {
            debug_assert_eq!(old.id, self.public_ids.unit(index));
            self.refresh_weaknesses(index, &mut old.weaknesses);
            (
                old.weaknesses.take(),
                std::mem::take(&mut old.dynamic_values),
                std::mem::take(&mut old.modifiers),
            )
        } else {
            (self.weakness_state(index), Default::default(), Vec::new())
        };
        let snapshot = UnitResult {
            id: self.public_ids.unit(index),
            unconverted_strength: strength,
            weaknesses,
            dynamic_values,
            modifiers,
            ally: unit.ally,
            phase: unit.phase,
            hp: unit.hp,
            max_hp: unit.health.max_hp,
            recoverable_hp_cap: unit.health.recoverable_hp_cap,
            accumulated_hp_loss: unit.health.accumulated_hp_loss,
            shield: self.shield_total(unit),
            energy: unit.energy,
            ultimate_resource: unit.ultimate_resource.map(|balance| balance.amount(unit)),
            damage_reduction: 1.0 - retention,
            alive: unit.hp > 0.,
            absent: unit.absent,
            form_owner: unit.form_owner.map(|owner| self.public_ids.unit(owner)),
            revivals_left: unit.revivals_left,
            remaining_distance: axis.map_or(0., |a| a.remaining),
            speed: axis.map_or(0., |a| a.speed),
            toughness: unit.toughness,
            toughness_broken: unit.toughness_broken,
            toughness_bars: unit.toughness_bars,
            exo_toughness: unit.exo.current,
        };
        if let Some(old) = previous {
            *old = snapshot;
        } else {
            debug_assert_eq!(slot, out.len());
            out.push(snapshot);
        }
        Ok(())
    }

    pub(super) fn unit_snapshots(
        &self,
        mut units: Vec<UnitResult>,
    ) -> Result<Vec<UnitResult>, String> {
        let count = self.public_unit_count();
        debug_assert!(units.len() <= count);
        units.reserve(count - units.len());
        for (slot, &id) in self.public_order.iter().enumerate() {
            self.write_unit_snapshot(id, slot, &mut units)?;
            self.units[id.index()].refresh_snapshot_lists(
                &mut units[slot],
                &self.public_ids,
                &self.modifier_index,
            );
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
        let count = self.public_unit_count();
        // 动态继承和跨单位转化依赖其他单位的状态，全部读完后再移走。
        let mut snapshots = Vec::with_capacity(count);
        for (slot, &id) in self.public_order.iter().enumerate() {
            self.write_unit_snapshot(id, slot, &mut snapshots)?;
        }
        for (snapshot, &id) in snapshots.iter_mut().zip(&self.public_order) {
            let unit = &mut self.units[id.index()];
            snapshot.dynamic_values = std::mem::take(&mut unit.dynamic_values).into_map();
            snapshot.modifiers = std::mem::take(&mut unit.modifiers.instances)
                .into_iter()
                .map(|modifier| {
                    self.modifier_index
                        .snapshot(modifier.state, &self.public_ids)
                })
                .collect();
        }
        self.project_characters(&mut snapshots);
        Ok(snapshots)
    }

    /// 返回执行者所属资源侧的索引，零为我方。
    pub(super) fn side(&self, actor: UnitId) -> usize {
        usize::from(!self.units[actor.index()].ally)
    }

    /// 按资源侧索引读取当前上限。撤销额度时同步压低已持有的余额。
    pub(super) fn sp_max(&self, side: usize) -> u8 {
        self.capacity[side]
    }

    pub(super) fn set_capacity_bonus(
        &mut self,
        actor: UnitId,
        group: u32,
        amount: f64,
    ) -> Result<(), String> {
        if !(0. ..=255.).contains(&amount) || amount.fract() != 0. {
            return Err("invalid skill point capacity bonus".into());
        }
        let side = self.side(actor);
        let mut entries = self.capacity_bonus[side].clone();
        entries.retain(|&(key, unit, _)| key != group || unit != actor);
        if amount > 0. {
            entries.push((group, actor, amount as u8));
        }
        entries.sort_unstable_by_key(|v| v.0);
        let mut cap = if side == 0 {
            self.input.ally_skill_points.maximum
        } else {
            self.input.enemy_skill_points.maximum
        };
        for chunk in entries.chunk_by(|x, y| x.0 == y.0) {
            let value = chunk.iter().map(|v| v.2).max().unwrap_or(0);
            cap = cap
                .checked_add(value)
                .ok_or("skill point capacity overflow")?;
        }
        self.capacity_bonus[side] = entries;
        self.capacity[side] = cap;
        self.sp[side] = self.sp[side].min(cap);
        Ok(())
    }

    /// 选招和出队共用同一余额检查。专属终结技在建场时已排除双重能量费用。
    pub(super) fn affordable(&self, actor: UnitId, id: ActionId, mode: CastMode) -> bool {
        self.action_available(actor, id, mode) && !self.mutual_controlled(actor)
    }

    /// 强制执行本人招式时仍检查形态、资源和行动权限。
    pub(super) fn action_available(&self, actor: UnitId, id: ActionId, mode: CastMode) -> bool {
        let unit = &self.units[actor.index()];
        let action = unit.spec.actions.get(id);
        if let Some(input) = self.selection(actor, id).preparation {
            let uses = self
                .extra_turns
                .last()
                .map_or(&self.natural_preparations, |turn| &turn.preparations);
            if uses.iter().any(|&(skill, used)| {
                std::ptr::eq(skill, action) && used >= input.max_uses_per_turn
            }) || (input.needs_enemy && self.action_opponents(actor, id).next().is_none())
            {
                return false;
            }
        }
        let free = mode == CastMode::FreeUltimate && action.kind == ActionKind::Ultimate;
        let can_pay =
            free || matches!(
                mode,
                CastMode::Copy | CastMode::Prepaid(_) | CastMode::ExtraTurn(Some(_))
            ) || action.energy_cost <= unit.energy
                && self.sp_payment(actor, action, mode).0 <= self.sp[self.side(actor)];
        can_pay
            && unit
                .ultimate_resource
                .is_none_or(|balance| balance.allows(unit, id))
            && self.character_allows(actor, id)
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
                ActionKind::Elation | ActionKind::InsertEffects => false,
            }
    }
}

/// 实际行动值推进后重新计数。换波、插入行动、外部决策和分支复制均保留同刻计数。
#[derive(Clone, Default)]
pub(super) struct ResolutionBudget<'a> {
    av: f64,
    pub(super) count: u32,
    recent: std::collections::VecDeque<(Option<UnitId>, &'a str)>,
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 每个完整行动和每次持续效果响应占一次。仅在超限时格式化最近的调用记录。
    pub(super) fn record_resolution(
        &mut self,
        owner: Option<UnitId>,
        id: &'a str,
    ) -> Result<(), String> {
        const LIMIT: u32 = 10_000;
        let budget = &mut self.resolutions;
        let now = self.timeline.now();
        if budget.av != now {
            budget.av = now;
            budget.count = 0;
            budget.recent.clear();
        }
        budget.count += 1;
        if budget.recent.len() == 6 {
            budget.recent.pop_front();
        }
        budget.recent.push_back((owner, id));
        if budget.count > LIMIT {
            return Err(format!(
                "resolution limit {LIMIT} exceeded at AV {now} (step {}), recent actions: {:?}",
                budget.count, budget.recent
            ));
        }
        Ok(())
    }
}
