//! 事件只携带本次结算的数据，嵌套派发结束后恢复外层。
use crate::engine::*;

/// 事件保留原始单位或轴。只有单位来源能直接用于 `EventSource` 选人。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) enum Source {
    Unit(UnitId),
    Axis(usize),
}

impl From<UnitId> for Source {
    fn from(id: UnitId) -> Self {
        Self::Unit(id)
    }
}

impl Source {
    pub(in crate::engine) fn unit(self) -> Option<UnitId> {
        match self {
            Self::Unit(id) => Some(id),
            Self::Axis(_) => None,
        }
    }

    /// 命中别名、阵营与回放按当前轴主查询。计时条的主人仅用于排期。
    pub(super) fn combatant<F: DamageFormula>(self, state: &State<'_, F>) -> Option<UnitId> {
        match self {
            Self::Unit(id) => Some(id),
            Self::Axis(axis) => state.axes[axis].combatant(),
        }
    }
}

/// 事件内容和监听主体在回调前一起确定。可控召唤物按轴触发监听，来源仍为单位。
pub(super) struct AttackIdentity {
    pub(super) source: Source,
    pub(super) subject: Source,
}

/// 同步子任务可继承上层面板，或以单位身份指定本次状态面板。
pub(in crate::engine) enum SourceScope {
    InheritPanel(Option<timeline::SummonCast>),
    Unit(Option<std::sync::Arc<(Element, Stats)>>),
}

impl<F: DamageFormula> State<'_, F> {
    /// 次数限制和诊断记录总是保留执行轴，包含沿用主人伤害来源的普通召唤物。
    pub(in crate::engine) fn execution_source(
        &self,
        actor: UnitId,
        summon: Option<SummonId>,
    ) -> Source {
        summon.map_or(Source::Unit(actor), |id| {
            Source::Axis(self.summons[id.0].axis)
        })
    }

    /// 控制权可能随形态转移，面板修正按本次出手时的主人判断。
    pub(in crate::engine) fn current_summon_owner(&self) -> Option<UnitId> {
        self.current_summon
            .map(|cast| self.axes[self.summons[cast.id().0].axis].unit())
    }

    /// 伤害和受击事件沿用攻击的来源。可控轴的攻击起止另按轴名匹配监听。
    pub(in crate::engine) fn attack_source(&self, actor: UnitId) -> Source {
        self.attack_identity(actor).source
    }

    pub(super) fn attack_identity(&self, actor: UnitId) -> AttackIdentity {
        let unit = Source::Unit(actor);
        if let Some(cast) = self.current_summon {
            let summon = &self.summons[cast.id().0];
            let axis = Source::Axis(summon.axis);
            // 可控轴即使在动作末尾退场，攻击来源仍归当前出手单位。
            if summon.controlled {
                return AttackIdentity {
                    source: unit,
                    subject: axis,
                };
            }
            if summon.action.is_single_use_summon() {
                return AttackIdentity {
                    source: axis,
                    subject: axis,
                };
            }
        }
        AttackIdentity {
            source: unit,
            subject: unit,
        }
    }

    /// 即使子任务返回错误也逐层恢复出手身份。继承面板时仅切换召唤轴。
    pub(in crate::engine) fn with_source_scope<T>(
        &mut self,
        scope: SourceScope,
        run: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let summon = self.current_summon;
        let previous = match scope {
            SourceScope::InheritPanel(next) => {
                self.current_summon = next;
                None
            }
            SourceScope::Unit(panel) => {
                self.current_summon = None;
                Some(std::mem::replace(&mut self.modifier_snapshot, panel))
            }
        };
        let result = run(self);
        if let Some(panel) = previous {
            self.modifier_snapshot = panel;
        }
        self.current_summon = summon;
        result
    }
}

