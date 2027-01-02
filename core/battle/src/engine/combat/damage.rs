//! 逐命中计算属性、暴击和伤害，再分派命中与死亡事件。
use super::{DamagePreview, DamageRoll, DamageSequence, DamageSource};
use crate::engine::resolution_batch::BatchEntries;
use crate::engine::state::UnitLife;
use crate::engine::*;
use crate::model::AttackShareRecipient;
mod dots;
mod frame;
pub(in crate::engine) use frame::{AttackEnd, AttackRef, Attacks, PendingHit, Receipt};
mod hit;
mod origin;
use origin::DamageOrigin;
pub(in crate::engine) use origin::{Charge, HitSource};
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
struct HitCredit {
    pending: PendingHit,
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

impl HitCredit {
    fn new<F>(pending: PendingHit, _state: &State<'_, F>) -> Self {
        Self {
            pending,
            #[cfg(feature = "diagnostics")]
            trace_position: _state.events.len(),
            primary: false,
            modifiers: Vec::new(),
            entanglement: None,
            companion: None,
            group_marks: Vec::new(),
        }
    }
}

/// 一次即时结算或整批分摊共用的记录。付款中嵌套的伤害使用自己的批次。
#[derive(Default)]
struct DamageSettlement {
    #[cfg(feature = "diagnostics")]
    inserted_targets: usize,
}

impl DamageSettlement {
    /// 原命中按预览顺序提交。只有本批先前补入的目标会移动后续预留位置。
    /// 付款回调从批次预览结束后开始写入，嵌套命中的位置由它自己的批次维护。
    #[cfg(feature = "diagnostics")]
    fn trace_target<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        source: Source,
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
        trace!(state, "hit_target", source, victim);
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

/// 基础量的取值时机与选区独立。动态表达式在本段名单中逐人求值。
#[derive(Clone, Copy)]
pub(in crate::engine) enum DamageAmount<'a> {
    Fixed(DamageBase),
    Dynamic {
        scale: Scale,
        ratio: &'a crate::expression::Expression,
        flat: &'a crate::expression::Expression,
        elemental: Option<(DamageElement, AttackType)>,
    },
}

impl From<DamageBase> for DamageAmount<'_> {
    fn from(base: DamageBase) -> Self {
        Self::Fixed(base)
    }
}

impl From<f64> for DamageAmount<'_> {
    fn from(amount: f64) -> Self {
        Self::Fixed(amount.into())
    }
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

/// 一段伤害共用的出手者、命中规则和护卫候选。
struct DamageStrike {
    source: DamageSource,
    roll: DamageRoll,
    target: Target,
    guard: Option<UnitId>,
    additional: bool,
    counts_as_hit: bool,
    nonlethal: bool,
    factor: f64,
}

impl DamageRoll {
    /// 是否采用常规公式，以及是否读取暴击率。
    fn properties(self) -> (bool, bool) {
        match self {
            DamageRoll::Normal { can_crit } => (true, can_crit),
            DamageRoll::Critical(_) => (true, true),
            DamageRoll::Base | DamageRoll::Pure => (false, false),
        }
    }
}

/// 独立数值的来源。击破、周期结算和派生真伤都无需直接命中的资格。
pub(in crate::engine) enum IndependentDamage {
    Plain,
    Break,
    BreakDot(Element),
    SuperBreak,
}

/// 实扣的不可变记录。累计出错时，诊断仍能报告已扣的这一笔。
#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageReceipt {
    source: Source,
    pub tag: Option<u32>,
    pub amount: f64,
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
    pub attack_type: Option<effects::HitType>,
}

/// 扣血后补齐本击的累计，事件与死亡处理共用这份结果。
#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageReport {
    life: UnitLife,
    receipt: DamageReceipt,
    pub(in crate::engine) attack: Option<state::AttackSnapshot>,
    pub(in crate::engine) target_total: f64,
    pub(in crate::engine) joint: bool,
}

impl DamageReport {
    pub(in crate::engine) fn life(&self) -> UnitLife {
        self.life
    }
}

impl std::ops::Deref for DamageReport {
    type Target = DamageReceipt;
    fn deref(&self) -> &Self::Target {
        &self.receipt
    }
}

/// 每次实扣只发出一份记录。分摊先补齐通知序号，随后与即时命中一样交给损血流程消费。
#[must_use]
pub(in crate::engine) struct AppliedHit {
    report: DamageReport,
    binding: HitSource,
    broken: Vec<shield::Layer>,
    scope: state::TargetContext,
}

