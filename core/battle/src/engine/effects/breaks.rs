//! 按目标实时弱点削韧。击破伤害和附带状态共享施加时的击破特攻。
use super::*;
use crate::engine::combat::BreakPhase;
mod super_break;
use crate::engine::state::{BreakPart, ExoToughness};
use crate::modifiers::{
    ActiveModifier, BreakTick, Lifetime, ModifierDefinition, PropertyChange, StackMode, TickUnit,
};
use std::sync::LazyLock;

/// 一段削韧的结算规则。原始扣韧、旧版虚数击破和通用属性击破共用韧性与事件。
#[derive(Clone, Copy)]
pub(super) enum Reduction {
    /// 仅扣韧并通知击破，不结算属性伤害。
    Raw,
    /// 强制击破跳过中间条，沿用击破事件链。
    Forced { ignore_lock: bool },
    /// 使用虚数击破伤害，附带状态由调用方处理。
    Imaginary(BreakDamage),
    /// 依次处理弱点、削韧效率、击破伤害与异常状态、超击破。
    Elemental {
        element: Element,
        /// 普通削韧加算技能和持有者效率，固定削韧用 None 跳过两者。
        efficiency: Option<f64>,
        ignore_weakness: f64,
        super_break: Option<f64>,
        profile: BreakDamage,
    },
}

impl Reduction {
    /// 校验属性削韧参数。固定削韧省略效率，弱点判定与普通削韧相同。
    pub(super) fn elemental(
        element: Element,
        ignore_weakness: f64,
        efficiency: Option<f64>,
        super_break: Option<f64>,
        profile: BreakDamage,
    ) -> Result<Self, String> {
        if !(0.0..=1.0).contains(&ignore_weakness)
            || efficiency.is_some_and(|v| !v.is_finite())
            || super_break.is_some_and(|v| !v.is_finite() || v < 0.)
        {
            return Err("invalid elemental toughness parameters".into());
        }
        Ok(Self::Elemental {
            element,
            efficiency,
            ignore_weakness,
            super_break,
            profile,
        })
    }
}

impl BreakDamage {
    fn validate(self, label: &str) -> Result<(), String> {
        for (name, value) in [
            ("level_multiplier", self.level_multiplier),
            ("stance_unit", self.stance_unit),
        ] {
            if !value.is_finite() || value <= 0. {
                return Err(format!("{label} break {name} must be finite and positive"));
            }
        }
        if !self.break_effect.is_finite() || self.break_effect < 0. {
            return Err(format!(
                "{label} break break_effect must be finite and non-negative"
            ));
        }
        Ok(())
    }
}

struct Snapshot {
    element: Element,
    immediate: f64,
    base_break_effect: f64,
    per_stack: f64,
    stacks: u32,
    extra_delay: f64,
}

pub(in crate::engine) fn status_id(element: Element) -> &'static str {
    match element {
        Element::Physical => "break/bleed",
        Element::Fire => "break/burn",
        Element::Ice => "break/freeze",
        Element::Thunder => "break/shock",
        Element::Wind => "break/wind_shear",
        Element::Quantum => "break/entanglement",
        Element::Imaginary => "break/imprisonment",
    }
}

pub(super) fn status_kind(element: Element) -> StatusKind {
    match element {
        Element::Imaginary | Element::Quantum | Element::Ice => StatusKind::Control,
        _ => StatusKind::Debuff,
    }
}

fn definition(element: Element) -> &'static ModifierDefinition {
    static RULES: LazyLock<[ModifierDefinition; 7]> = LazyLock::new(|| {
        Element::ALL.map(|e| {
            let mut properties = vec![];
            if e == Element::Ice {
                properties.push(PropertyChange {
                    property: Property::Restrict(Permission::Action),
                    value: crate::expression::Expression::Constant { value: 1. },
                });
            } else if e == Element::Imaginary {
                properties.push(PropertyChange {
                    property: Property::SpeedAddedRatio,
                    value: crate::expression::Expression::Constant { value: -0.1 },
                });
            }
            ModifierDefinition {
                stack_mode: if e == Element::Wind {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceGlobal
                },
                max_stacks: if matches!(e, Element::Quantum | Element::Wind) {
                    5
                } else {
                    1
                },
                lifetime: Some(Lifetime {
                    event: BattleEvent::NormalTurnStartEnd,
                    unit: TickUnit::Owner,
                    ticks: if status_kind(e) == StatusKind::Control {
                        1
                    } else {
                        2
                    },
                }),
                properties,
            }
        })
    });
    &RULES[element as usize]
}