/// 命中末尾复用登记时的事件和选人输入。反应权限仅在同步回调内有效。
/// 临时变量、别名与状态攻击快照随响应保存，常驻变量和实时面板留在战斗状态。
#[derive(Clone)]
pub(super) struct CapturedResponse {
    executor: combat::DamageLife,
    source: Option<combat::DamageLife>,
    target: Option<combat::DamageLife>,
    attack: combat::AttackRef,
    event: EventContext,
    depth: u32,
    targets: state::TargetContext,
    primary: Option<UnitId>,
    summon: Option<timeline::SummonCast>,
    panel: Option<std::sync::Arc<(Element, Stats)>>,
    variables: crate::dynamic_scope::ScopeFrames,
    damage: state::DamageContext,
    aliases: Vec<(UnitId, AttackType, AttackType)>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 新事件从独立的标记和状态面板开始。嵌套与延后响应均在返回时恢复外围现场。
    pub(super) fn with_event_context<T>(
        &mut self,
        event: EventContext,
        depth: u32,
        reaction: Option<Reaction>,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer_event = std::mem::replace(&mut self.event, event);
        let outer_depth = std::mem::replace(&mut self.event_depth, depth);
        let outer_reaction = std::mem::replace(&mut self.reaction, reaction);
        let tag = self.damage_context.tag.take();
        let panel = self.modifier_snapshot.take();
        let result = run(self);
        self.modifier_snapshot = panel;
        self.damage_context.tag = tag;
        self.reaction = outer_reaction;
        self.event_depth = outer_depth;
        self.event = outer_event;
        result
    }

    pub(super) fn capture_response(&mut self, actor: UnitId) -> CapturedResponse {
        CapturedResponse {
            executor: self.damage_life(actor),
            source: self
                .event
                .source
                .and_then(|s| s.combatant(self))
                .map(|i| self.damage_life(i)),
            target: self.event.target.map(|i| self.damage_life(i)),
            attack: self.capture_attack(),
            event: self.event,
            depth: self.event_depth,
            targets: self.target_context,
            primary: self.bound_target,
            summon: self.current_summon,
            panel: self.modifier_snapshot.clone(),
            variables: self.dynamic_scopes.clone(),
            damage: self.damage_context,
            aliases: self.attack_type_aliases.clone(),
        }
    }
}

impl CapturedResponse {
    pub(super) fn execute<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        origin: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        let actor = self.executor.victim;
        // 旁观者仍可响应原生命的死亡。部署资格沿用轴签发的施放身份。
        if !state.units[actor].alive()
            || !self.executor.same_life(state)
            || self.source.is_some_and(|s| !s.same_life(state))
            || self.target.is_some_and(|t| !t.same_life(state))
            || self.summon.is_some_and(|cast| cast.owner(state).is_none())
        {
            return Ok(());
        }
        state.with_captured_attack(self.attack, |state| {
            state.with_event_context(self.event, self.depth, None, |state| {
                let variables = std::mem::replace(&mut state.dynamic_scopes, self.variables);
                let aliases = std::mem::replace(&mut state.attack_type_aliases, self.aliases);
                let damage = std::mem::replace(&mut state.damage_context, self.damage);
                state.modifier_snapshot = self.panel;
                let result =
                    state.with_source_scope(SourceScope::InheritPanel(self.summon), |state| {
                        state.execute_response(actor, origin, effects, self.primary, self.targets)
                    });
                state.damage_context = damage;
                state.attack_type_aliases = aliases;
                state.dynamic_scopes = variables;
                result
            })
        })
    }
}

/// 结算后的监听读取命中时的类别，此时外层攻击或提供别名的状态可能已结束。
#[derive(Clone, Copy)]
pub(in crate::engine) struct HitType {
    pub(in crate::engine) original: AttackType,
    pub(super) regarded_as: Option<AttackType>,
    implicit_follow_up: bool,
}

impl HitType {
    pub(in crate::engine) fn matches(self, kind: AttackType) -> bool {
        self.original.matches_attack_type(self.regarded_as, kind)
    }