impl AppliedHit {
    pub(in crate::engine) fn scope(&self) -> state::TargetContext {
        self.scope
    }

    pub(in crate::engine) fn broken(&self) -> &[shield::Layer] {
        &self.broken
    }

    /// 事件只从实扣记录生成。分摊与普通命中都沿用原出手者、面板和部署。
    pub(in crate::engine) fn event(&self) -> effects::LifeEvent {
        EventContext::for_unit(
            self.report.source,
            self.report.life.id(),
            EventResult::Damage(self.report),
        )
        .for_hit(self.binding, self.report.life)
    }

    pub(in crate::engine) fn report(&self) -> &DamageReport {
        &self.report
    }
}

impl state::CombatUnit<'_> {
    fn can_receive_share(&self, recipient: Option<AttackShareRecipient>) -> bool {
        self.alive()
            || (recipient == Some(AttackShareRecipient::AliveOrPendingZero) && self.pending_zero)
    }
}

impl UnitLife {
    /// 同段中已经扣至零的份额仍在等待统一的救援和退场判定。
    pub(in crate::engine) fn in_segment<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        self.same_life(state)
            && (state.units[self.id()].alive() || state.pending_target_on_field(self.id()))
    }

    /// 普通命中还要求受击者此刻可命中，包括原伤害范围内允许继续命中的归零者。
    pub(in crate::engine) fn can_receive_hit<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        state.can_hit(self.id()) && self.same_life(state)
    }
}