impl ExoToughness {
    /// 原韧性耗尽时确定本轮额外韧性。多重韧性优先，并同时修正首条和上限。
    fn start(
        book: &crate::modifiers::ModifierBook<'_>,
        maximum: Option<f64>,
    ) -> Result<Self, String> {
        let multi = book.delta(Property::MultiToughnessRatio)?;
        let single = book.delta(Property::ExoToughnessRatio)?;
        if multi <= 0. && single <= 0. {
            return Ok(Self::default());
        }
        let maximum = maximum.ok_or("exo toughness requires max_toughness")?;
        if !maximum.is_finite() || maximum <= 0. {
            return Err("exo toughness requires positive finite max_toughness".into());
        }
        if multi <= 0. {
            return Ok(Self {
                current: finite(maximum * single, "exo toughness")?,
                ..Self::default()
            });
        }
        let count = book.delta(Property::MultiToughnessCount)?;
        let multiplier = book.delta(Property::MultiToughnessIncrement)?;
        let limit = book.delta(Property::MultiToughnessMaxRatio)?;
        let cut = book.delta(Property::ExoToughnessReduction)?;
        if !(1.0..=f64::from(u16::MAX)).contains(&count)
            || count.fract() != 0.
            || multiplier < 1.
            || limit < multi
            || cut < 0.
            || cut >= multi
        {
            return Err("invalid multi toughness count, growth, cap or reduction".into());
        }
        let current = finite(maximum * (multi - cut), "multi toughness")?;
        let cap = finite(maximum * (limit - cut), "multi toughness cap")?;
        Ok(Self {
            current,
            next: (current * multiplier).min(cap),
            multiplier,
            cap,
            remaining: count as u16 - 1,
        })
    }

