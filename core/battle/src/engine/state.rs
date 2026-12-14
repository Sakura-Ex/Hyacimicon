//! 战斗拥有的可变状态、单位入场与有限队列。
use super::*;

fn has_finite_wait(distance: f64, speed: f64) -> bool {
    speed.is_finite() && speed > 0.0 && (distance / speed).is_finite()
}

/// 角色和独立事件共用的只读视图，动作和效果由场景持有。
pub(super) struct UnitSpec<'a> {
    pub(super) id: &'a str,
    pub(super) stats: &'a Stats,
    pub(super) actions: &'a [Action],
    pub(super) max_energy: f64,
    pub(super) revival: Option<&'a Revival>,
}

/// 每个入场实例独立维护击破与资源，主行动条可为空。
pub(super) struct CombatUnit<'a> {
    pub(super) spec: UnitSpec<'a>,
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
    pub(super) shields: shield::ShieldBook,
    /// 当前能量。
    pub(super) energy: f64,
    /// 单位当前韧性或按单位关联的初始韧性。
    pub(super) toughness: f64,
    /// 单位持久变量表或按单位关联的初始变量。
    pub(super) dynamic_values: std::collections::BTreeMap<String, f64>,
    /// 当前活动属性状态。
    pub(super) modifiers: ModifierBook<'a>,
    /// 本场剩余即时复活次数。
    pub(super) revivals_left: u8,
    /// 归零后等待保命结算。恢复或进入无法战斗即清除，避免嵌套伤害重复结算。
    pub(super) pending_zero: bool,
    /// Most recent photo mark, stored by runtime instance.
    pub(super) reporter_killer: Option<usize>,
}

impl<'a> CombatUnit<'a> {
    /// 按所属类型的初始配置建立独立运行状态。
    fn new(unit: &'a Unit, ally: bool, position: BattlePosition, mechanics: &Mechanics) -> Self {
        let spec = UnitSpec {
            id: &unit.id,
            stats: &unit.stats,
            actions: &unit.actions,
            max_energy: unit.max_energy,
            revival: unit.revival.as_ref(),
        };
        Self::from_spec(
            spec,
            ally,
            position,
            unit.initial_hp,
            unit.initial_energy,
            mechanics,
        )
    }