impl<F: DamageFormula> State<'_, F> {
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

    /// 当前出手读取实时累计，附伤跨监听器时只能沿用同一单位攻击的事件快照。
    fn damage_attack_snapshot(&self, additional: bool) -> Option<state::AttackSnapshot> {
        let frame = self.attack.snapshot()?;
        if self.attack.depth() == self.event_depth {
            return Some(frame);
        }
        if additional && self.shares_attack(self.event) {
            return self.event.attack_snapshot();
        }
        None
    }

    /// 护卫和攻击限定分摊共用完整攻击的有效期。收组保留保护，完成后只保留快照。
    fn active_attack_damage(&self, source: Source, additional: bool) -> bool {
        self.attack.owner() == source.unit()
            && !self.attack.completed()
            && self.damage_attack_snapshot(additional).is_some()
    }

    fn attack_guards(&self, source: Source, victim: UnitId, additional: bool) -> bool {
        self.attack.guards(victim) && self.active_attack_damage(source, additional)
    }

    /// 独立于选敌通知，保留每段与每个目标。嵌套结算切换生命后放弃原命中。
    pub(in crate::engine) fn before_damage_roll(
        &mut self,
        victim: UnitId,
        action: EffectOrigin<'_>,
        preview: DamagePreview<'_>,
    ) -> Result<bool, String> {
        use DamagePreview::*;
        let event = BattleEvent::BeforeDamage;
        if !self.listeners.observes(event) {
            return Ok(true);
        }
        let additional = matches!(preview, Additional(..));
        let (binding, kind) = match preview {
            Attack(kind, pending, _) => (pending.binding(), Some(kind)),
            Additional(kind, source) => (source, Some(kind)),
            Periodic(source) => (source, Some(AttackType::Dot)),
            Break(roles) => (HitSource::unit(roles), None),
        };
        let (life, snapshot) = match preview {
            Attack(_, pending, batch) => (
                pending.life(),
                self.attack
                    .preview(batch, Some(pending))
                    .map(|(snapshot, _)| snapshot),
            ),
            _ => (
                self.unit_life(victim),
                self.damage_attack_snapshot(additional),
            ),
        };
        let change = EventResult::PendingDamage {
            tag: self.damage_context.tag,
            snapshot,
            kind: kind.map(|k| self.classify_hit(binding.actor(), k)),
            additional,
        };
        let context = EventContext::for_unit(binding.event(), life.id(), change);
        self.dispatch_event(
            event,
            context.source,
            Some(action),
            None,
            context.for_hit(binding, life),
        )?;
        Ok(life.can_receive_hit(self) && binding.retains_roles(self))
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
                .source_delta(Property::BreakVulnerabilityFromSource, source.actor());
        }
        vulnerability += pair_bonus;
        let outgoing = match source {
            Some(source) => self.total(source.panel(), Attribute::OutgoingVulnerability)?,
            None => 0.,
        };
        Ok(vulnerability + outgoing)
    }

    /// 按实际攻击者登记命中，按面板持有者读取伤害属性。
    pub(in crate::engine) fn damage_hits<'v>(
        &mut self,
        source: DamageSource,
        action: EffectOrigin<'_>,
        base: impl Into<DamageAmount<'v>>,
        roll: DamageRoll,
        mut sequence: DamageSequence<'_>,
    ) -> Result<(), String> {
        let base = base.into();
        let (standard, _) = roll.properties();
        if !standard
            && matches!(base, DamageAmount::Fixed(value) if !value.amount.is_finite() || value.amount < 0.)
        {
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
            DamageSequence::LinkedAdditional(_) => (Target::ContextTarget, 1, true),
        };

        let actor = source.actor();
        let factor = if standard && self.units[actor].ally && !self.is_opening_event(actor) {
            self.rules().ally_damage_factor
        } else {
            1.0
        };
        for hit in 1..=hits {
            if !additional && (!self.attack_source_current() || !source.available(self)) {
                break;
            }
            if standard && !self.can_resume_effects(actor) {
                break;
            }
            let segment = if additional {
                None
            } else {
                self.begin_segment(action)
            };
            let strike = DamageStrike {
                source,
                roll,
                target,
                guard: None,
                additional,
                counts_as_hit,
                nonlethal,
                factor,
            };
            let resolve_segment =
                |state: &mut Self| state.damage_segment(action, strike, base, hit, &mut sequence);
            // 元素只覆盖本段命中，段末事件沿用外层上下文。
            if let DamageAmount::Dynamic {
                elemental: Some((element, kind)),
                ..
            } = base
            {
                let element = self.resolve_hit_element(source, action, element)?;
                self.with_damage_element(actor, action, element, kind, resolve_segment)?;
            } else {
                resolve_segment(self)?;
            }
            self.end_segment(segment, None)?;
        }
        Ok(())
    }

    /// 直击和即时持续伤害共用选区读数。显式引用外层目标时保留原序号与名单长度。
    pub(in crate::engine) fn damage_target_frame(
        &self,
        target: Target,
        primary: Option<UnitId>,
        index: usize,
        count: Option<std::num::NonZeroUsize>,
        hit: u8,
    ) -> state::TargetFrame {
        let mut frame = self.selected_frame(target, primary, index + 1);
        frame.selection_count = frame.selection_count.or(count);
        frame.hit_index = Some(usize::from(hit));
        frame
    }

    /// 先固定本段名单和护卫，再逐人求值。所有受击者共用这次分摊批次。
    fn damage_segment(
        &mut self,
        action: EffectOrigin<'_>,
        mut strike: DamageStrike,
        base: DamageAmount<'_>,
        hit: u8,
        sequence: &mut DamageSequence<'_>,
    ) -> Result<(), String> {
        let DamageStrike {
            source,
            target,
            additional,
            ..
        } = strike;
        let actor = source.actor();
        let mut victims = self.impact_targets(actor, action, target)?;
        let primary = self.bound_target();
        let count = victims.selection_count();
        if !additional {
            if target == Target::AllEnemies || primary.is_none() {
                let frame = self.selected_frame(target, primary, 1);
                self.remember_skill_group(actor, victims.as_slice(), frame);
            }
            self.before_attack_hits(actor, action, victims.as_mut_slice())?;
            strike.guard = self.guard_candidate(actor, target, victims.as_mut_slice());
        }
        let mut local = DamageBatch::default();
        let batch = match sequence {
            DamageSequence::LinkedAdditional(batch) => &mut **batch,
            _ => {
                local = self.damage_batch(victims.as_mut_slice());
                &mut local
            }
        };
        for (index, victim) in victims.enumerate() {
            self.recheck_damage_batch(batch);
            if (!additional && !self.attack_source_current())
                || !self.can_resume_effects(actor)
                || !source.available(self)
            {
                break;
            }
            // 本段已完成选人。先前回调可能让后续目标退场，新增禁选在下次选人时生效。
            if !self.can_hit(victim) {
                continue;
            }
            let frame = self.damage_target_frame(target, primary, index, count, hit);
            if !additional && self.captures_outcome(crate::model::OutcomeKind::Damage) {
                // 固定伤害沿用原求值环境，逐笔分支单独保留选人序号和段号。
                batch.begin_direct(self.unit_life(victim), frame);
            }
            let mut resolve = |state: &mut Self, value| {
                state.resolve_damage_hit(action, &strike, victim, value, batch)
            };
            match base {
                DamageAmount::Fixed(value) => resolve(self, value)?,
                DamageAmount::Dynamic {
                    scale, ratio, flat, ..
                } => {
                    // 绑定表达式的接收者，保留显式 ContextTarget 的外层序号与分母。
                    self.with_target_scope(victim, frame, |state| {
                        let (ratio, flat) = state
                            .effect_values(actor, action)
                            .damage_coefficients(actor, ratio, flat)?;
                        let value = state.scaled_damage_base(actor, scale, ratio, flat)?;
                        resolve(state, value)
                    })?;
                }
            }
        }
        self.finish_damage_batch(action, local)
    }

    /// 名单已选定。预览和实扣继续核对本击绑定的生命与来源。
    fn resolve_damage_hit(
        &mut self,
        action: EffectOrigin<'_>,
        strike: &DamageStrike,
        victim: UnitId,
        base: DamageBase,
        batch: &mut DamageBatch,
    ) -> Result<(), String> {
        let DamageStrike {
            source,
            roll,
            target,
            guard,
            additional,
            counts_as_hit,
            nonlethal,
            factor,
        } = *strike;
        let (actor, panel) = (source.actor(), source.panel());
        let (standard, can_crit) = roll.properties();
        check_nonnegative(factor, "ally_damage_factor must be finite and non-negative")?;
        let pending = if additional {
            None
        } else {
            let Some(hit) = self.reserve_attack_hit(source, victim, action, guard, batch)? else {
                return Ok(());
            };
            Some(hit)
        };
        let attack_type = self.hit_attack_type(actor);
        let binding = pending
            .as_ref()
            .map_or_else(|| HitSource::effect(source), PendingHit::binding);
        let preview = match &pending {
            None => DamagePreview::Additional(attack_type, binding),
            Some(_) if attack_type == AttackType::Dot => DamagePreview::Periodic(binding),
            Some(hit) => DamagePreview::Attack(attack_type, hit, batch),
        };
        if !self.before_damage_roll(victim, action, preview)? {
            return Ok(());
        }
        if (!additional && !self.attack_source_current())
            || !self.can_resume_effects(actor)
            || !source.available(self)
        {
            return Ok(());
        }
        let ty = self.classify_hit(actor.into(), attack_type);
        let mut origin = match pending {
            Some(hit) => self.direct_origin(hit, target, ty),
            None => DamageOrigin::additional(binding, ty, counts_as_hit),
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
            let plan = self.plan_hit(victim, hit, origin);
            self.split_hit(batch, action, plan, |state, target, _| {
                compute(state, target)
            })?;
            return Ok(());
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
        if let (Some(credit), Some(id)) = (origin.credit_mut(), action.action().filter(|_| direct))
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
                .filter(|_| direct && self.attack.owner() == Some(actor))
                .map(|a| a.kind),
            alias: ty.regarded_as,
            element,
            base_break_effect: 0.,
        };
        self.apply_attack_bonuses(source, victim, rule, can_crit, &mut attacker)?;
        if let DamageRoll::Critical(damage) = roll {
            attacker.crit_rate = 1.;
            attacker.crit_damage = damage;
        }
        let base = self.base_at_hit(panel, base)?;
        let base = if additional || matches!(attack_type, AttackType::Dot | AttackType::TrueDamage)
        {
            base
        } else {
            base + self.units[victim]
                .modifiers
                .source_delta(Property::HitBaseFromSource, actor)
        };
        let received_follow_up = ty.is_follow_up();
        let recipient_context = |state: &Self, target: UnitId, crit_rate| -> Result<_, String> {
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
        let primary = recipient_context(self, victim, can_crit.then_some(attacker.crit_rate))?;
        let result = DamageResult {
            nonlethal,
            ..self.calculate_damage(primary)?
        };
        let plan = self.plan_hit(victim, result, origin);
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
        Ok(())
    }

    fn damage_distribution(
        &self,
        attacker: UnitId,
        victim: UnitId,
        additional: bool,
        kind: HitKind,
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
                // 直接命中正在分配份额。附伤须已在本次攻击的正式名单中。
                let eligible = rule.attack_share.is_none()
                    || (!matches!(kind, HitKind::Attack(AttackType::Dot))
                        && self.active_attack_damage(attacker.into(), additional)
                        && attacker != victim
                        && (!additional || self.attack.targets().contains(&victim)));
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
            || self.attack.guard_offered()
            || !self.attack.is_current(actor, self.event_depth)
        {
            return None;
        }
        if selector == Target::ContextTarget && self.attack.guard_candidate().is_some() {
            return self.attack.guard_candidate();
        }
        self.lowest_hp_among(victims.iter().copied().filter(|&i| {
            let unit = &self.units[i];
            self.is_participating_character(i) && unit.alive() && unit.on_row(BattleRow::Front)
        }))
    }

    /// 先固定本次看到的标记，避免后续目标改变状态或别名。
    fn direct_origin(
        &self,
        pending: PendingHit,
        selector: Target,
        kind: effects::HitType,
    ) -> DamageOrigin {
        let mut credit = HitCredit::new(pending, self);
        let Some(actor) = credit.pending.actor() else {
            return DamageOrigin::direct(credit, kind);
        };
        let victim = credit.pending.life().id();
        // 直接选中的对象就是本击的主目标。弹射、扩散等上下文保留选人时的中心，
        // 子效果重新选敌只改变后续 AbilityTarget 的绑定。
        let primary = match selector {
            Target::AbilityTarget => true,
            Target::ContextTarget => self
                .target_context()
                .frame
                .is_some_and(|f| f.from_primary && f.primary == Some(victim)),
            _ => false,
        };
        credit.primary = primary && !self.attack.finishing();
        if self
            .listeners
            .observes_any([BattleEvent::AfterAttack, BattleEvent::AttackCompleted])
            && !self.attack.finishing()
            && self.units[actor].ally
            && !self.is_opening_event(actor)
            && !self.units[victim].ally
        {
            // 视作追击的普攻、战技或终结技同时登记两种标记。
            let marks = &self.modifier_index.group_marks;
            for m in &self.units[victim].modifiers.instances {
                let id = m.state.id;
                if marks.contains(&id) {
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
        DamageOrigin::direct(credit, kind)
    }

    /// 无分摊公式的主动命中仍通过同一预留与确认路径。
    pub(in crate::engine) fn resolve_direct_hit(
        &mut self,
        pending: PendingHit,
        selector: Target,
        action: EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        let actor = pending.binding().actor();
        let ty = self.classify_hit(actor, self.source_attack_type(actor));
        let victim = pending.life().id();
        let origin = self.direct_origin(pending, selector, ty);
        let plan = self.plan_hit(victim, amount.into(), origin);
        self.resolve_hit(action, plan).map(drop)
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
        let (pair_bonus, pair_retention) = self.pair_modifiers(source.map(|s| s.actor()), victim);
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
                        .source_delta(Property::CritDamageTakenFromSource, s.actor())
                }),
        };
        Ok((input, retention))
    }

    /// 派生真伤沿用调用方绑定的来源。嵌套命中独立于外层元素。
    pub(in crate::engine) fn resolve_true_damage(
        &mut self,
        source: HitSource,
        victim: UnitId,
        action: EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        self.with_damage_context(
            state::DamageContext::new(None, AttackType::TrueDamage),
            |state| {
                let origin = DamageOrigin::independent(state, source, IndependentDamage::Plain);
                let plan = state.plan_hit(victim, amount.into(), origin);
                state.resolve_hit(action, plan).map(drop)
            },
        )
    }

    /// 击破与周期结算沿用原绑定。主动攻击须先通过受击入口取得预留。
    pub(in crate::engine) fn resolve_independent_damage(
        &mut self,
        roles: DamageSource,
        victim: UnitId,
        action: EffectOrigin<'_>,
        kind: IndependentDamage,
        amount: f64,
    ) -> Result<Option<f64>, String> {
        let origin = DamageOrigin::independent(self, HitSource::unit(roles), kind);
        let plan = self.plan_hit(victim, amount.into(), origin);
        self.resolve_hit(action, plan)
            .map(|hit| hit.map(|receipt| receipt.amount))
    }

    /// 即时命中返回通知前冻结的实扣记录。失效返回 None，零伤害仍保留命中记录。
    fn resolve_hit(
        &mut self,
        action: EffectOrigin<'_>,
        plan: segment::PlannedHit,
    ) -> Result<Option<DamageReceipt>, String> {
        self.with_hit_boundary(|state| {
            let Some(applied) =
                state.apply_hit(action, plan.into_charge(), &mut DamageSettlement::default())?
            else {
                return Ok(None);
            };
            let receipt = applied.report.receipt;
            let is_break = applied.report.break_damage;
            let notify = |s: &mut Self| {
                if let Some(hit) = s.notify_damage(action, applied)? {
                    s.settle_deaths(action, [hit])?;
                }
                Ok(())
            };
            // 击破回调沿用当前元素，其余损血回调从独立的伤害上下文开始。
            if is_break {
                notify(state)?;
            } else {
                state.with_damage_context(Default::default(), notify)?;
            }
            Ok(Some(receipt))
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
        let life = self.unit_life(victim);
        // 技能持续伤害保留原类别及别名，击破持续伤害沿用击破分类。
        let change = EventResult::PendingDamage {
            tag: self.damage_context.tag,
            snapshot: None,
            kind: kind.map(|k| self.classify_hit(source, k)),
            additional: false,
        };
        self.dispatch_unit_change(event, source, victim, Some(action), change)?;
        Ok(life.can_receive_hit(self))
    }

    /// 击破和后续状态共用防御、抗性、易伤与货币战争击破增幅。
    pub(in crate::engine) fn break_amount(
        &mut self,
        source: DamageSource,
        victim: UnitId,
        action: EffectOrigin<'_>,
        input: state::BreakPart,
        phase: super::BreakPhase,
    ) -> Result<f64, String> {
        use super::BreakPhase;
        let (actor, panel) = (source.actor(), source.panel());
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

    /// 每一份伤害都持有原始绑定，先后核对计算监听、组切换和保命付款引发的变化。
    fn apply_hit(
        &mut self,
        action: EffectOrigin<'_>,
        mut charge: Charge<'_>,
        settlement: &mut DamageSettlement,
    ) -> Result<Option<AppliedHit>, String> {
        if !charge.recheck(self, action)? {
            return Ok(None);
        }
        let life = charge.life;
        let victim = life.id();
        let hit = charge.hit;
        let origin = charge.origin();
        let binding = origin.source();
        let actor = binding.actor();
        let source = binding.event();
        let class = origin.class();
        let kind = class.kind();
        let shared = charge.shared();
        let additional = origin.is_additional();
        let counts_as_hit = charge.counts_as_hit();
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
            if !self.notify_calculated_damage(
                &mut charge,
                listeners::CalculatedDamage {
                    actor,
                    victim,
                    action,
                    amount,
                    real,
                },
            )? {
                return Ok(None);
            }
        }
        if self.attack_guards(actor, victim, additional) {
            amount = 0.;
        }
        let blocked = amount > 0. && self.barrier_blocks(victim, kind)?;
        if blocked {
            amount = 0.;
        }
        if amount > 0. && !self.rules().banger_guards.is_empty() {
            amount = self.apply_banger_guards(victim, action, amount)?;
        }
        let Some(debit) = self.debit_impact(&mut charge, amount, action)? else {
            return Ok(None);
        };
        let dot_element = match class {
            origin::Classification::BreakDot(element) => Some(element),
            origin::Classification::Attack(ty) if ty.original == AttackType::Dot => {
                self.damage_context.element
            }
            _ => None,
        };
        let state::Debit {
            pool,
            guard,
            loss: hp_loss,
            zero,
            occupied: _occupied,
            shields: shield::Absorption {
                absorbed, broken, ..
            },
        } = debit;
        let confirmed = charge.confirm(self, settlement, blocked);
        let receipt = DamageReceipt {
            source,
            tag: self.damage_context.tag,
            additional: additional && !shared,
            shared,
            burn: hit.burn,
            break_damage: class.attack_type().is_none(),
            counts_as_hit,
            dot_element,
            amount,
            absorbed,
            hp_loss,
            lethal: zero,
            critical: hit.critical,
            lucky: hit.lucky_multiplier.is_some(),
            attack_type: class.attack_type(),
        };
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
            TraceData::Damage(&receipt),
        );
        #[cfg(feature = "diagnostics")]
        for (event, target, value) in [
            ("shield_absorbed", victim, absorbed),
            ("hp_loss", pool, hp_loss),
        ] {
            trace!(self, event, source, target, action.label(), value);
        }
        #[cfg(feature = "diagnostics")]
        if let Some(occupied) = _occupied {
            trace!(self, "occupied_hp_ratio", actor, victim, None, occupied);
        }
        let (target_total, joint) = confirmed.record(self, amount)?;
        let report = DamageReport {
            life,
            receipt,
            attack: self.damage_attack_snapshot(additional),
            target_total,
            joint,
        };
        self.mark_reporter_hit(actor, victim, action, report.attack_type)?;
        debug_assert_eq!(life.pool(), pool);
        let applied = AppliedHit {
            report,
            binding,
            broken,
            scope: self.target_context(),
        };
        if let Some((guard, cost)) = guard {
            self.pay_guard_cost(guard, action, cost)?;
        }
        Ok(Some(applied))
    }
}