    /// 当前条耗尽后切换到下一条，最后一条耗尽时清空。
    fn advance(&mut self) {
        if self.remaining == 0 {
            *self = Self::default();
        } else {
            self.remaining -= 1;
            self.current = self.next;
            self.next = (self.next * self.multiplier).min(self.cap);
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 逐目标结算一段削韧，仅在存活目标的韧性从正数降到零时产生击破。
    ///
    /// 多重韧性可在同一段连续击破，单条虚韧性从下一段开始消耗。
    /// 先按本段的弱点和效率确定超击破可用的削韧量，再按锁韧及剩余韧性计算实际扣除量。
    /// 攻击统计只累计实际扣除量。若本段击破，先处理击破事件、伤害及附带状态，
    /// 再向同一条生命结算段首已获得的超击破。没有结界时，转化从击破后的下一段开始。
    pub(super) fn reduce_toughness(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
        target: Target,
        mode: Reduction,
    ) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. {
            return Err("toughness reduction must be finite and non-negative".into());
        }
        let profile = match mode {
            Reduction::Raw | Reduction::Forced { .. } => None,
            Reduction::Imaginary(p) => Some((Element::Imaginary, p)),
            Reduction::Elemental {
                element, profile, ..
            } => Some((element, profile)),
        };
        if let Some((element, p)) = profile {
            p.validate(element.name())?;
        }
        let linked = self.is_linked_actor(actor);
        for recipient in self.targets(actor, action, target)? {
            if linked && !self.can_act(actor) {
                break;
            }
            if !self.units[recipient.index()].alive() {
                continue;
            }
            let before = self.units[recipient.index()].toughness;
            let maximum = if let Some((element, _)) = profile {
                self.checked_gauge(recipient, before, element.name())?
            } else {
                None
            };
            let broken = before == 0. && self.units[recipient.index()].toughness_broken;
            let forced = matches!(mode, Reduction::Forced { .. });
            if forced && self.units[recipient.index()].toughness_broken {
                continue;
            }
            let reduction = if forced {
                before
            } else {
                self.with_hit_weakness(recipient, profile.map(|(element, _)| element), |state| {
                    state.effective_reduction(actor, recipient, amount, mode, broken)
                })?
            };
            // 转化取本段可削韧量。锁韧与剩余韧性只限制实际扣除量，击破当段也仅转化一次。
            let conversion = if broken || before > 0. {
                self.super_break_snapshot(actor, recipient, reduction, mode, broken)?
            } else {
                None
            };
            let locked = !matches!(mode, Reduction::Forced { ignore_lock: true })
                && self.units[recipient.index()].toughness_locked()?;
            // 本段削韧及其提前转化都属于回调前的目标和生命池。
            let life = self.damage_life(recipient);
            let mut left = if locked { 0. } else { reduction };
            // 强制击破也能处理退出击破后尚未回填的空条。
            let mut force_empty = forced && before == 0. && !locked;
            let mut committed = false;
            while (left > 0. || force_empty) && life.is_current(self) {
                force_empty = false;
                let unit = &self.units[recipient.index()];
                let extra = unit.toughness_broken && unit.toughness == 0.;
                let gauge = if extra {
                    unit.exo.current
                } else {
                    unit.toughness
                };
                if gauge <= 0. && !forced {
                    break;
                }
                let prior = unit.exo;
                let prior_gauge = unit.toughness;
                let prior_broken = unit.toughness_broken;
                let multi = extra && prior.multiplier > 0.;
                let loss = left.min(gauge);
                // 只有实际扣除的韧性计入攻击。最后一条主韧性要等所有前置回调通过。
                let count_loss = !forced
                    && self.units[actor.index()].ally != unit.ally
                    && self.attack.is_current(actor, self.event_depth);
                let record_loss = |state: &mut Self| -> Result<(), String> {
                    if let Some((element, _)) = profile {
                        state.reveal_weakness(recipient, element);
                    }
                    if count_loss {
                        let total = if let Some(snapshot) = &mut state.attack.snapshot {
                            &mut snapshot.toughness_loss
                        } else {
                            &mut state.attack.opening_toughness_loss
                        };
                        *total = finite(*total + loss, "attack toughness loss")?;
                    }
                    Ok(())
                };
                left -= loss;
                if gauge - loss > 8. * f64::EPSILON * reduction.max(gauge) {
                    record_loss(self)?;
                    let unit = &mut self.units[recipient.index()];
                    if extra {
                        unit.exo.current -= loss;
                    } else {
                        unit.toughness -= loss;
                    }
                    break;
                }
                let mut context = EventContext {
                    source: Some(actor.into()),
                    target: Some(recipient),
                    change: EventResult::None,
                };
                if !extra && !forced && unit.toughness_bars > 1 {
                    let next = unit
                        .max_toughness
                        .ok_or("missing max_toughness for multiple bars")?;
                    let unit = &mut self.units[recipient.index()];
                    unit.toughness_bars -= 1;
                    unit.toughness = next;
                    record_loss(self)?;
                    self.dispatch_event(
                        BattleEvent::ToughnessBarDepleted,
                        Some(recipient.into()),
                        Some(action),
                        None,
                        context,
                    )?;
                    break;
                }
                let same_break = |state: &Self, expected_exo: ExoToughness| {
                    let unit = &state.units[recipient.index()];
                    life.is_current(state)
                        && unit.toughness_broken == prior_broken
                        && unit.exo == expected_exo
                        && unit.toughness == prior_gauge
                        && (extra || forced || unit.toughness_bars <= 1)
                };
                if self.listeners.observes(BattleEvent::BeforeBreak) {
                    self.dispatch_event(
                        BattleEvent::BeforeBreak,
                        Some(recipient.into()),
                        Some(action),
                        None,
                        context,
                    )?;
                    if linked && !self.can_act(actor) {
                        // 一段可跨多条韧性。已扣过韧时停止后续击破，保留本段转化。
                        if committed {
                            break;
                        }
                        return Ok(());
                    }
                    if !same_break(self, prior) {
                        break;
                    }
                }
                if extra {
                    self.units[recipient.index()].exo.advance();
                    record_loss(self)?;
                    if self.listeners.observes(BattleEvent::ExoBreak) {
                        self.dispatch_event(
                            BattleEvent::ExoBreak,
                            Some(recipient.into()),
                            Some(action),
                            None,
                            context,
                        )?;
                        if !life.is_current(self) || !self.units[recipient.index()].toughness_broken
                        {
                            break;
                        }
                    }
                }
                let damage = if let Some((element, p)) = profile {
                    let id = self.units[recipient.index()].spec.rule_id;
                    let max = maximum.ok_or_else(|| {
                        format!(
                            "missing max_toughness for {} break target {id}",
                            element.name()
                        )
                    })?;
                    let expected_exo = self.units[recipient.index()].exo;
                    let valid = self.before_damage_roll(actor, recipient, action, None, false)?;
                    // 额外韧性已在 ExoBreak 前扣除，主韧性仍待提交。
                    if !extra && linked && !self.can_act(actor) {
                        return Ok(());
                    }
                    if !valid || !same_break(self, expected_exo) {
                        break;
                    }
                    let snapshot = self.break_snapshot(actor, recipient, element, max, p)?;
                    let amount = self.break_amount(
                        actor,
                        recipient,
                        action,
                        element,
                        BreakPart {
                            base: snapshot.immediate,
                            base_break_effect: p.break_effect,
                        },
                        BreakPhase::Initial,
                    )?;
                    Some((amount, snapshot))
                } else {
                    None
                };
                if !extra {
                    record_loss(self)?;
                    let unit = &mut self.units[recipient.index()];
                    unit.exo = ExoToughness::start(&unit.modifiers, unit.max_toughness)?;
                    unit.toughness = 0.;
                    unit.toughness_bars = 0;
                    unit.toughness_broken = true;
                }
                committed = true;
                trace!(
                    self,
                    "break",
                    actor,
                    Some(recipient),
                    Some(action.label()),
                    None,
                    None
                );
                self.dispatch_event(
                    BattleEvent::Break,
                    Some(recipient.into()),
                    Some(action),
                    None,
                    context,
                )?;
                // 击破监听可能击杀或复活目标，后续伤害不能跨越本次生命。
                if let Some((amount, snapshot)) = damage.filter(|_| life.is_current(self)) {
                    let (report, broken) = self.apply_damage(
                        HitKind::Break,
                        actor.into(),
                        recipient,
                        action,
                        DamageResult::plain(amount),
                    )?;
                    context.change = EventResult::Damage(report);
                    self.settle_hp_loss(recipient, context, action, &broken)?;
                    if !multi
                        && matches!(mode, Reduction::Elemental { .. })
                        && life.is_current(self)
                        && self.units[recipient.index()].toughness_broken
                    {
                        self.apply_break_status(actor, recipient, action, snapshot)?;
                    }
                }

                let unit = &self.units[recipient.index()];
                if unit.exo.multiplier == 0.
                    || !unit.toughness_broken
                    || (linked && !self.can_act(actor))
                    || (left > 0. && unit.toughness_locked()?)
                {
                    break;
                }
            }
            if let Some(snapshot) = conversion.filter(|_| life.is_current(self)) {
                self.apply_super_break(actor, recipient, action, snapshot)?;
            }
        }
        Ok(())
    }

    /// 独立的击破伤害沿用元素系数和最大韧性，只结算伤害与生命变化。
    pub(super) fn additional_break_damage(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        ratio: f64,
        profile: BreakDamage,
    ) -> Result<(), String> {
        if !ratio.is_finite() || ratio < 0. {
            return Err("additional break damage ratio must be finite and non-negative".into());
        }
        if ratio == 0. {
            return Ok(());
        }
        profile.validate(element.name())?;
        let unit = &self.units[victim.index()];
        let max = self
            .checked_gauge(victim, unit.toughness, element.name())?
            .ok_or_else(|| {
                format!(
                    "missing max_toughness for break target {}",
                    unit.spec.rule_id
                )
            })?;
        if !self.before_damage_roll(actor, victim, action, None, false)?
            || (self.is_linked_actor(actor) && !self.can_act(actor))
        {
            return Ok(());
        }
        let snapshot = self.break_snapshot(actor, victim, element, max, profile)?;
        let amount = self.break_amount(
            actor,
            victim,
            action,
            element,
            BreakPart {
                base: finite(snapshot.immediate * ratio, "additional break damage")?,
                base_break_effect: profile.break_effect,
            },
            BreakPhase::Additional,
        )?;
        let (report, broken) = self.apply_damage(
            HitKind::Break,
            actor.into(),
            victim,
            action,
            DamageResult::plain(amount),
        )?;
        let context = EventContext {
            source: Some(actor.into()),
            target: Some(victim),
            change: EventResult::Damage(report),
        };
        self.settle_hp_loss(victim, context, action, &broken)
    }

    /// 未破韧时按实时弱点和无视比例折算，已破韧时按技能全额削韧计算转化。
    fn effective_reduction(
        &self,
        actor: UnitId,
        recipient: UnitId,
        amount: f64,
        mode: Reduction,
        broken: bool,
    ) -> Result<f64, String> {
        if let Reduction::Elemental {
            efficiency,
            ignore_weakness,
            element,
            ..
        } = mode
        {
            let ratio = if broken
                || ignore_weakness == 1.
                || self.target_has_weakness(Some(recipient), element, "toughness")?
            {
                1.
            } else {
                self.units[actor.index()]
                    .modifiers
                    .ignore_weakness_ratio(ignore_weakness)?
            };
            match efficiency {
                Some(efficiency) => self.adjusted_reduction(actor, amount * ratio, efficiency),
                None => Ok(amount * ratio),
            }
        } else {
            Ok(amount)
        }
    }

    /// 合计技能和状态的弱点击破效率。效率降至零以下时本段不削韧。
    fn adjusted_reduction(
        &self,
        actor: UnitId,
        amount: f64,
        efficiency: f64,
    ) -> Result<f64, String> {
        let bonus = self.total(actor, Attribute::BreakEfficiency)?;
        finite(
            amount * finite(1. + efficiency + bonus, "break efficiency")?.max(0.),
            "effective toughness reduction",
        )
    }

    /// 合并养成面板与实时击破特攻，供击破和超击破共用。
    fn break_effect(&self, actor: UnitId, p: BreakDamage) -> Result<f64, String> {
        let effect = finite(
            p.break_effect + self.total(actor, Attribute::BreakEffect)?,
            "break effect",
        )?;
        if effect < 0. {
            return Err("negative break effect".into());
        }
        Ok(effect)
    }

    /// 校验当前韧性与已配置的上限。需要上限的调用方负责报告缺失的目标。
    pub(in crate::engine) fn checked_gauge(
        &self,
        recipient: UnitId,
        before: f64,
        label: &str,
    ) -> Result<Option<f64>, String> {
        let id = self.units[recipient.index()].spec.rule_id;
        let max = self.units[recipient.index()].max_toughness;
        if !before.is_finite() || before < 0.0 {
            return Err(format!(
                "{label} break target {id} current toughness must be finite and non-negative"
            ));
        }
        if let Some(max) = max {
            if !max.is_finite() || max <= 0.0 {
                return Err(format!(
                    "{label} break target {id} max_toughness must be finite and positive"
                ));
            }
            if before > max {
                return Err(format!(
                            "{label} break target {id} current toughness {before} exceeds max_toughness {max}"
                        ));
            }
        }

        Ok(max)
    }

    fn break_snapshot(
        &self,
        actor: UnitId,
        victim: UnitId,
        element: Element,
        max: f64,
        p: BreakDamage,
    ) -> Result<Snapshot, String> {
        use Element::*;
        let effect = self.break_effect(actor, p)?;
        let multiplier = 1. + effect;
        let level = p.level_multiplier;
        let base = level * (2. + max / p.stance_unit) / 4.;
        let unit = &self.units[victim.index()];
        let elite = self.elite_or_boss(unit.spec.rule_id);
        let (coef, tick, stacks, delay) = match element {
            Physical => (
                2.,
                (unit.health.max_hp * if elite { 0.07 } else { 0.16 }).min(2. * base),
                1,
                0.,
            ),
            Fire => (2., level, 1, 0.),
            Ice => (1., level, 1, 0.),
            Thunder => (1., 2. * level, 1, 0.),
            Wind => (1.5, level, if elite { 3 } else { 1 }, 0.),
            Quantum => (0.5, 0.6 * base, 1, 0.2),
            Imaginary => (0.5, 0., 1, 0.3),
        };
        Ok(Snapshot {
            element,
            immediate: finite(coef * base * multiplier, "break damage")?,
            base_break_effect: p.break_effect,
            per_stack: finite(tick * multiplier, "break tick")?,
            stacks,
            extra_delay: delay * multiplier,
        })
    }

    fn apply_break_status(
        &mut self,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        s: Snapshot,
    ) -> Result<(), String> {
        let element = s.element;
        let kind = status_kind(element);
        #[cfg(feature = "diagnostics")]
        let id = status_id(element);
        let key = self.modifier_index.break_id(element);
        let axis = self.units[victim.index()].axis;
        if let Some(i) = axis {
            self.shift_axis(actor, action, i, -0.25, false, None)?;
        }
        if self.block_incoming_status(actor, victim, kind)? {
            trace!(
                self,
                "effect_immune",
                actor,
                Some(victim),
                Some(id),
                None,
                None
            );
            return Ok(());
        }
        if !self.check_chance(
            actor,
            action,
            victim,
            Chance::Base(1.5),
            kind == StatusKind::Control,
        )? {
            return Ok(());
        }
        if let Some(i) = axis.filter(|_| s.extra_delay > 0.) {
            self.shift_axis(actor, action, i, -s.extra_delay, false, None)?;
        }
        let mut values = crate::modifiers::ModifierValues::Empty;
        if element == Element::Ice {
            values.push((Property::Restrict(Permission::Action), 1.));
        } else if element == Element::Imaginary {
            let u = &self.units[victim.index()];
            let base = self
                .input
                .mechanics
                .base_speed
                .get(&u.spec.rule_id)
                .copied()
                .unwrap_or(u.spec.stats.speed);
            values.push((Property::Bonus(Attribute::Speed), -0.1 * base));
            self.prepare_speed(victim, false)?;
        }
        let book = &mut self.units[victim.index()].modifiers;
        let (instance, displaced) =
            book.apply(key, actor, s.stacks, definition(element), values, None);
        let _stacks = instance.state.stacks;
        book.attach_break_tick(
            key,
            actor,
            element,
            s.per_stack,
            s.base_break_effect,
            self.actions,
        )?;
        self.has_normal_turn_start_end = true;
        self.listeners
            .register(listeners::Subscription::ModifierClock(
                BattleEvent::NormalTurnStartEnd,
            ));
        if element == Element::Imaginary {
            self.sync_speeds()?;
        }
        #[cfg(feature = "diagnostics")]
        if displaced.is_some() {
            trace!(
                self,
                "modifier_removed",
                actor,
                Some(victim),
                Some(id),
                None,
                None
            );
        }
        trace!(
            self,
            "break_status",
            actor,
            Some(victim),
            Some(id),
            Some(f64::from(_stacks)),
            None
        );
        self.finish_replacement(victim, None, displaced)?;
        self.dispatch_status(
            BattleEvent::DebuffApplied,
            actor,
            action,
            victim,
            key,
            false,
        )?;
        if kind == StatusKind::Control {
            self.control_applied(actor, victim, action)?;
        }
        Ok(())
    }

    /// 先结算回合开始伤害，再由 NormalTurnStartEnd 统一扣除寿命。
    pub(in crate::engine) fn tick_breaks(&mut self, victim: UnitId) -> Result<bool, String> {
        let scheduled: Vec<_> = self.units[victim.index()]
            .modifiers
            .instances
            .iter()
            .filter_map(|m| m.break_tick.as_ref().map(|tick| tick.serial))
            .collect();
        self.resolve_break_ticks(victim, scheduled, None)
    }

    pub(in crate::engine) fn resolve_break_ticks(
        &mut self,
        victim: UnitId,
        scheduled: Vec<u64>,
        detonation: Option<f64>,
    ) -> Result<bool, String> {
        fn active_tick<'a>(
            book: &'a mut ModifierBook<'_>,
            serial: u64,
        ) -> Option<(ActiveModifier, &'a mut BreakTick)> {
            book.instances.iter_mut().find_map(|m| {
                let tick = m.break_tick.as_deref_mut().filter(|t| t.serial == serial)?;
                Some((m.state, tick))
            })
        }

        let mut frozen = false;
        let life = self.damage_life(victim);
        for serial in scheduled {
            if !life.is_current(self) {
                break;
            }
            let unit = &mut self.units[victim.index()];
            let Some((status, mut tick)) = active_tick(&mut unit.modifiers, serial) else {
                continue;
            };
            let ActiveModifier {
                source: actor,
                id: key,
                mut stacks,
                ..
            } = status;
            if tick.element == Element::Fire {
                self.before_periodic_damage(BattleEvent::BeforeBurnDamage, actor, victim, key)?;
                if !life.is_current(self) {
                    break;
                }
                let unit = &mut self.units[victim.index()];
                let Some((updated, current)) = active_tick(&mut unit.modifiers, serial) else {
                    continue;
                };
                stacks = updated.stacks;
                tick = current;
            }
            if detonation.is_none() {
                tick.ticked = true;
            }
            let element = tick.element;
            let per_stack = tick.per_stack;
            let base_break_effect = tick.base_break_effect;
            if element == Element::Imaginary {
                continue;
            }
            let id = self.modifier_index[key].name;
            let recheck =
                element.supports_dot() && self.listeners.observes(BattleEvent::BeforeDamage);
            if !self.before_damage_roll(actor, victim, id.into(), None, false)? {
                break;
            }
            // 击破持续伤害与技能持续伤害一样，在命中前回调后读取原实例的层数。
            if recheck {
                let Some((updated, _)) =
                    active_tick(&mut self.units[victim.index()].modifiers, serial)
                else {
                    continue;
                };
                stacks = updated.stacks;
            }
            let base = per_stack * f64::from(stacks) * detonation.unwrap_or(1.);
            let amount = self.break_amount(
                actor,
                victim,
                id.into(),
                element,
                BreakPart {
                    base,
                    base_break_effect,
                },
                BreakPhase::Periodic,
            )?;
            if element.supports_dot()
                && !self.before_dot_hit(actor.into(), victim, id.into(), None)?
            {
                break;
            }
            self.reveal_weakness(victim, element);
            let (mut report, broken) = self.apply_damage(
                if element.supports_dot() {
                    HitKind::BreakDot
                } else {
                    HitKind::Break
                },
                actor.into(),
                victim,
                id.into(),
                DamageResult::plain(amount),
            )?;
            report.dot_element = element.supports_dot().then_some(element);
            let context = EventContext {
                source: Some(actor.into()),
                target: Some(victim),
                change: EventResult::Damage(report),
            };
            self.settle_hp_loss(victim, context, id.into(), &broken)?;
            if element == Element::Ice && life.is_current(self) {
                frozen = true;
                self.shift_axis(actor, id.into(), self.primary(victim), 0.5, true, None)?;
            }
        }
        Ok(frozen)
    }
}