    pub(in crate::engine) fn is_follow_up(self) -> bool {
        self.implicit_follow_up || self.matches(AttackType::Insert)
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn classify_hit(&self, source: Source, original: AttackType) -> HitType {
        let actor = source.combatant(self);
        HitType {
            original,
            regarded_as: actor.and_then(|i| self.regarded_hit_attack_type(i, original)),
            // 持续伤害在命中前仍可能处在追击动作中，只有默认直接命中继承动作类别。
            implicit_follow_up: original == AttackType::Direct
                && actor.is_some_and(|i| self.implicit_follow_up(i)),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageReport {
    pub tag: Option<u32>,
    pub attack: Option<state::AttackSnapshot>,
    pub amount: f64,
    pub target_total: f64,
    pub joint: bool,
    pub absorbed: f64,
    pub hp_loss: f64,
    pub critical: bool,
    pub lucky: bool,
    pub lethal: bool,
    pub additional: bool,
    pub shared: bool,
    /// 供伤后监听者识别灼烧，包括多种状态共用的持续伤害。
    pub burn: bool,
    pub break_damage: bool,
    pub counts_as_hit: bool,
    pub dot_element: Option<Element>,
    pub attack_type: Option<HitType>,
}

/// 同一事件只携带本次结算对应的结果。
#[derive(Clone, Copy, Default)]
pub(in crate::engine) enum EventResult {
    #[default]
    None,
    Effect(EffectKind),
    /// 召唤物技能以主人派发单位通知，另保留这次施放的具名轴供身份查询。
    SummonSkill {
        axis: usize,
    },
    Attack(state::AttackSnapshot),
    Received(Option<state::AttackSnapshot>, f64),
    PendingDamage {
        tag: Option<u32>,
        snapshot: Option<state::AttackSnapshot>,
        kind: Option<HitType>,
        additional: bool,
    },
    Damage(DamageReport),
    AppliedModifier {
        key: ModifierId,
        defense_down: bool,
    },
    ModifierWrite {
        key: ModifierId,
        before: Option<u32>,
        after: u32,
    },
    RejectedModifier(ModifierId),
    RemovedModifier(ModifierId),
    Resource {
        amount: f64,
        side: usize,
        energy: Option<resources::EnergyChange>,
    },
    Punchlines {
        amount: f64,
        total: f64,
    },
    DynamicValue(resources::ValueChange),
    Elapsed(f64),
    Shield {
        amount: f64,
        key: Option<u32>,
    },
    DirectLoss(f64),
    /// 本次生命变化从零恢复到正值。具体治疗量由治疗事件携带。
    RecoveredFromZero,
    Consumption {
        change: resources::ValueChange,
    },
    Healing(resources::ValueChange),
}

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct EventContext {
    pub source: Option<Source>,
    pub target: Option<UnitId>,
    pub change: EventResult,
}

impl EventContext {
    /// 仅当前召唤技能通知附带施放轴。嵌套的资源、伤害通知沿用自己的来源。
    pub(super) fn summon_skill_axis(&self) -> Option<usize> {
        match self.change {
            EventResult::SummonSkill { axis } => Some(axis),
            _ => None,
        }
    }

    pub(super) fn modifier_write(
        target: UnitId,
        mark: crate::modifiers::ActiveModifier,
        before: Option<u32>,
    ) -> Self {
        Self::for_unit(
            mark.source,
            target,
            EventResult::ModifierWrite {
                key: mark.id,
                before,
                after: mark.stacks,
            },
        )
    }

    pub(in crate::engine) fn for_unit(
        source: impl Into<Source>,
        target: UnitId,
        change: EventResult,
    ) -> Self {
        Self {
            source: Some(source.into()),
            target: Some(target),
            change,
        }
    }

    pub(in crate::engine) fn damage(&self) -> Option<DamageReport> {
        match self.change {
            EventResult::Damage(d) => Some(d),
            _ => None,
        }
    }

    pub(in crate::engine) fn attack_snapshot(&self) -> Option<state::AttackSnapshot> {
        match self.change {
            EventResult::Attack(snapshot) => Some(snapshot),
            EventResult::Received(snapshot, _) => snapshot,
            EventResult::PendingDamage { snapshot, .. } => snapshot,
            EventResult::Damage(report) => report.attack,
            _ => None,
        }
    }

    fn attack(&self) -> Result<state::AttackSnapshot, String> {
        self.attack_snapshot()
            .ok_or_else(|| "event value requires attack context".into())
    }

    pub(in crate::engine) fn value(
        &self,
        field: EventValue,
        live: Option<&state::AttackSnapshot>,
    ) -> Result<f64, String> {
        use EventValue::*;
        let energy = || match self.change {
            EventResult::Resource {
                energy: Some(change),
                ..
            } => Ok(change),
            _ => Err("requested energy requires an energy event"),
        };
        match (field, self.change) {
            (AttackId, _) => Ok(self.attack()?.id as f64),
            (SegmentIndex, _) => Ok(f64::from(self.attack()?.segment_index)),
            (HitIndex, _) => Ok(f64::from(self.attack()?.hit_index)),
            (TargetAttackDamage, EventResult::Received(_, amount)) => Ok(amount),
            (TargetAttackDamage, EventResult::Damage(report)) => Ok(report.target_total),
            (TargetAttackDamage, _) => {
                Err("target attack damage requires damage or unit_attacked".into())
            }
            (AttackDamage, _) => {
                let snapshot = self.attack()?;
                Ok(live
                    .filter(|a| a.id == snapshot.id)
                    .unwrap_or(&snapshot)
                    .damage_total)
            }
            (TargetCount, _) => Ok(self.attack()?.target_count as f64),
            (ToughnessLoss, _) => Ok(self.attack()?.toughness_loss),
            (
                ResourceAmount,
                EventResult::Resource { amount, .. } | EventResult::Punchlines { amount, .. },
            ) => Ok(amount),
            (PunchlineTotal, EventResult::Punchlines { total, .. }) => Ok(total),
            (PunchlineTotal, _) => Err("event value requires punchline gain".into()),
            (ResourceAmount, _) => Err("event value requires resource change".into()),
            (ModifierStacksBefore, EventResult::ModifierWrite { before, .. }) => {
                Ok(f64::from(before.unwrap_or(0)))
            }
            (ModifierStacksAfter, EventResult::ModifierWrite { after, .. }) => Ok(f64::from(after)),
            (ModifierStacksBefore | ModifierStacksAfter, _) => {
                Err("event value requires modifier write".into())
            }
            (DynamicValueBefore, EventResult::DynamicValue(change)) => Ok(change.before),
            (DynamicValueAfter, EventResult::DynamicValue(change)) => Ok(change.after),
            (DynamicValueDelta, EventResult::DynamicValue(change)) => Ok(change.actual),
            (DynamicValueBefore | DynamicValueAfter | DynamicValueDelta, _) => {
                Err("event value requires dynamic value change".into())
            }
            (RequestedEnergy, _) => Ok(energy()?.requested),
            (EnergyDelta, _) => Ok(energy()?.actual),
            (EnergyOverflowAmount, _) => Ok(energy()?.overflow),
            (ElapsedAv, EventResult::Elapsed(delta)) => Ok(delta),
            (ElapsedAv, _) => Err("event value requires time advance".into()),
            (ShieldAmount, EventResult::Shield { amount, .. }) => Ok(amount),
            (ShieldAmount, _) => Err("event value requires shield".into()),
            (HpLoss, EventResult::DirectLoss(loss)) => Ok(loss),
            // 余额扣减有符号，损血和费用读数按正值报告。
            (HpLoss | HpConsumed, EventResult::Consumption { change }) => Ok(-change.actual),
            (RequestedHpCost, EventResult::Consumption { change }) => Ok(-change.requested),
            (Healing, EventResult::Healing(change)) => Ok(change.requested),
            (EffectiveHealing, EventResult::Healing(change)) => Ok(change.actual),
            (Overhealing, EventResult::Healing(change)) => Ok(change.overflow),
            (Damage, EventResult::Damage(d)) => Ok(d.amount),
            (ShieldAbsorbed, EventResult::Damage(d)) => Ok(d.absorbed),
            (HpLoss, EventResult::Damage(d)) => Ok(d.hp_loss),
            (EffectiveDamage, EventResult::Damage(d)) => Ok(d.absorbed + d.hp_loss),
            (Damage | ShieldAbsorbed | EffectiveDamage, _) => {
                Err("event value requires damage context".into())
            }
            (HpLoss, _) => Err("event HP loss requires damage context or direct HP loss".into()),
            (RequestedHpCost | HpConsumed, _) => Err("event value requires HP consumption".into()),
            (Healing | EffectiveHealing | Overhealing, _) => {
                Err("event value requires healing".into())
            }
        }
    }

    pub(in crate::engine) fn damage_tag(&self) -> Option<u32> {
        match self.change {
            EventResult::PendingDamage { tag, .. } => tag,
            _ => self.damage().and_then(|d| d.tag),
        }
    }

    pub(in crate::engine) fn hit_type(&self) -> Option<HitType> {
        match self.change {
            EventResult::PendingDamage { kind, .. } => kind,
            _ => self.damage().and_then(|d| d.attack_type),
        }
    }

    pub(in crate::engine) fn matches(&self, actor: UnitId, flag: EventFlag) -> bool {
        if let EventResult::PendingDamage {
            kind, additional, ..
        } = self.change
        {
            match flag {
                EventFlag::BreakDamage => return kind.is_none(),
                EventFlag::AdditionalDamage => return additional,
                _ => {}
            }
        }
        match flag {
            EventFlag::SourceIsSelf => self.source.and_then(Source::unit) == Some(actor),
            EventFlag::TargetIsSelf => self.target == Some(actor),
            EventFlag::EnergyTag(tag) => matches!(self.change,
                EventResult::Resource { energy: Some(change), .. } if change.tag == Some(tag)
            ),
            EventFlag::RecoveredFromZero => matches!(self.change, EventResult::RecoveredFromZero),
            EventFlag::DefenseDownApplied => {
                matches!(
                    self.change,
                    EventResult::AppliedModifier {
                        defense_down: true,
                        ..
                    }
                )
            }
            EventFlag::HpConsumption => matches!(self.change, EventResult::Consumption { .. }),
            EventFlag::Critical => self.damage().is_some_and(|d| d.critical),
            EventFlag::LuckyHit => self.damage().is_some_and(|d| d.lucky),
            EventFlag::AdditionalDamage => self.damage().is_some_and(|d| d.additional),
            EventFlag::JointAttack => self.damage().is_some_and(|d| d.joint),
            EventFlag::BreakDamage => self.damage().is_some_and(|d| d.break_damage),
            EventFlag::BurnDamage => self
                .damage()
                .is_some_and(|d| d.burn || d.dot_element == Some(Element::Fire)),
            EventFlag::SharedDamage => self.damage().is_some_and(|d| d.shared),
            EventFlag::Lethal => self.damage().is_some_and(|d| d.lethal),
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::engine) struct EventLimits {
    action: Vec<(Source, u32, u32)>,
    turn: Vec<(Source, u32, u32)>,
    until_end: Vec<(Source, u32, u32)>,
    owner_turn: Vec<(Source, u32, u32)>,
    in_action: bool,
    in_turn: bool,
}

impl EventLimits {
    /// 开始响应、到期回调及其嵌套事件都使用新额度。没有订阅者时也照常切换。
    pub(super) fn enter(&mut self, event: BattleEvent, subject: Option<Source>) {
        match event {
            Action::START => {
                self.action.clear();
                self.in_action = true;
            }
            BattleEvent::TurnStart => {
                self.owner_turn
                    .retain(|(owner, _, _)| Some(*owner) != subject);
                self.turn.clear();
                self.in_turn = true;
            }
            _ => {}
        }
    }

    /// 结束响应仍属于当前动作或自然回合，返回后才关闭额度。
    pub(super) fn leave(&mut self, event: BattleEvent) {
        match event {
            Action::END => self.in_action = false,
            BattleEvent::TurnEnd => {
                self.in_turn = false;
                self.until_end.clear();
            }
            _ => {}
        }
    }

    pub(super) fn consume(
        &mut self,
        scope: LimitScope,
        owner: Source,
        key: u32,
        max: u32,
    ) -> Result<bool, String> {
        if max == 0 {
            return Err("limited effect requires positive max_uses".into());
        }
        let counts = match scope {
            LimitScope::UntilTurnEnd => &mut self.until_end,
            LimitScope::OwnerTurn => &mut self.owner_turn,
            LimitScope::Action if self.in_action => &mut self.action,
            LimitScope::NaturalTurn if self.in_turn => &mut self.turn,
            _ => return Ok(false),
        };
        if let Some((_, _, used)) = counts
            .iter_mut()
            .find(|(unit, id, _)| *unit == owner && *id == key)
        {
            if *used >= max {
                return Ok(false);
            }
            *used += 1;
        } else {
            counts.push((owner, key, 1));
        }
        Ok(true)
    }
}