    fn enemy(unit: &'a Unit, slot: usize, mechanics: &Mechanics) -> Self {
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
            actions: std::slice::from_ref(action),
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

    fn from_spec(
        spec: UnitSpec<'a>,
        ally: bool,
        position: BattlePosition,
        hp: f64,
        energy: f64,
        mechanics: &Mechanics,
    ) -> Self {
        Self {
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
            toughness: mechanics.toughness.get(spec.id).copied().unwrap_or(0.0),
            dynamic_values: mechanics
                .dynamic_values
                .get(spec.id)
                .cloned()
                .unwrap_or_default(),
            modifiers: ModifierBook::default(),
            revivals_left: spec.revival.map_or(0, |r| r.charges),
            spec,
            pending_zero: false,
            reporter_killer: None,
        }
    }
    /// 上限变化只截断超出部分，不产生耗血、治疗或死亡事件。
    pub(super) fn refresh_hp_limits(&mut self) -> Result<(), String> {
        let initial = self.health.initial_max_hp;
        let ratio = self.modifiers.delta(Property::MaxHpRatio)?;
        let flat = self.modifiers.delta(Property::MaxHpFlat)?;
        let reduction = self.modifiers.delta(Property::RecoverableHpReduction)?;
        let maximum = finite(initial * (1.0 + ratio) + flat, "modified max HP")?;
        if maximum <= 0.0 {
            return Err(format!(
                "nonpositive modified max HP for {:?}",
                self.spec.id
            ));
        }
        let cap = finite(maximum - initial * reduction, "recoverable HP cap")?
            .max(1.0)
            .min(maximum);
        self.health.max_hp = maximum;
        self.health.recoverable_hp_cap = cap;
        self.hp = self.hp.min(cap);
        Ok(())
    }

    pub(super) fn alive(&self) -> bool {
        self.hp > 0.0
    }

    // 复用上一轮的键和字符串，数值、层数和剩余时间始终按当前实例重写。
    fn refresh_snapshot_lists(&self, previous: &mut UnitResult) {
        let values = &mut previous.dynamic_values;
        if !values.is_empty() || !self.dynamic_values.is_empty() {
            if values.len() == self.dynamic_values.len()
                && values.keys().eq(self.dynamic_values.keys())
            {
                for (old, current) in values.values_mut().zip(self.dynamic_values.values()) {
                    *old = *current;
                }
            } else {
                values.clone_from(&self.dynamic_values);
            }
        }
        let active = &self.modifiers.instances;
        let states = &mut previous.modifiers;
        if active.is_empty() {
            states.clear();
            return;
        }
        states.truncate(active.len());
        for (old, current) in states.iter_mut().zip(active) {
            let crate::modifiers::ModifierState {
                id,
                source,
                stacks,
                remaining_ticks,
            } = &current.state;
            old.id.clone_from(id);
            old.source.clone_from(source);
            old.stacks = *stacks;
            old.remaining_ticks = *remaining_ticks;
        }
        states.extend(active[states.len()..].iter().map(|m| m.state.clone()));
    }

    /// 内联两种取数方式，让编译器去掉观测与直接结算之间的分支。
    #[inline(always)]
    fn snapshot<const FINAL: bool>(
        &self,
        previous: Option<&mut UnitResult>,
        weaknesses: Option<crate::weakness::WeaknessState>,
        axis: &Axis<'_>,
        mode_retention: f64,
    ) -> UnitResult {
        // 先用当前状态算出减伤和弱点。直接结算时由调用方移入两份列表。
        let (id, dynamic_values, modifiers) = if let Some(old) = previous {
            debug_assert_eq!(old.id, self.spec.id);
            self.refresh_snapshot_lists(old);
            (
                std::mem::take(&mut old.id),
                std::mem::take(&mut old.dynamic_values),
                std::mem::take(&mut old.modifiers),
            )
        } else if FINAL {
            (self.spec.id.to_owned(), Default::default(), Vec::new())
        } else {
            (
                self.spec.id.to_owned(),
                self.dynamic_values.clone(),
                self.modifiers.states(),
            )
        };
        UnitResult {
            weaknesses,
            id,
            ally: self.ally,
            hp: self.hp,
            max_hp: self.health.max_hp,
            recoverable_hp_cap: self.health.recoverable_hp_cap,
            accumulated_hp_loss: self.health.accumulated_hp_loss,
            shield: self.shields.total(),
            energy: self.energy,
            damage_reduction: 1.0
                - (1.0 - self.spec.stats.damage_reduction)
                    * self.modifiers.stack_retention()
                    * mode_retention,
            alive: self.alive(),
            revivals_left: self.revivals_left,
            remaining_distance: axis.remaining,
            speed: axis.speed,
            toughness: self.toughness,
            dynamic_values,
            modifiers,
        }
    }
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
    pub(super) action: Option<usize>,
    /// Validated runtime instance selected when the request was registered.
    pub(super) primary_target: Option<usize>,
    /// A recipient reaction dedupes its own action while still queued.
    pub(super) is_counter: bool,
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
    FollowUp,
}

/// 额外回合按入队顺序执行，追加攻击在所有待执行回合之后。
#[derive(Default)]
pub(super) struct PendingQueue {
    turns: std::collections::VecDeque<Pending>,
    follow_ups: std::collections::VecDeque<Pending>,
}

impl PendingQueue {
    pub(super) fn push(&mut self, request: Pending) {
        match request.kind {
            RequestKind::Ultimate | RequestKind::ExtraTurn => self.turns.push_back(request),
            RequestKind::FollowUp => self.follow_ups.push_back(request),
        }
    }

    pub(super) fn len(&self) -> usize {
        self.turns.len() + self.follow_ups.len()
    }

