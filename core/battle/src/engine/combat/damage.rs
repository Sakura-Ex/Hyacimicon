//! 逐命中计算属性、暴击和伤害，再分派命中与死亡事件。
use super::{DamagePreview, DamageRoll, DamageSequence, DamageSource};
use crate::engine::resolution_batch::{BatchEntries, Duplicate};
use crate::engine::resources::{ChangeReason, ValueChange};
use crate::engine::*;
use crate::model::AttackShareRecipient;
mod dots;
mod hit;
mod segment;
pub(in crate::engine) use dots::{DotTick, DotTrigger};
pub(in crate::engine) use segment::DamageBatch;

impl AttackType {
    /// 原类别或当前来源的别名匹配时，本次命中满足该类别。
    pub(in crate::engine) fn matches_attack_type(
        self,
        alias: Option<Self>,
        required: Self,
    ) -> bool {
        self == required || alias == Some(required)
    }
}

/// 本击看到的状态与主目标身份。扣血前的回调结束后才确认本击。
#[derive(Default)]
pub(in crate::engine) struct HitCredit {
    actor: Option<UnitId>,
    /// 受击响应结束后、计算伤害前的回放位置。命中失效时直接丢弃。
    #[cfg(feature = "diagnostics")]
    trace_position: usize,
    primary: bool,
    modifiers: Vec<ModifierId>,
    entanglement: Option<state::BreakRef>,
    companion: Option<usize>,
    /// 普通与追击可以同时成立。按本击的施加者和类别登记。
    group_marks: Vec<(UnitId, ModifierId, bool)>,
}

/// 一次即时结算或整批分摊共用的记录。付款中嵌套的伤害使用自己的批次。
#[derive(Default)]
struct DamageSettlement {
    #[cfg(feature = "diagnostics")]
    inserted_targets: usize,
}

impl DamageSettlement {
    fn confirm<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        credit: &HitCredit,
        life: DamageLife,
        amount: f64,
    ) {
        let victim = life.victim;
        // 联动按本击查询到的出手者记录，命中名单归所属攻击帧。
        if let Some(index) = credit.companion {
            state.companions.record(index, victim, amount);
        }
        let Some(actor) = credit.actor else {
            return;
        };
        if credit.primary {
            state.attack.group_primary_hit = Some(victim);
            state.attack.original_hit |= state.attack.original_target == Some(victim);
        }
        for &id in &credit.modifiers {
            state.attack.hit_modifiers.record_once(id);
        }
        for &mark in &credit.group_marks {
            state.attack.group_marks.record_once(mark);
        }
        if actor != victim {
            state.attack.confirm_recipient(life);
        }
        if state.attack.record_hit_counts(victim) {
            #[cfg(feature = "diagnostics")]
            if state.interval_trace && state.trace {
                self.trace_target(state, actor, victim, credit.trace_position);
            }
            // 首次实际命中才叠层。回调驱散或重挂后，旧实例的引用会失效。
            if let Some(status) = credit.entanglement.and_then(|r| r.get_mut(state)) {
                status.add_stacks(1);
            }
        }
    }

    /// 原命中按预览顺序提交。只有本批先前补入的目标会移动后续预留位置。
    /// 付款回调从批次预览结束后开始写入，嵌套命中的位置由它自己的批次维护。
    #[cfg(feature = "diagnostics")]
    fn trace_target<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        actor: UnitId,
        victim: UnitId,
        position: usize,
    ) {
        let start = position + self.inserted_targets;
        // 分摊或付款回调写满了区间。保留按事件顺序截取的前缀，让末条为更早的命中腾位。
        if start < TRACE_LIMIT && state.events.len() == TRACE_LIMIT {
            state.events.pop();
            state.trace_truncated = true;
        }
        let end = state.events.len();
        trace!(state, "hit_target", state.attack_source(actor), victim);
        if state.events.len() == end {
            return;
        }
        self.inserted_targets += 1;
        let shifted = &mut state.events[start..];
        shifted.rotate_right(1);
        for (i, event) in shifted.iter_mut().enumerate() {
            event.index = (start + i) as u32;
        }
    }
}

/// 攻击倍率和固定值仍在原位置求值。仅逐击攻击加成跟随命中前的层数变化。
#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageBase {
    pub(in crate::engine) amount: f64,
    attack_ratio: f64,
    initial_bonus: f64,
}

impl From<f64> for DamageBase {
    fn from(amount: f64) -> Self {
        Self {
            amount,
            attack_ratio: 0.,
            initial_bonus: 0.,
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn scaled_damage_base(
        &self,
        actor: UnitId,
        scale: Scale,
        ratio: f64,
        flat: f64,
    ) -> Result<DamageBase, String> {
        let amount = finite(self.scale(actor, scale)? * ratio + flat, "base damage")?;
        if !matches!(scale, Scale::Attack) || ratio == 0. {
            return Ok(amount.into());
        }
        let initial_bonus = self.units[actor]
            .modifiers
            .delta(Property::HitAttackAddedRatio)?;
        Ok(DamageBase {
            amount,
            attack_ratio: ratio,
            initial_bonus,
        })
    }

    pub(in crate::engine) fn base_at_hit(
        &self,
        actor: UnitId,
        base: DamageBase,
    ) -> Result<f64, String> {
        if base.attack_ratio == 0. {
            return Ok(base.amount);
        }
        let bonus = self.units[actor]
            .modifiers
            .delta(Property::HitAttackAddedRatio)?;
        if bonus == base.initial_bonus {
            return Ok(base.amount);
        }
        let white = self.base_attack_stat(actor);
        finite(
            base.amount + white * (bonus - base.initial_bonus) * base.attack_ratio,
            "base damage at hit",
        )
    }
}

pub(in crate::engine) enum DamageOrigin {
    /// 主动攻击在实际扣血时确认命中登记。
    Attack(HitCredit),
    /// 独立伤害与周期结算直接扣血。
    Direct,
    Break,
    BreakDot(Element),
    SuperBreak,
    Additional {
        counts_as_hit: bool,
    },
    /// 保留原目标，后续回调使其退场时一并取消旧生命的分摊。
    Shared {
        original: DamageLife,
        recipient: Option<AttackShareRecipient>,
        from_additional: bool,
    },
}

impl DamageOrigin {
    fn attack_actor(&self) -> Option<UnitId> {
        match self {
            Self::Attack(credit) => credit.actor,
            _ => None,
        }
    }
}

/// 扣血和攻击记账已经完成。代偿或同段后续付款可在通知前改变生命归属。
struct AppliedHit {
    life: DamageLife,
    pool: UnitId,
    context: EventContext,
    broken: Vec<shield::Layer>,
    zero: bool,
    scope: state::TargetContext,
}

impl state::AttackFrame {
    /// 预览与提交共用序号和整次攻击的去重规则。组末受击名单只在提交时登记。
    fn record_hit_counts(&mut self, victim: UnitId) -> bool {
        let first = self.targets.record_once(victim);
        if let Some(attack) = &mut self.snapshot {
            attack.hit_index += 1;
            attack.target_count = self.targets.len();
        }
        first
    }

    /// 首次直接命中才获得组末受击资格。内层先确认时，一并接收此前已扣的附伤和分摊。
    fn confirm_recipient(&mut self, life: DamageLife) {
        let Some(group) = &mut self.segment_targets else {
            return;
        };
        let prior = self
            .pending_hits
            .iter_mut()
            .find(|(pending, _)| *pending == life)
            .map_or(0., |(_, damage)| std::mem::take(damage));
        group.record_by((life.victim, prior), Duplicate::KeepFirst, |&(id, _)| id);
    }

    /// 同帧只写一处。已经确认的目标优先，待确认的原命中按生命和共生主体区分。
    fn group_damage_mut(&mut self, life: DamageLife) -> Option<&mut f64> {
        let group = self.segment_targets.as_mut()?;
        if let Some((_, total)) = group.iter_mut().find(|(id, _)| *id == life.victim) {
            return Some(total);
        }
        self.pending_hits
            .iter_mut()
            .find(|(pending, _)| *pending == life)
            .map(|(_, total)| total)
    }
}

impl state::CombatUnit<'_> {
    fn can_receive_share(&self, recipient: Option<AttackShareRecipient>) -> bool {
        self.alive()
            || (recipient == Some(AttackShareRecipient::AliveOrPendingZero) && self.pending_zero)
    }
}

/// 共生部位独立受击，死亡、复活和转阶段还要核对实际扣血的主体。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct DamageLife {
    pub(in crate::engine) victim: UnitId,
    target: state::LifeVersion,
    pool: state::LifeRef,
}