    pub(super) fn has_ultimate(&self, actor: usize) -> bool {
        self.turns
            .iter()
            .any(|p| p.actor == actor && p.kind == RequestKind::Ultimate)
    }
    pub(super) fn duplicate(&self, request: &Pending) -> bool {
        if request.is_counter {
            self.follow_ups
                .iter()
                .any(|p| p.is_counter && p.actor == request.actor && p.action == request.action)
        } else {
            request.kind == RequestKind::Ultimate && self.has_ultimate(request.actor)
        }
    }
}

/// A free action that retains the defeated runtime owner and lethal source.
pub(super) struct PendingDeathRattle {
    pub(super) owner: usize,
    pub(super) action: usize,
    pub(super) source: usize,
}

/// Runtime participants of the current instance-owned reaction.
pub(super) enum Reaction {
    HpLoss { recipient: usize },
    Received { recipient: usize, source: Source },
    DeathRattle { recipient: usize, source: Source },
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

/// 一条监听规则在本场的剩余次数与寿命。
pub(super) struct Hook<'a> {
    /// 场景中的只读触发条件与效果。
    pub(super) spec: &'a Trigger,
    pub(super) summon: Option<SummonId>,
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
                summon: None,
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
        if self.summon.is_some() || (self.spec.uses == 0 && self.spec.expires_on.is_none()) {
            return &mut self.clock;
        }
        self.instance_clocks.entry(owner).or_insert(self.clock)
    }
}

/// 排序键依次为优先级、入场下标、技能下标。可用性在每个决策点重新检查。
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Ultimate {
    priority: i64,
    pub(super) actor: usize,
    pub(super) action: usize,
}

impl Ultimate {
    fn for_unit<'a>(
        actor: usize,
        unit: &'a UnitSpec<'_>,
        rules: &'a Mechanics,
    ) -> impl Iterator<Item = Self> + 'a {
        unit.actions
            .iter()
            .enumerate()
            .filter_map(move |(action, a)| {
                if a.kind != ActionKind::Ultimate {
                    return None;
                }
                // 先扩宽到 i64，反向排列时也能容纳 i32::MIN 的相反数。
                let priority = i64::from(*rules.ultimate_priority.get(unit.id).unwrap_or(&0));
                Some(Self {
                    priority: if rules.larger_priority_first {
                        -priority
                    } else {
                        priority
                    },
                    actor,
                    action,
                })
            })
    }
}