impl DamageLife {
    /// 复查受击者和当前生命池主体的身份与版本。延后任务和分摊可各自判断执行资格。
    pub(in crate::engine) fn same_life<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self == state.damage_life(self.victim)
    }

    /// 同段中已经扣至零的份额仍在等待统一的救援和退场判定。
    fn in_segment<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.same_life(state)
            && (state.units[self.victim].alive() || state.pending_target_on_field(self.victim))
    }

    /// 普通命中还要求受击者此刻可命中，包括原伤害范围内允许继续命中的归零者。
    pub(in crate::engine) fn is_current<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        state.can_hit(self.victim) && self.same_life(state)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同时记录生命池主体。新旧主体的阶段和剩余复活次数可能恰好相同。
    pub(in crate::engine) fn damage_life(&self, victim: UnitId) -> DamageLife {
        DamageLife {
            victim,
            target: self.life_ref(victim).version(),
            pool: self.life_ref(self.hp_recipient(victim)),
        }
    }

    /// 本击的加成与削韧判定计入匹配的隐藏弱点。只读计算结束后恢复可见性，
    /// 让后续回调和同段其他目标看到已经结算的命中。
    pub(in crate::engine) fn with_hit_weakness<T>(
        &mut self,
        victim: UnitId,
        element: Option<Element>,
        read: impl FnOnce(&Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let Some(element) = element else {
            return read(self);
        };
        let previous = self.units[victim].secret_weakness;
        self.reveal_weakness(victim, element);
        let result = read(self);
        self.units[victim].secret_weakness = previous;
        result
    }

    /// 监听器另起攻击时优先使用自己的帧。附伤可沿用触发事件中同一攻击的快照。
    fn damage_attack_snapshot(&self, additional: bool) -> Option<state::AttackSnapshot> {
        self.attack_snapshot().or_else(|| {
            if !additional {
                return None;
            }
            let frame = self.attack.snapshot?;
            self.event.attack_snapshot().filter(|a| a.id == frame.id)
        })
    }

    fn attack_guards(&self, source: Source, victim: UnitId, additional: bool) -> bool {
        self.attack.guarded_target == Some(victim)
            && self.attack.owner == source.unit()
            && !self.attack.completed
            && self.damage_attack_snapshot(additional).is_some()
    }

    /// 独立于选敌通知，保留每段与每个目标。嵌套结算切换生命后放弃原命中。
    pub(in crate::engine) fn before_damage_roll(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: EffectOrigin<'_>,
        preview: DamagePreview,
    ) -> Result<bool, String> {
        use DamagePreview::*;
        let event = BattleEvent::BeforeDamage;
        if !self.listeners.observes(event) {
            return Ok(true);
        }
        let additional = matches!(preview, Additional(_));
        let kind = match preview {
            Attack(kind) | Additional(kind) => Some(kind),
            Periodic => Some(AttackType::Dot),
            Break => None,
        };
        let life = self.damage_life(victim);
        // 命中前事件预览本击序号与目标数，实际记录等嵌套结算通过后再写入。
        let mut snapshot = self.damage_attack_snapshot(additional);
        if matches!(preview, Attack(_)) && self.attack.owner == Some(actor) {
            if let Some(next) = &mut snapshot {
                next.hit_index += 1;
                next.target_count =
                    self.attack.targets.len() + usize::from(!self.attack.targets.contains(&victim));
            }
        }
        let change = EventResult::PendingDamage {
            tag: self.damage_context.tag,
            snapshot,
            kind: kind.map(|k| self.classify_hit(actor.into(), k)),
            additional,
        };
        let source = match preview {
            Attack(_) | Additional(_) => self.attack_source(actor),
            Periodic | Break => actor.into(),
        };
        let context = EventContext::for_unit(source, victim, change);
        self.dispatch_event(event, context.source, Some(action), None, context)?;
        Ok(life.is_current(self))
    }

    /// 按攻击者与受击者之间的状态来源，计算额外易伤和减伤后保留的比例。
    fn pair_modifiers(&self, actor: Option<UnitId>, victim: UnitId) -> (f64, f64) {
        let mut vulnerability = 0.;
        let mut retention = 1.;
        let Some(actor) = actor else {
            return (vulnerability, retention);
        };
        let mut challenged = false;
        for mark in self.units[actor].modifiers.instances_from(Some(victim)) {
            for &(property, value) in &mark.values {
                if property == Property::VulnerabilityToSource {
                    challenged = true;
                    vulnerability += value * f64::from(mark.state.stacks);
                }
            }
        }
        let book = &self.units[victim].modifiers;
        for mark in &book.instances {
            for &(property, value) in &mark.values {
                match property {
                    Property::VulnerabilityFromSource if mark.state.source == actor => {
                        vulnerability += value * f64::from(mark.state.stacks);
                    }
                    Property::ReductionOutsideTaunt
                        if !challenged && !book.reduction_disabled() =>
                    {
                        retention *= 1. - value;
                    }
                    _ => {}
                }
            }
        }
        (vulnerability, retention)
    }

    /// 将目标面板与当前状态合成同一个易伤乘区。
    fn target_vulnerability(
        &self,
        source: Option<DamageSource>,
        victim: UnitId,
        is_break: bool,
        pair_bonus: f64,
    ) -> Result<f64, String> {
        let defender = &self.units[victim];
        let extra = self
            .rules()
            .support_costs
            .get(&defender.spec.rule_id)
            .map_or(0.0, |cost| cost.extra(defender.health.max_hp));
        let break_bonus = if is_break {
            self.total(victim, Attribute::BreakVulnerability)?
        } else {
            0.
        };
        let low_hp = if defender.hp <= defender.health.max_hp * 0.5 {
            defender.modifiers.delta(Property::VulnerabilityBelowHalf)?
        } else {
            0.
        };
        let mut vulnerability = finite(
            self.total(victim, Attribute::Vulnerability)? + extra + break_bonus + low_hp,
            "combined vulnerability",
        )?;
        if vulnerability < -1.0 {
            return Err("combined vulnerability must be >= -1".into());
        }
        if let (true, Some(source)) = (is_break, source) {
            vulnerability += defender
                .modifiers
                .source_delta(Property::BreakVulnerabilityFromSource, source.actor);
        }
        vulnerability += pair_bonus;
        let outgoing = match source {
            Some(source) => self.total(source.panel, Attribute::OutgoingVulnerability)?,
            None => 0.,
        };
        Ok(vulnerability + outgoing)
    }

    /// 按实际攻击者登记命中，按面板持有者读取伤害属性。
    pub(in crate::engine) fn damage_hits(
        &mut self,
        source: impl Into<DamageSource>,
        action: EffectOrigin<'_>,
        base: impl Into<DamageBase>,
        roll: DamageRoll,
        mut sequence: DamageSequence<'_>,
    ) -> Result<(), String> {
        let source = source.into();
        let base = base.into();
        let (standard, can_crit) = match roll {
            DamageRoll::Normal { can_crit } => (true, can_crit),
            DamageRoll::Critical(_) => (true, true),
            DamageRoll::Base | DamageRoll::Pure => (false, false),
        };
        if !standard && (!base.amount.is_finite() || base.amount < 0.) {
            return Err("invalid formula damage".into());
        }
        let nonlethal = matches!(sequence, DamageSequence::Nonlethal(_));
        let counts_as_hit = match sequence {
            DamageSequence::Additional { counts_as_hit, .. } => counts_as_hit,
            _ => false,
        };
        let (target, hits, additional) = match sequence {
            DamageSequence::Nonlethal(target) => (target, 1, false),
            DamageSequence::Attack(target, hits) => (target, hits, false),
            DamageSequence::Additional { target, .. } => (target, 1, true),
            DamageSequence::Dynamic(_) => (Target::ContextTarget, 1, false),
            DamageSequence::LinkedAdditional(_) => (Target::ContextTarget, 1, true),
        };

        let DamageSource { actor, panel, .. } = source;
        let linked = self.is_linked_actor(actor);
        let factor = if standard && self.units[actor].ally && !self.is_opening_event(actor) {
            self.rules().ally_damage_factor
        } else {
            1.0
        };
        for _ in 0..hits {
            // 公式伤害先选人，再在逐目标回调前复查联动出手者。
            if standard && linked && !self.can_act(actor) {
                break;
            }
            let segment = !additional && self.begin_segment();
            let mut victims = self.impact_targets(actor, action, target)?;
            let guard = if additional {
                None
            } else {
                self.before_attack_hits(actor, action, victims.as_mut_slice())?;
                self.guard_candidate(actor, target, victims.as_mut_slice())
            };
            let mut local = DamageBatch::default();
            let batch = match &mut sequence {
                DamageSequence::Dynamic(batch) | DamageSequence::LinkedAdditional(batch) => {
                    &mut **batch
                }
                _ => {
                    local = self.damage_batch(victims.as_mut_slice());
                    &mut local
                }
            };
            for victim in victims {
                self.recheck_damage_batch(batch);
                if (linked && !self.can_act(actor)) || !source.available(self) {
                    break;
                }
                // An earlier recipient's callbacks can remove a later AoE target.
                if !self.can_hit(victim) {
                    continue;
                }
                check_nonnegative(factor, "ally_damage_factor must be finite and non-negative")?;
                if !additional && !self.before_attack_damage(actor, victim, action, guard, batch)? {
                    continue;
                }
                let attack_type = self.hit_attack_type(actor);
                let preview = if additional {
                    DamagePreview::Additional(attack_type)
                } else if attack_type == AttackType::Dot {
                    DamagePreview::Periodic
                } else {
                    DamagePreview::Attack(attack_type)
                };
                if !source.available(self)
                    || !self.before_damage_roll(actor, victim, action, preview)?
                {
                    continue;
                }
                if (linked && !self.can_act(actor)) || !source.available(self) {
                    break;
                }
                let mut origin = if additional {
                    DamageOrigin::Additional { counts_as_hit }
                } else {
                    DamageOrigin::Attack(self.prepare_hit_credit(actor, victim, target))
                };
                if !standard {
                    let amount = self.base_at_hit(actor, base)?;
                    if amount < 0. {
                        return Err("invalid formula damage".into());
                    }
                    let compute = |state: &Self, victim| {
                        if matches!(roll, DamageRoll::Base) {
                            return Ok(amount);
                        }
                        let mut attacker = state.units[actor].spec.stats.clone();
                        attacker.defense_reduction = 0.;
                        attacker.defense_ignore = 0.;
                        attacker.resistance_penetration = 0.;
                        attacker.independent_multiplier = 1.;
                        let (mut input, retention) = state.hit_input(
                            None,
                            victim,
                            amount,
                            &attacker,
                            state.damage_context.element,
                        )?;
                        input.damage_bonus = 0.;
                        math::damage_with_retention(&input, false, retention)
                    };
                    let hit = DamageResult {
                        nonlethal,
                        ..DamageResult::from(compute(self, victim)?)
                    };
                    let plan = self.plan_hit(actor, victim, hit, origin);
                    self.split_hit(batch, action, plan, |state, target, _| {
                        compute(state, target)
                    })?;
                    continue;
                }
                let element = self.damage_context.element;
                let mut attacker = match self.modifier_snapshot.as_deref() {
                    // 欢愉伤害按本击元素取穿透，借用者可缺省该元素的普通增伤。
                    _ if source.has_explicit_panel() && attack_type == AttackType::Elation => {
                        self.attack_panel(panel, element)?
                    }
                    _ if panel != actor => self.attack_stats(panel, element)?,
                    Some((e, stats)) if additional && Some(*e) == element => stats.clone(),
                    _ => self.attack_stats(actor, element)?,
                };
                let victim_id = self.rule_id(victim);
                if !self.units[victim].ally && self.elite_or_boss(victim_id) {
                    attacker.damage_bonus += self.units[panel]
                        .modifiers
                        .delta(Property::DamageBonusAgainstElite)?;
                }
                // 联合攻击会切换攻击帧的来源，动作类别仍归原施放者。
                let direct = !additional && self.event_depth == 0;
                if let (DamageOrigin::Attack(credit), Some(id)) =
                    (&mut origin, action.action().filter(|_| direct))
                {
                    credit.companion = self.companions.before_hit(
                        actor,
                        id,
                        || self.axes[self.primary(actor)].speed,
                        &mut attacker.damage_bonus,
                    );
                }
                let rule = hit::HitRuleInput {
                    kind: HitKind::Attack(attack_type),
                    action: self
                        .caster_action(actor)
                        .filter(|_| direct && self.attack.owner == Some(actor))
                        .map(|a| a.kind),
                    alias: self.regarded_hit_attack_type(actor, attack_type),
                    element,
                    base_break_effect: 0.,
                };
                self.apply_attack_bonuses(source, victim, rule, can_crit, &mut attacker)?;
                if let DamageRoll::Critical(damage) = roll {
                    attacker.crit_rate = 1.;
                    attacker.crit_damage = damage;
                }
                let base = self.base_at_hit(panel, base)?;
                let base = if additional
                    || matches!(attack_type, AttackType::Dot | AttackType::TrueDamage)
                {
                    base
                } else {
                    base + self.units[victim]
                        .modifiers
                        .source_delta(Property::HitBaseFromSource, actor)
                };
                let received_follow_up =
                    rule.is(AttackType::Insert) || self.implicit_follow_up(actor);
                let recipient_context = |state: &Self,
                                         target: UnitId,
                                         crit_rate|
                 -> Result<_, String> {
                    let (mut input, retention) =
                        state.hit_input(Some(source), target, base, &attacker, element)?;
                    let recipient = &state.units[target].modifiers;
                    if attack_type == AttackType::Elation {
                        input.vulnerability += recipient.delta(Property::ElationVulnerability)?;
                    }
                    if received_follow_up {
                        input.vulnerability += recipient.delta(Property::InsertVulnerability)?;
                        input.crit_damage += recipient.delta(Property::InsertCritDamageTaken)?;
                    }
                    if rule.is(AttackType::Ultimate) {
                        input.vulnerability += recipient.delta(Property::UltimateVulnerability)?;
                    }
                    Ok(HitContext {
                        source,
                        victim: target,
                        action,
                        kind: rule.kind,
                        direct_action: rule.action,
                        input,
                        retention,
                        factor,
                        crit_rate,
                    })
                };
                let primary =
                    recipient_context(self, victim, can_crit.then_some(attacker.crit_rate))?;
                let result = DamageResult {
                    nonlethal,
                    ..self.calculate_damage(primary)?
                };
                let plan = self.plan_hit(actor, victim, result, origin);
                self.split_hit(batch, action, plan, |state, target, hit| {
                    let mut shared = recipient_context(state, target, None)?;
                    // 同一命中共用暴击和幸运判定，各承伤者单独结算防御与减伤。
                    let crit = if hit.critical {
                        1. + shared.input.crit_damage
                    } else {
                        1.
                    };
                    shared.factor = factor * crit * hit.lucky_multiplier.unwrap_or(1.);
                    Ok(state.calculate_damage(shared)?.amount)
                })?;
            }
            self.finish_damage_batch(action, local)?;
            self.end_segment(actor, action, segment)?;
        }
        Ok(())
    }

    fn damage_distribution(
        &self,
        attacker: UnitId,
        victim: UnitId,
        additional: bool,
    ) -> Vec<(UnitId, f64, Option<AttackShareRecipient>)> {
        let rules = self.rules();
        if rules.damage_shares.is_empty() && rules.team_damage_shares.is_empty() {
            return Vec::new();
        }
        for m in &self.units[victim].modifiers.instances {
            let source = m.state.source;
            let id = m.state.id;
            let rule = &self.modifier_index[id];
            let guard = &self.units[source];
            if let Some(ratio) = rule.share {
                // 原命中正在分配份额。附伤须已在本次攻击的名单中，收尾时沿用冻结的前缀。
                let targets = &self.attack.targets;
                let count = self.attack.finished_len.unwrap_or(targets.len());
                let eligible = rule.attack_share.is_none()
                    || (self.damage_context.attack_type != Some(AttackType::Dot)
                        && self.attack.owner == Some(attacker)
                        && self.damage_attack_snapshot(additional).is_some()
                        && !self.attack.completed
                        && attacker != victim
                        && (!additional || targets[..count].contains(&victim)));
                if victim != source && eligible && guard.can_receive_share(rule.attack_share) {
                    return vec![(source, ratio, rule.attack_share)];
                }
            }
            let Some(priority) = rule.team_share else {
                continue;
            };
            if !guard.alive() || !self.units[victim].on_row(BattleRow::Front) {
                continue;
            }
            let mut team: Vec<_> = self
                .entrants()
                .filter(|(i, unit)| {
                    *i != victim
                        && unit.alive()
                        && unit.on_row(BattleRow::Front)
                        && unit
                            .modifiers
                            .instances_from(Some(source))
                            .any(|other| other.state.id == id)
                })
                .map(|(i, _)| (i, 0., None))
                .collect();
            let first = |i: UnitId| {
                matches!(
                    self.units[i].position,
                    Some(BattlePosition::Line { slot: 0, .. })
                )
            };
            let count = team.len() as f64;
            let priority =
                priority.filter(|_| first(victim) || team.iter().any(|&(i, _, _)| first(i)));
            for (i, ratio, _) in &mut team {
                *ratio = match priority {
                    Some(weight) if first(*i) => weight,
                    Some(weight) => (1. - weight) / count,
                    None => 1. / (count + 1.),
                };
            }
            return team;
        }
        Vec::new()
    }

    fn barrier_blocks(&self, victim: UnitId, kind: HitKind) -> Result<bool, String> {
        Ok(
            !matches!(kind, HitKind::Attack(AttackType::Dot) | HitKind::BreakDot)
                && self.units[victim]
                    .modifiers
                    .delta(Property::BlockDamageExcludeDot)?
                    > 0.,
        )
    }

    pub(in crate::engine) fn guard_candidate(
        &self,
        actor: UnitId,
        selector: Target,
        victims: &[UnitId],
    ) -> Option<UnitId> {
        let event = BattleEvent::BeforeFrontCharacterDamage;
        if self.units[actor].ally
            || !self.listeners.observes(event)
            || self.attack.guard_offered
            || !self.attack.is_current(actor, self.event_depth)
        {
            return None;
        }
        if selector == Target::ContextTarget && self.attack.guard_candidate.is_some() {
            return self.attack.guard_candidate;
        }
        self.lowest_hp_among(victims.iter().copied().filter(|&i| {
            let unit = &self.units[i];
            self.is_participating_character(i) && unit.alive() && unit.on_row(BattleRow::Front)
        }))
    }

    /// 在受击前回调确认目标仍存活后才提供抵挡机会，避免提前消耗充能。
    pub(in crate::engine) fn offer_attack_guard(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        victim: UnitId,
    ) -> Result<(), String> {
        let Some(attack) = self.attack_snapshot() else {
            return Ok(());
        };
        self.attack.guard_offered = true;
        self.dispatch_event(
            BattleEvent::BeforeFrontCharacterDamage,
            Some(victim.into()),
            Some(action),
            Some(Reaction::Guard),
            EventContext::for_unit(actor, victim, EventResult::Attack(attack)),
        )
    }

    /// 先固定本次看到的标记，避免后续目标改变状态或别名。
    pub(in crate::engine) fn prepare_hit_credit(
        &self,
        actor: UnitId,
        victim: UnitId,
        selector: Target,
    ) -> HitCredit {
        if self.attack.owner != Some(actor) {
            return HitCredit::default();
        }
        let mut credit = HitCredit {
            actor: Some(actor),
            #[cfg(feature = "diagnostics")]
            trace_position: self.events.len(),
            ..Default::default()
        };
        // 直接选中的对象就是本击的主目标。弹射、扩散等上下文保留选人时的中心，
        // 子效果重新选敌只改变后续 AbilityTarget 的绑定。
        let primary = match selector {
            Target::AbilityTarget => true,
            Target::ContextTarget => self
                .target_context
                .frame
                .is_some_and(|f| f.from_primary && f.primary == Some(victim)),
            _ => false,
        };
        credit.primary = primary && self.attack.finished_len.is_none();
        if self
            .listeners
            .observes_any([BattleEvent::AfterAttack, BattleEvent::AttackCompleted])
            && self.attack.finished_len.is_none()
            && self.units[actor].ally
            && !self.is_opening_event(actor)
            && !self.units[victim].ally
        {
            // 视作追击的普攻、战技或终结技同时登记两种标记。
            let marks = &self.modifier_index.group_marks;
            for m in &self.units[victim].modifiers.instances {
                let id = m.state.id;
                if marks.contains(&id) {
                    let kind = self.classify_hit(actor.into(), self.hit_attack_type(actor));
                    let regular = kind.matches(AttackType::Ultimate)
                        || (self.acting_unit() == Some(actor)
                            && self.current_action.is_some_and(|a| a.kind.is_active()));
                    if regular {
                        credit.group_marks.push((m.state.source, id, false));
                    }
                    if kind.is_follow_up() {
                        credit.group_marks.push((m.state.source, id, true));
                    }
                }
                if self.modifier_index[id].definition.is_some() {
                    credit.modifiers.record_once(id);
                }
            }
        }
        credit.entanglement = self.units[victim]
            .modifiers
            .instances
            .iter()
            .find(|m| {
                m.break_tick.as_ref().is_some_and(|tick| {
                    tick.element == Element::Quantum && tick.action != self.actions
                })
            })
            .and_then(|m| state::BreakRef::on_unit(victim, m));
        credit
    }

    /// 同目标重入共用一份待确认记录。已经获得受击资格的目标直接沿用本组累计。
    fn reserve_hit(&mut self, actor: UnitId, life: DamageLife) {
        if actor == life.victim {
            return;
        }
        if let Some(group) = &self.attack.segment_targets {
            if group.iter().any(|&(id, _)| id == life.victim) {
                return;
            }
        } else if !self.listeners.observes_any([
            BattleEvent::BeforeFirstHit,
            BattleEvent::BeforeBeingAttacked,
        ]) || self.attack.targets.contains(&life.victim)
        {
            return;
        }
        self.attack
            .pending_hits
            .record_by((life, 0.), Duplicate::KeepFirst, |&(id, _)| id);
    }

    /// 普通命中、持续伤害快照和击破均按本次伤害的实际元素读取穿透。
    fn resistance_penetration(
        &self,
        actor: UnitId,
        element: Option<Element>,
    ) -> Result<f64, String> {
        let general = self.total(actor, Attribute::ResistancePenetration)?;
        let Some(element) = element else {
            return Ok(general);
        };
        let bonus = self.units[actor]
            .modifiers
            .delta(Property::ElementResistancePenetration(element))?;
        finite(general + bonus, "combined resistance penetration")
    }

    /// 传统召唤物沿用主人面板，只有该轴实际出手时计入额外无视防御。
    fn attack_defense_ignore(&self, actor: UnitId) -> Result<f64, String> {
        let mut value = self.total(actor, Attribute::DefenseIgnore)?;
        if self.current_summon_owner() == Some(actor) {
            value += self.units[actor]
                .modifiers
                .delta(Property::SummonDefenseIgnore)?;
        }
        finite(value, "attack defense ignore")
    }

    /// 合并攻击者的实时面板与对应属性的增益。
    pub(in crate::engine) fn snapshot_attack(
        &self,
        actor: UnitId,
        element: Element,
    ) -> Result<Stats, String> {
        let mut stats = self.attack_stats(actor, Some(element))?;
        stats.attack = self.scale(actor, crate::model::Scale::Attack)?;
        Ok(stats)
    }
    fn attack_panel(&self, actor: UnitId, element: Option<Element>) -> Result<Stats, String> {
        let mut stats = self.units[actor].spec.stats.clone();
        stats.defense_reduction = self.total(actor, Attribute::DefenseReduction)?;
        stats.defense_ignore = self.attack_defense_ignore(actor)?;
        stats.resistance_penetration = self.resistance_penetration(actor, element)?;
        stats.independent_multiplier = self.total(actor, Attribute::IndependentMultiplier)?;
        Ok(stats)
    }

    fn attack_stats(&self, actor: UnitId, element: Option<Element>) -> Result<Stats, String> {
        let mut stats = self.attack_panel(actor, element)?;
        stats.damage_bonus = self.total(actor, Attribute::DamageBonus)?;
        if self.memosprite_owner(actor).is_some() || self.current_summon_owner() == Some(actor) {
            stats.damage_bonus += self.units[actor]
                .modifiers
                .delta(Property::SummonDamageBonus)?;
        }
        Self::element_stats(
            stats,
            self.element_profiles.get(&self.owner_id(actor)),
            element,
        )
    }
    pub(in crate::engine) fn element_stats(
        mut stats: Stats,
        profile: Option<&crate::elements::ElementProfile>,
        element: Option<Element>,
    ) -> Result<Stats, String> {
        if let Some(element) = element {
            let source = profile.ok_or("missing attack element panel")?;
            stats.damage_bonus = finite(
                stats.damage_bonus
                    + source
                        .damage_bonus
                        .get(&element)
                        .ok_or("missing element damage bonus")?,
                "element damage bonus",
            )?;
        }
        Ok(stats)
    }

    /// 显式元素抗性优先。击破允许省略整张防御面板，已有面板则逐元素检查。
    fn element_resistance(
        &self,
        victim: UnitId,
        element: Option<Element>,
        is_break: bool,
    ) -> Result<f64, String> {
        let default = self.units[victim].spec.stats.resistance;
        let Some(element) = element else {
            return Ok(default);
        };
        match self.element_profiles.get(&self.owner_id(victim)) {
            None if is_break => Ok(default),
            None => Err("missing defense element panel".into()),
            Some(profile) => profile.resistance.get(&element).copied().ok_or_else(|| {
                if is_break {
                    format!("missing {} resistance for break target", element.name())
                } else {
                    "missing element resistance".into()
                }
            }),
        }
    }

    /// Combine source inputs with the target's state and retained damage factor.
    pub(in crate::engine) fn hit_input(
        &self,
        source: Option<DamageSource>,
        victim: UnitId,
        base: f64,
        attacker: &Stats,
        element: Option<Element>,
    ) -> Result<(math::DamageInput, f64), String> {
        let unit = &self.units[victim];
        let resistance = self.element_resistance(victim, element, false)?;
        let (pair_bonus, pair_retention) = self.pair_modifiers(source.map(|s| s.actor), victim);
        let retention = self.incoming_retention(victim)? * pair_retention;
        let input = math::DamageInput {
            base_damage: base,
            attacker_level: attacker.level,
            defense: self.total(victim, Attribute::Defense)?,
            defense_reduction: attacker.defense_reduction
                + unit.modifiers.delta(Property::DefenseReductionTaken)?,
            defense_ignore: attacker.defense_ignore,
            resistance: self.resistance(victim, resistance, element)?,
            resistance_penetration: attacker.resistance_penetration,
            damage_bonus: attacker.damage_bonus
                + unit.modifiers.delta(Property::DamageBonusTaken)?,
            vulnerability: self.target_vulnerability(source, victim, false, pair_bonus)?,
            toughness_broken: unit.toughness_broken,
            damage_reduction: 1.0 - retention,
            independent_multiplier: attacker.independent_multiplier,
            crit_damage: attacker.crit_damage
                + unit.modifiers.delta(Property::CritDamageTaken)?
                + source.map_or(0., |s| {
                    unit.modifiers
                        .source_delta(Property::CritDamageTakenFromSource, s.actor)
                }),
        };
        Ok((input, retention))
    }

    /// 真实伤害使用已确定的数值，嵌套命中不继承外层元素。
    pub(in crate::engine) fn resolve_true_damage(
        &mut self,
        actor: Source,
        victim: UnitId,
        action: EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        self.with_damage_context(
            state::DamageContext::new(None, AttackType::TrueDamage),
            |state| {
                state
                    .resolve_hit(actor, victim, action, DamageOrigin::Direct, amount)
                    .map(drop)
            },
        )
    }

    /// 立即结算时返回屏障判定后、扣盾前的伤害。失效返回 None，已结算的零伤害返回 Some(0.)。
    pub(in crate::engine) fn resolve_hit(
        &mut self,
        actor: impl Into<Source>,
        victim: UnitId,
        action: EffectOrigin<'_>,
        origin: DamageOrigin,
        hit: impl Into<DamageResult>,
    ) -> Result<Option<f64>, String> {
        self.with_hit_boundary(self.attack.pending_hits.len(), |state| {
            let life = state.damage_life(victim);
            if let Some(actor) = origin.attack_actor() {
                state.reserve_hit(actor, life);
            }
            let Some(applied) = state.apply_hit(
                actor.into(),
                life,
                action,
                &mut hit.into(),
                &origin,
                &mut DamageSettlement::default(),
            )?
            else {
                return Ok(None);
            };
            let report = applied.context.damage();
            let amount = report.map(|hit| hit.amount);
            if !life.in_segment(state) {
                return Ok(amount);
            }
            let notify = |s: &mut Self| {
                s.finish_prepared_loss(
                    applied.pool,
                    applied.context,
                    action,
                    &applied.broken,
                    applied.zero,
                )
            };
            // 击破回调沿用当前元素，其余损血回调从独立的伤害上下文开始。
            if report.is_some_and(|hit| hit.break_damage) {
                notify(state)?;
            } else {
                state.with_damage_context(Default::default(), notify)?;
            }
            Ok(amount)
        })
    }

    /// 在原始持续伤害扣血前通知监听者，分摊份额不重复派发。
    pub(in crate::engine) fn before_dot_hit(
        &mut self,
        source: Source,
        victim: UnitId,
        action: EffectOrigin<'_>,
        kind: Option<AttackType>,
    ) -> Result<bool, String> {
        let event = BattleEvent::BeforeDotHit;
        if !self.listeners.observes(event) {
            return Ok(true);
        }
        let life = self.damage_life(victim);
        // 技能持续伤害保留原类别及别名，击破持续伤害沿用击破分类。
        let change = EventResult::PendingDamage {
            tag: self.damage_context.tag,
            snapshot: None,
            kind: kind.map(|k| self.classify_hit(source, k)),
            additional: false,
        };
        self.dispatch_unit_change(event, source, victim, Some(action), change)?;
        Ok(life.is_current(self))
    }

    /// 击破和后续状态共用防御、抗性、易伤与货币战争击破增幅。
    pub(in crate::engine) fn break_amount(
        &mut self,
        source: impl Into<DamageSource>,
        victim: UnitId,
        action: EffectOrigin<'_>,
        input: state::BreakPart,
        phase: super::BreakPhase,
    ) -> Result<f64, String> {
        use super::BreakPhase;
        let source = source.into();
        let DamageSource { actor, panel, .. } = source;
        let state::BreakPart {
            element,
            base,
            base_break_effect,
        } = input;
        // 初次击破随实际削韧公开，击破持续伤害还要等扣血前的回调通过。
        if matches!(phase, BreakPhase::Additional | BreakPhase::Super(_)) {
            self.reveal_weakness(victim, element);
        }
        let periodic = matches!(phase, BreakPhase::Periodic) && element.supports_dot();
        let broken = matches!(phase, BreakPhase::Initial) || self.units[victim].toughness_broken;
        let kind = if matches!(phase, BreakPhase::Super(_)) {
            HitKind::SuperBreak
        } else {
            HitKind::Break
        };
        let retention = match phase {
            BreakPhase::Additional | BreakPhase::Super(_) => self.incoming_retention(victim)?,
            _ => 1.,
        };
        let hit_ignore = self
            .with_hit_weakness(victim, Some(element), |state| {
                state.hit_bonuses(
                    source,
                    victim,
                    hit::HitRuleInput {
                        kind: if periodic { HitKind::BreakDot } else { kind },
                        action: None,
                        alias: None,
                        element: Some(element),
                        base_break_effect,
                    },
                )
            })?
            .defense_ignore;
        let unit = &self.units[victim];
        let defense = self.total(victim, Attribute::Defense)?;
        let (pair_bonus, pair_retention) = self.pair_modifiers(Some(actor), victim);
        let retention = retention * pair_retention;
        let mut vulnerability =
            self.target_vulnerability(Some(source), victim, true, pair_bonus)?;
        if periodic {
            vulnerability += self.dot_vulnerability(victim)?;
        }
        let attacker = &self.units[panel];
        let resistance = self.element_resistance(victim, Some(element), true)?;
        let input = math::DamageInput {
            base_damage: base,
            attacker_level: attacker.spec.stats.level,
            defense,
            defense_reduction: self.total(panel, Attribute::DefenseReduction)?
                + unit.modifiers.delta(Property::DefenseReductionTaken)?,
            defense_ignore: self.attack_defense_ignore(panel)?
                + attacker.modifiers.delta(Property::BreakDefenseIgnore)?
                + hit_ignore,
            resistance: self.resistance(victim, resistance, Some(element))?,
            resistance_penetration: self.resistance_penetration(panel, Some(element))?,
            damage_bonus: if matches!(phase, BreakPhase::Super(_)) {
                0.
            } else {
                attacker
                    .modifiers
                    .delta(Property::BreakDamageBonus)?
                    .max(-1.)
            },
            vulnerability,
            toughness_broken: broken,
            damage_reduction: 0.0,
            independent_multiplier: if periodic {
                1. + self.team_dot_bonus(actor)?
            } else {
                1.
            },
            crit_damage: 0.0,
        };
        let amount = self
            .calculate_damage(HitContext {
                source,
                victim,
                action,
                kind,
                direct_action: None,
                input,
                retention,
                factor: match phase {
                    BreakPhase::Super(factor) => factor,
                    _ => 1.,
                },
                crit_rate: None,
            })?
            .amount;
        if amount < 0.0 {
            return Err("break damage must be non-negative".into());
        }
        Ok(amount)
    }

    /// 付款会同步调用监听器。确认扣血时仍须命中原生命和原生命池。
    fn apply_hit(
        &mut self,
        actor: Source,
        life: DamageLife,
        action: EffectOrigin<'_>,
        hit: &mut DamageResult,
        origin: &DamageOrigin,
        settlement: &mut DamageSettlement,
    ) -> Result<Option<AppliedHit>, String> {
        use DamageOrigin::*;
        let victim = life.victim;
        let bound = |state: &Self| {
            life.in_segment(state)
                && !matches!(origin, Shared { original, .. } if !original.in_segment(state))
        };
        if !bound(self) {
            return Ok(None);
        }
        let kind = match *origin {
            Break => HitKind::Break,
            BreakDot(_) => HitKind::BreakDot,
            SuperBreak => HitKind::SuperBreak,
            _ => {
                // 分摊在分配时固定类别，独立伤害和真实伤害在这里读取。
                let ty = hit.attack_type.get_or_insert_with(|| {
                    self.classify_hit(actor, self.source_attack_type(actor))
                });
                HitKind::Attack(ty.original)
            }
        };
        let shared = matches!(origin, Shared { .. });
        let (additional, counts_as_hit) = match *origin {
            Additional { counts_as_hit } => (true, counts_as_hit),
            Shared {
                from_additional, ..
            } => (from_additional, false),
            Attack(_) | Direct => (false, !matches!(kind, HitKind::Attack(AttackType::Dot))),
            _ => (false, false),
        };
        let mut amount = hit.amount;
        let real = matches!(kind, HitKind::Attack(AttackType::TrueDamage));
        if let Source::Unit(actor) = actor {
            // 初始我方角色占据单位表前段。敌人、召唤物和开场事件使用原倍率。
            let percentages = &self.rules().ally_damage_percent;

            if !real {
                let fatigue = self.units[actor].modifiers.delta(Property::Fatigue)?;
                amount *= (1. - fatigue).max(0.);
            }
            if !real && !percentages.is_empty() {
                let percentage = |i| {
                    self.roster_position(i)
                        .and_then(|index| percentages.get(index))
                };
                if let Some(source) = percentage(actor) {
                    amount *= f64::from(source.dealt) / 100.0;
                }
                if let Some(target) = percentage(victim) {
                    amount *= f64::from(target.taken) / 100.0;
                }
                finite(amount, "unit damage")?;
            }
            self.notify_calculated_damage(listeners::CalculatedDamage {
                actor,
                victim,
                action,
                amount,
                real,
            })?;
            if !bound(self) {
                return Ok(None);
            }
        }
        if self.attack_guards(actor, victim, additional) {
            amount = 0.;
        }
        if amount > 0. && self.barrier_blocks(victim, kind)? {
            amount = 0.;
            // 收尾附伤由更深一层的监听器执行，事件携带所属攻击的编号。
            let in_group = self.damage_attack_snapshot(true).is_some();
            if matches!(actor, Source::Axis(_)) || in_group && actor.unit() == self.attack.owner {
                self.attack.blocked_targets.record_once(victim);
            }
        }
        if amount > 0. && !self.rules().banger_guards.is_empty() {
            amount = self.apply_banger_guards(victim, action, amount)?;
        }
        let shield::Absorption {
            absorbed,
            remaining: incoming,
            broken,
        } = self.absorb_shields(victim, amount);
        let pool = self.hp_recipient(victim);
        let unit = &self.units[pool];
        let floor = unit
            .modifiers
            .damage_hp_floor(unit.health.max_hp)
            .max(f64::from(hit.nonlethal))
            .min(unit.hp);
        // 先判定是否可能归零。大额生命减去一点保底后，浮点结果可能与原值相同。
        let lethal = floor == 0. && incoming >= unit.hp && unit.alive();
        let guard = if lethal {
            self.lethal_guard(pool, incoming)
        } else {
            None
        };
        let protected =
            guard.is_some() || (lethal && self.protected_allies.contains(&(pool, None)));
        let paid = lethal && !protected && self.pay_front_guard(pool, action)?;
        // 标记、余额和后置效果均已结清。新生命不承接旧命中的扣血或事件。
        if paid && !bound(self) {
            return Ok(None);
        }
        // 分摊段的回调可能取消原命中，等到原命中实际结算再登记和公开弱点。
        if let Some(ty) = hit.attack_type.filter(|_| !shared) {
            self.attack.insert_hit |= counts_as_hit
                && !matches!(origin, Direct)
                && !matches!(ty.original, AttackType::Dot | AttackType::TrueDamage)
                && ty.matches(AttackType::Insert)
                && self.attack.owner.map(Source::Unit) == Some(actor);
            if let Some(element) = self.damage_context.element {
                self.reveal_weakness(victim, element);
            }
        }
        if let Attack(credit) = origin {
            settlement.confirm(self, credit, life, hit.amount);
        }
        let target = &mut self.units[pool];
        let hp_loss = if protected || paid {
            // 代偿、资源保命或同一行动内已免死时保留一点生命。
            let before = target.hp;
            target.hp = before.min(1.);
            before - target.hp
        } else {
            let loss = ValueChange::debit_to(target.hp, incoming, floor, ChangeReason::Damage);
            target.hp = loss.after;
            -loss.actual
        };
        // 同段余下的分摊份额不会再次触发致命伤害。
        let died = hp_loss > 0. && target.hp == 0.0;
        // 数值、联动和攻击累计按出手单位结算。事件保留独立召唤轴，供监听与回放使用。
        let source = hit.event_source.unwrap_or(actor);
        #[cfg(feature = "diagnostics")]
        self.emit(
            match kind {
                HitKind::Attack(_) => "damage",
                HitKind::Break | HitKind::BreakDot => "break_damage",
                HitKind::SuperBreak => "super_break_damage",
            },
            source,
            Some(victim.into()),
            Some(action.label()),
            TraceData::Damage(amount, hit),
        );
        #[cfg(feature = "diagnostics")]
        for (event, target, value) in [
            ("shield_absorbed", victim, absorbed),
            ("hp_loss", pool, hp_loss),
        ] {
            trace!(self, event, source, target, action.label(), value);
        }
        if let Some(rule) = self.occupation {
            if hp_loss > 0. && !self.units[victim].ally && !rule.excluded.contains(&victim) {
                self.occupy_from_damage(actor, victim, hp_loss, rule.loss_ratio);
            }
        }
        let (target_total, joint) = self.record_damage_totals(actor, life, kind, amount)?;
        self.mark_reporter_hit(actor, victim, action)?;
        let report = DamageReport {
            tag: self.damage_context.tag,
            target_total,
            joint,
            attack: self.damage_attack_snapshot(additional),
            additional: additional && !shared,
            shared,
            burn: hit.burn,
            break_damage: hit.attack_type.is_none(),
            counts_as_hit,
            dot_element: match *origin {
                BreakDot(element) => Some(element),
                _ if matches!(kind, HitKind::Attack(AttackType::Dot)) => {
                    self.damage_context.element
                }
                _ => None,
            },
            amount,
            absorbed,
            hp_loss,
            lethal: died,
            critical: hit.critical,
            lucky: hit.lucky_multiplier.is_some(),
            attack_type: hit.attack_type,
        };
        let context = EventContext::for_unit(source, victim, EventResult::Damage(report));
        let zero = self.prepare_loss(pool, context)?;
        if let Some((guard, cost)) = guard {
            self.pay_guard_cost(guard, action, cost)?;
        }
        Ok(Some(AppliedHit {
            life,
            pool,
            context,
            broken,
            zero,
            scope: self.target_context,
        }))
    }

    fn record_damage_totals(
        &mut self,
        actor: Source,
        life: DamageLife,
        kind: HitKind,
        amount: f64,
    ) -> Result<(f64, bool), String> {
        let victim = life.victim;
        let mut target_total = amount;
        // 逐目标收尾计入同次攻击引爆的持续伤害，整次攻击统计沿用原口径。
        // 两者都排除派生真伤，嵌套攻击使用独立的攻击帧。
        if !matches!(kind, HitKind::Attack(AttackType::TrueDamage))
            && self
                .attack
                .owner
                .zip(actor.unit())
                .is_some_and(|(owner, source)| {
                    let ally = self.units[owner].ally;
                    ally != self.units[victim].ally && ally == self.units[source].ally
                })
        {
            if let Some(total) = self.attack.group_damage_mut(life) {
                *total = finite(*total + amount, "target attack damage")?;
                target_total = *total;
            }
            if !matches!(kind, HitKind::Attack(AttackType::Dot)) {
                if let Some(snapshot) = self.attack.snapshot.as_mut() {
                    snapshot.damage_total += amount;
                }
            }
        }
        let joint = if let Some((_, targets)) = self
            .joint_damage
            .as_mut()
            .filter(|(depth, _)| *depth == self.event_depth)
        {
            if let Some((_, sum)) = targets.iter_mut().find(|(id, _)| *id == victim) {
                *sum = finite(*sum + amount, "joint target damage")?;
                target_total = *sum;
            } else {
                targets.push((victim, amount));
                target_total = amount;
            }
            true
        } else {
            false
        };

        Ok((target_total, joint))
    }

    /// 护盾与溢出均不计入损血。此处同时覆盖普通、追加、真实、持续和击破伤害。
    fn occupy_from_damage(&mut self, source: Source, victim: UnitId, loss: f64, ratio: f64) {
        let Some(actor) = source.unit() else { return };
        // 传统召唤物直接使用主人。独立战斗事件没有角色归属，忆灵按主人检查。
        let actual = if self.is_participating_character(actor) {
            &self.units[actor]
        } else if let Some(owner) = self.declared_memosprite_owner(actor) {
            &self.units[owner]
        } else {
            return;
        };
        if !actual.alive() && !actual.pending_zero {
            return;
        }
        let target = &mut self.units[victim];
        // 每次占据量都小于等于刚损失的生命，因此不会再造成一次伤害或触发递归。
        target.occupied_hp = (target.occupied_hp + loss / target.health.max_hp * ratio).min(1.);
        target.apply_occupation_cap();
        trace!(
            self,
            "occupied_hp_ratio",
            source,
            victim,
            None,
            self.units[victim].occupied_hp
        );
    }
}