/// 本场单位、资源、时钟、监听器和随机流的统一存储。
pub(super) struct State<'a, F> {
    /// 借用的组装后配置。
    pub(super) input: &'a Scenario,
    #[cfg(feature = "diagnostics")]
    pub(super) recorded_random: Option<super::recorded_rng::RecordedRandom>,
    /// 已经入场的单位，死亡记录保留。
    pub(super) units: Vec<CombatUnit<'a>>,
    /// 参战单位与行动轴按入场顺序排列。补位和换波时剔除退场敌人。
    /// 动作内仍需检查存活，原始数组保留完整历史与稳定下标。
    pub(super) field_units: Vec<usize>,
    pub(super) ultimates: Vec<Ultimate>,
    pub(super) field_axes: Vec<usize>,
    pub(super) axes: Vec<Axis<'a>>,
    pub(super) summons: Vec<SummonAxis<'a>>,
    /// 本场时钟及各轮剩余额度。
    pub(super) timeline: Timeline,
    pub(super) shackle_coffin: ShackleCoffinState,
    /// 按登记顺序排队的后续动作。
    pub(super) pending: PendingQueue,
    /// Permanent-death actions settle before refill and terminal checks.
    pub(super) death_rattles: std::collections::VecDeque<PendingDeathRattle>,
    /// 独立开场事件在执行者表中的索引。
    opening_event_actor: Option<usize>,
    pub(super) independents: Independents,
    /// 当前自然回合。
    pub(super) turn: Option<NaturalTurn>,
    /// Turn owner during its opening effects, before selection or action.
    pub(super) opening_turn: Option<usize>,
    /// 本场监听器的剩余次数和寿命。
    pub(super) hooks: Vec<Hook<'a>>,
    pub(super) by_event: [EventHooks; BattleEvent::COUNT],
    /// 嵌套事件的当前深度。
    pub(super) event_depth: u32,
    /// 嵌套效果的当前深度。
    pub(super) effect_depth: u32,
    /// 当前顶层效果调用链已执行的节点数。
    pub(super) effect_steps: u32,
    pub(super) speed_targets: Vec<usize>,
    /// 当前完整动作的类别。
    pub(super) current_action_kind: Option<ActionKind>,
    /// 最终 Cycle 已结束且额度耗尽的标记。
    pub(super) exhausted: bool,
    /// Action 入口绑定的技能目标。
    pub(super) bound_target: Option<usize>,
    /// 临时重选作用域中的目标。
    pub(super) context_target: Option<usize>,
    /// 已命中目标列表所属的动作执行者。
    pub(super) attack_owner: Option<usize>,
    /// 当前召唤物的身份用于自身调速、拉条及再次排队。
    pub(super) current_summon: Option<SummonId>,
    /// 当前动作实际命中过的不同单位。
    pub(super) attack_targets: Vec<usize>,
    /// Distinct hostile hits since the last finish in this scope, when observed.
    pub(super) attack_segment_targets: Option<Vec<usize>>,
    /// Original recipients of the attack whose finish listeners are running.
    pub(super) finished_attack_targets: Option<Vec<usize>>,
    /// Runtime participants for the current reaction event only.
    pub(super) reaction: Option<Reaction>,
    pub(super) event: EventContext,
    pub(super) limits: EventLimits,
    /// 已执行的完整 Action 数。
    pub(super) actions: u32,
    /// 当前敌方波次的内部索引。
    pub(super) wave: usize,
    /// 有限队列下一位待入场敌人的位置。
    pub(super) queue_next: usize,
    /// 当前队列槽位到单位索引的映射。
    pub(super) queue_slots: Vec<Option<usize>>,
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
            && (unit.ally || !self.shackle_coffin.active())
    }

    /// 锁定期间保留敌方主动回合。队首普通额外回合须等自然回合收尾。
    fn ready_request(&self) -> Option<ReadyRequest> {
        let turns = &self.pending.turns;
        let index = if self.shackle_coffin.active() {
            turns
                .iter()
                .position(|p| self.units[p.actor].ally || !self.units[p.actor].alive())
        } else {
            (!turns.is_empty()).then_some(0)
        };
        if let Some(i) = index {
            return (self.turn.is_none() || turns[i].kind == RequestKind::Ultimate)
                .then_some(ReadyRequest::Turn(i));
        }
        if matches!(self.turn, Some(NaturalTurn::Selecting(_))) {
            return None;
        }
        (!self.pending.follow_ups.is_empty()).then_some(ReadyRequest::FollowUp)
    }
    pub(super) fn has_ready_request(&self) -> bool {
        self.ready_request().is_some()
    }
    pub(super) fn pop_ready_request(&mut self) -> Option<Pending> {
        match self.ready_request()? {
            ReadyRequest::Turn(i) => self.pending.turns.remove(i),
            ReadyRequest::FollowUp => self.pending.follow_ups.pop_front(),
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

    /// Add active base-defense contributions to the assembled defense panel.
    pub(super) fn effective_defense(&self, actor: usize) -> Result<f64, String> {
        let unit = &self.units[actor];
        let defense = unit.spec.stats.defense;
        let ratio = unit.modifiers.delta(Property::DefenseAddedRatio)?;
        if ratio == 0.0 {
            return Ok(defense);
        }
        let id = unit.spec.id;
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
        let defense = finite(defense + base * ratio, "modified defense")?;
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
        s.mechanics.validate_positions(s.allies.len())?;
        s.mechanics.validate_ally_targets(&s.allies)?;
        for id in Element::ALL.map(super::effects::break_status_id) {
            if s.mechanics.modifier_definitions.contains_key(id) {
                return Err(format!("reserved break status ID: {id}"));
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
        for (id, speed) in &s.mechanics.base_speed {
            if !speed.is_finite() || *speed <= 0.0 {
                return Err(format!("base_speed for {id:?} must be positive and finite"));
            }
        }
        let percentages = &s.mechanics.ally_damage_percent;
        if !percentages.is_empty() && percentages.len() != s.allies.len() {
            return Err("ally_damage_percent must be empty or match allies".into());
        }
        let timeline = Timeline::new(s.max_av, &s.mechanics.cycles)?;
        let (hooks, by_event) = Hook::index(&s.mechanics)?;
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
        let initial_count = s
            .mechanics
            .queue_capacity
            .unwrap_or(s.waves[0].len())
            .min(s.waves[0].len());
        let mut units = Vec::with_capacity(s.allies.len() + initial_count);
        let mut next_slot = [0; 2];
        for (i, ally) in s.allies.iter().enumerate() {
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
            units.push(CombatUnit::new(ally, true, pos, &s.mechanics));
        }
        for (slot, enemy) in s.waves[0].iter().take(initial_count).enumerate() {
            units.push(CombatUnit::enemy(enemy, slot, &s.mechanics));
        }
        let mut axes = Vec::with_capacity(
            1 + units.len() + s.mechanics.traditional_summons.len() + Independents::capacity_for(s),
        );
        axes.push(Axis {
            remaining: timeline.budget(),
            ..Axis::new("$countdown", 1.0, AxisKind::Countdown)
        });
        let mut ultimates = Vec::new();
        for (owner, unit) in units.iter_mut().enumerate() {
            ultimates.extend(Ultimate::for_unit(owner, &unit.spec, &s.mechanics));
            unit.axis = Some(axes.len());
            axes.push(Axis::new(
                unit.spec.id,
                unit.spec.stats.speed,
                AxisKind::Normal(UnitId(owner)),
            ));
        }
        ultimates.sort_unstable();
        let end = hooks.len();
        let observes = |event: BattleEvent| by_event[event as usize].active(end);
        Ok(Self {
            input,
            #[cfg(feature = "diagnostics")]
            recorded_random: None,
            field_units: (0..units.len()).collect(),
            ultimates,
            field_axes: (0..axes.len()).collect(),
            units,
            axes,
            summons: Vec::with_capacity(s.mechanics.traditional_summons.len()),
            timeline,
            shackle_coffin: ShackleCoffinState::default(),
            pending: Default::default(),
            death_rattles: Default::default(),
            turn: None,
            opening_turn: None,
            hooks,
            by_event,
            event_depth: 0,
            opening_event_actor: None,
            independents: Independents::default(),
            effect_depth: 0,
            speed_targets: Vec::new(),
            effect_steps: 0,
            current_action_kind: None,
            exhausted: false,
            bound_target: None,
            context_target: None,
            attack_owner: None,
            current_summon: None,
            attack_targets: vec![],
            attack_segment_targets: observes(BattleEvent::AfterBeingAttacked).then(Vec::new),
            finished_attack_targets: None,
            reaction: None,
            event: EventContext::default(),
            limits: EventLimits::default(),
            actions: 0,
            wave: 0,
            queue_next: initial_count,
            queue_slots: (0..s.mechanics.queue_capacity.unwrap_or(0))
                .map(|i| (i < initial_count).then_some(s.allies.len() + i))
                .collect(),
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
        let first_wave_end = self.units.len();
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
                    hook.summon = Some(index);
                }
            }
            let axis = self.append_axis(Axis::new(
                id,
                stats.speed,
                AxisKind::Summon {
                    owner: UnitId(owner),
                    summon: index,
                },
            ));
            self.summons.push(SummonAxis {
                axis,
                action,
                modifiers: ModifierBook::default(),
            });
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
            action: Some(0),
            primary_target: None,
            is_counter: false,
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
                .follow_ups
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

    /// 当前仍有参战队员。
    pub(super) fn allies_present(&self) -> bool {
        self.units[..self.input.allies.len()]
            .iter()
            .any(CombatUnit::alive)
    }

    /// 己方下标固定在前，敌人按入场顺序追加，退场时仅移除敌方下标。
    pub(super) fn field_side(&self, ally: bool) -> &[usize] {
        let (allies, enemies) = self.field_units.split_at(self.input.allies.len());
        if ally {
            allies
        } else {
            enemies
        }
    }

    /// 当前仍有敌方单位或本波有限队列中的替补。
    pub(super) fn enemies_present(&self) -> bool {
        let queued = self.input.mechanics.queue_capacity.is_some()
            && self.queue_next < self.input.waves[0].len();
        queued
            || self
                .field_side(false)
                .iter()
                .any(|&i| self.units[i].alive())
    }

    /// 返回显式命中类别或来源的默认类别。
    pub(super) fn hit_attack_type(&self, actor: usize) -> AttackType {
        self.damage_attack_type
            .unwrap_or(if self.is_opening_event(actor) {
                AttackType::Insert
            } else {
                AttackType::Direct
            })
    }

    /// Use the innermost alias for this source and original hit category.
    pub(super) fn regarded_hit_attack_type(
        &self,
        actor: usize,
        original: AttackType,
    ) -> Option<AttackType> {
        self.attack_type_aliases
            .iter()
            .rev()
            .find_map(|&(source, from, to)| (source == actor && from == original).then_some(to))
    }

    /// Retain departed instances for snapshots and invalidate their pending requests.
    pub(super) fn dismiss_summons(&mut self, owner: usize) {
        if self.summons.is_empty() {
            return;
        }
        #[cfg(feature = "diagnostics")]
        for i in 0..self.summons.len() {
            let axis = self.summons[i].axis;
            if self.axes[axis].unit() == owner {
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
            .follow_ups
            .retain(|p| p.actor != owner || p.summon.is_none());
    }

    #[inline(always)]
    fn unit_snapshot<const FINAL: bool>(
        &self,
        index: usize,
        mut old: Option<&mut UnitResult>,
    ) -> UnitResult {
        let unit = &self.units[index];
        let weaknesses = old.as_deref_mut().and_then(|u| u.weaknesses.take());
        unit.snapshot::<FINAL>(
            old,
            self.weakness_state(index, weaknesses),
            &self.axes[self.primary(index)],
            self.input
                .mechanics
                .currency_wars
                .get(index)
                .map_or(1.0, CurrencyWarsPanel::retention),
        )
    }

    /// 公开单位按入场顺序追加，隐藏的开场事件沿用提交操作时的索引映射。
    pub(super) fn unit_snapshots(&self, mut units: Vec<UnitResult>) -> Vec<UnitResult> {
        let count = self.observed_actor_index(self.units.len());
        debug_assert!(units.len() <= count);
        for (i, old) in units.iter_mut().enumerate() {
            *old = self.unit_snapshot::<false>(self.runtime_actor_index(i), Some(old));
        }
        units.extend(
            (units.len()..count)
                .map(|i| self.unit_snapshot::<false>(self.runtime_actor_index(i), None)),
        );
        units
    }

    /// 分步会话继续复用已有观测。直接结算时，把实例的变量和状态文本移入结果。
    pub(super) fn take_unit_snapshots(&mut self, units: Vec<UnitResult>) -> Vec<UnitResult> {
        if !units.is_empty() {
            return self.unit_snapshots(units);
        }
        let count = self.observed_actor_index(self.units.len());
        (0..count)
            .map(|i| {
                let index = self.runtime_actor_index(i);
                let mut snapshot = self.unit_snapshot::<true>(index, None);
                let unit = &mut self.units[index];
                snapshot.dynamic_values = std::mem::take(&mut unit.dynamic_values);
                snapshot.modifiers = std::mem::take(&mut unit.modifiers.instances)
                    .into_iter()
                    .map(|modifier| modifier.state)
                    .collect();
                snapshot
            })
            .collect()
    }

    /// Set the enemy's birth distance before subsequent entry effects can read it.
    pub(super) fn initialize_enemy_distance(&mut self, actor: usize) -> Result<(), String> {
        let ratios = &self.input.mechanics.enemy_spawn_delay_ratios;
        if ratios.is_empty() {
            return Ok(());
        }
        let choice = if ratios.len() == 1 {
            0
        } else {
            self.draw_enemy_spawn_delay(actor, ratios.len())?
        };
        let distance = DISTANCE * (1.0 + ratios[choice]);
        let axis = self.primary(actor);
        self.axes[axis].remaining = distance;
        trace!(
            self,
            "enemy_spawn_delay",
            actor,
            None,
            None,
            Some(distance),
            None
        );
        Ok(())
    }

    /// Keep the opted-in enemy axis representable after runtime speed or distance changes.
    pub(super) fn check_enemy_spawn_axis(
        &self,
        actor: usize,
        distance: f64,
        speed: f64,
    ) -> Result<(), String> {
        let unit = &self.units[actor];
        if !unit.ally
            && !self.input.mechanics.enemy_spawn_delay_ratios.is_empty()
            && !has_finite_wait(distance, speed)
        {
            return Err(format!(
                "enemy spawn delay requires positive speed and finite waiting AV for {:?}",
                unit.spec.id
            ));
        }
        Ok(())
    }

    /// 新轴追加到调度顺序末尾，历史轴下标始终有效。
    pub(super) fn append_axis(&mut self, axis: Axis<'a>) -> usize {
        let index = self.axes.len();
        self.field_axes.push(index);
        self.axes.push(axis);
        index
    }

    /// Append a new enemy instance with its own distance, regardless of its unit ID.
    pub(super) fn spawn_enemy(&mut self, spec: &'a Unit, slot: usize) -> Result<usize, String> {
        let index = self.units.len();
        let mut unit = CombatUnit::enemy(spec, slot, &self.input.mechanics);
        self.field_units.push(index);
        for ult in Ultimate::for_unit(index, &unit.spec, &self.input.mechanics) {
            let at = self.ultimates.partition_point(|other| other < &ult);
            self.ultimates.insert(at, ult);
        }
        unit.axis = Some(self.append_axis(Axis::new(
            &spec.id,
            spec.stats.speed,
            AxisKind::Normal(UnitId(index)),
        )));
        self.units.push(unit);
        self.initialize_enemy_distance(index)?;
        Ok(index)
    }

    /// 在复活和亡语结算完成后更新索引，保持同刻行动和随机抽取的顺序。
    pub(super) fn retire_enemies(&mut self) {
        self.field_units.retain(|&i| {
            let unit = &mut self.units[i];
            if unit.ally || unit.alive() {
                return true;
            }
            unit.position = None;
            false
        });
        self.ultimates
            .retain(|op| self.units[op.actor].position.is_some());
        self.field_axes.retain(|&i| {
            let axis = &self.axes[i];
            !axis.is_enemy(&self.units) || axis.active(&self.units)
        });
    }

    /// Reuse slots only after the previous complete Action. Revival has already resolved.
    pub(super) fn refill_queue(&mut self) -> Result<(), String> {
        if self.input.mechanics.queue_capacity.is_none() {
            return Ok(());
        }
        let mut retired = false;
        let queue = &self.input.waves[0];
        for slot in 0..self.queue_slots.len() {
            if self.queue_slots[slot].is_some_and(|i| self.units[i].alive()) {
                continue;
            }
            if !retired && self.queue_slots[slot].is_some() {
                self.retire_enemies();
                retired = true;
            }
            self.queue_slots[slot] = None;
            if self.queue_next == queue.len() {
                continue;
            }
            let spec = &queue[self.queue_next];
            let index = self.spawn_enemy(spec, slot)?;
            self.queue_slots[slot] = Some(index);
            self.queue_next += 1;
            trace!(
                self,
                "queue_spawn",
                index,
                None,
                None,
                Some(slot as f64),
                None
            );
        }
        Ok(())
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

    /// 根据当前战技点与执行者能量判断费用是否可支付。
    pub(super) fn affordable(&self, actor: usize, action: &Action) -> bool {
        let unit = &self.units[actor];
        let can_pay =
            action.energy_cost <= unit.energy && action.sp_cost <= self.sp[self.side(actor)];
        can_pay
            && match action.kind {
                ActionKind::Basic => true,
                ActionKind::Skill => !unit.modifiers.restricted(Permission::Skill),
                ActionKind::Ultimate => !unit.modifiers.restricted(Permission::Ultimate),
                ActionKind::FollowUp => !unit.modifiers.restricted(Permission::FollowUp),
            }
    }
}
