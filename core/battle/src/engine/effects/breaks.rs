//! 按目标实时弱点削韧。击破伤害和附带状态共享施加时的击破特攻。
use super::*;
use crate::engine::combat::BreakPhase;
mod super_break;
use crate::modifiers::{Lifetime, ModifierDefinition, PropertyChange, StackMode, TickUnit};
use std::sync::LazyLock;

#[derive(Clone, Copy)]
pub(super) enum Reduction {
    Raw,
    Imaginary(BreakDamage),
    Elemental {
        element: Element,
        efficiency: f64,
        ignore_weakness: f64,
        super_break: Option<f64>,
        profile: BreakDamage,
    },
}

impl Reduction {
    pub(super) fn elemental(
        element: Element,
        ignore_weakness: f64,
        efficiency: f64,
        super_break: Option<f64>,
        profile: BreakDamage,
    ) -> Result<Self, String> {
        if !(0.0..=1.0).contains(&ignore_weakness)
            || !efficiency.is_finite()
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
                burn_ratio: None,
            }
        })
    });
    &RULES[element as usize]
}

impl<F: DamageFormula> State<'_, F> {
    /// 扣除韧性，只有当活着的目标韧性从正数降到零时产生击破。
    pub(super) fn reduce_toughness(
        &mut self,
        actor: usize,
        action: &str,
        amount: f64,
        target: Target,
        mode: Reduction,
    ) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. {
            return Err("toughness reduction must be finite and non-negative".into());
        }
        let profile = match mode {
            Reduction::Raw => None,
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
            if !self.units[recipient].alive() {
                continue;
            }
            let before = self.units[recipient].toughness;
            let maximum = if let Some((element, _)) = profile {
                self.checked_gauge(recipient, before, element.name())?
            } else {
                None
            };
            // 打空韧性的这一段不重复转化，后续段各自检查破韧状态。
            if before == 0.
                && self.units[recipient].toughness_broken
                && self.try_super_break(actor, recipient, action, amount, mode)?
            {
                continue;
            }
            let amount = self.effective_reduction(actor, recipient, amount, mode)?;
            let after = (before - amount).max(0.0);
            if before > after
                && self.units[actor].ally != self.units[recipient].ally
                && self.attack.is_current(actor, self.event_depth)
            {
                let loss = if let Some(snapshot) = &mut self.attack.snapshot {
                    &mut snapshot.toughness_loss
                } else {
                    &mut self.attack.opening_toughness_loss
                };
                *loss = finite(*loss + (before - after), "attack toughness loss")?;
            }
            if !(before > 0.0 && after == 0.0) {
                self.units[recipient].toughness = after;
                continue;
            }

            if self.listeners.observes(BattleEvent::BeforeBreak) {
                let lives = self.units[recipient].revivals_left;
                self.dispatch_event(
                    BattleEvent::BeforeBreak,
                    Some(recipient.into()),
                    Some(action),
                    None,
                    EventContext {
                        source: Some(actor.into()),
                        target: Some(recipient),
                        change: EventResult::None,
                    },
                )?;
                let unit = &self.units[recipient];
                if !unit.alive() || unit.revivals_left != lives || unit.toughness_broken {
                    continue;
                }
            }
            let damage = if let Some((element, p)) = profile {
                let id = self.units[recipient].spec.id;
                let max = maximum.ok_or_else(|| {
                    format!(
                        "missing max_toughness for {} break target {id}",
                        element.name()
                    )
                })?;
                let snapshot = self.break_snapshot(actor, recipient, element, max, p)?;
                let amount = self.break_amount(
                    actor,
                    recipient,
                    action,
                    element,
                    snapshot.immediate,
                    BreakPhase::Initial,
                )?;
                Some((amount, snapshot))
            } else {
                None
            };
            let revivals_left = self.units[recipient].revivals_left;
            self.units[recipient].toughness = after;
            self.units[recipient].toughness_broken = true;
            trace!(
                self,
                "break",
                actor,
                Some(recipient),
                Some(action),
                None,
                None
            );
            let mut context = EventContext {
                source: Some(actor.into()),
                target: Some(recipient),
                change: EventResult::None,
            };
            self.dispatch_event(
                BattleEvent::Break,
                Some(recipient.into()),
                Some(action),
                None,
                context,
            )?;
            // Break listeners can kill the target or end its current life by reviving it.
            if let Some((amount, snapshot)) = damage.filter(|_| {
                self.units[recipient].alive()
                    && self.units[recipient].revivals_left == revivals_left
            }) {
                let (report, broken) = self.apply_damage(
                    HitKind::Break,
                    actor.into(),
                    recipient,
                    action,
                    DamageResult::plain(amount),
                )?;
                context.change = EventResult::Damage(report);
                self.settle_hp_loss(recipient, context, action, &broken)?;
                if matches!(mode, Reduction::Elemental { .. })
                    && self.units[recipient].alive()
                    && self.units[recipient].revivals_left == revivals_left
                {
                    self.apply_break_status(actor, recipient, action, snapshot)?;
                }
            }
        }
        Ok(())
    }

    /// 独立的击破伤害沿用元素系数和最大韧性，只结算伤害与生命变化。
    pub(super) fn additional_break_damage(
        &mut self,
        actor: usize,
        victim: usize,
        action: &str,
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
        let unit = &self.units[victim];
        let max = self
            .checked_gauge(victim, unit.toughness, element.name())?
            .ok_or_else(|| format!("missing max_toughness for break target {}", unit.spec.id))?;
        let snapshot = self.break_snapshot(actor, victim, element, max, profile)?;
        let amount = self.break_amount(
            actor,
            victim,
            action,
            element,
            finite(snapshot.immediate * ratio, "additional break damage")?,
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

    fn effective_reduction(
        &self,
        actor: usize,
        recipient: usize,
        amount: f64,
        mode: Reduction,
    ) -> Result<f64, String> {
        if let Reduction::Elemental {
            efficiency,
            ignore_weakness,
            element,
            ..
        } = mode
        {
            let ratio = if ignore_weakness == 1.
                || self.target_has_weakness(Some(recipient), element, "toughness")?
            {
                1.
            } else {
                ignore_weakness
            };
            self.adjusted_reduction(actor, amount * ratio, efficiency)
        } else {
            Ok(amount)
        }
    }

    fn adjusted_reduction(
        &self,
        actor: usize,
        amount: f64,
        efficiency: f64,
    ) -> Result<f64, String> {
        let bonus = self.total(actor, Attribute::BreakEfficiency)?;
        finite(
            amount * finite(1. + efficiency + bonus, "break efficiency")?.max(0.),
            "effective toughness reduction",
        )
    }

    fn break_effect(&self, actor: usize, p: BreakDamage) -> Result<f64, String> {
        let effect = finite(
            p.break_effect + self.total(actor, Attribute::BreakEffect)?,
            "break effect",
        )?;
        if effect < 0. {
            return Err("negative break effect".into());
        }
        Ok(effect)
    }

    pub(in crate::engine) fn checked_gauge(
        &self,
        recipient: usize,
        before: f64,
        label: &str,
    ) -> Result<Option<f64>, String> {
        let id = self.units[recipient].spec.id;
        let max = self.units[recipient].max_toughness;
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
        actor: usize,
        victim: usize,
        element: Element,
        max: f64,
        p: BreakDamage,
    ) -> Result<Snapshot, String> {
        use Element::*;
        let effect = self.break_effect(actor, p)?;
        let multiplier = 1. + effect;
        let level = p.level_multiplier;
        let base = level * (2. + max / p.stance_unit) / 4.;
        let unit = &self.units[victim];
        let elite = self.elite_or_boss(unit.spec.id);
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
            per_stack: finite(tick * multiplier, "break tick")?,
            stacks,
            extra_delay: delay * multiplier,
        })
    }

    fn apply_break_status(
        &mut self,
        actor: usize,
        victim: usize,
        action: &str,
        s: Snapshot,
    ) -> Result<(), String> {
        let element = s.element;
        let kind = status_kind(element);
        let id = status_id(element);
        let key = self.modifier_index.known(id);
        let axis = self.units[victim].axis;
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
        let mut values = vec![];
        if element == Element::Ice {
            values.push((Property::Restrict(Permission::Action), 1.));
        } else if element == Element::Imaginary {
            let u = &self.units[victim];
            let base = self
                .input
                .mechanics
                .base_speed
                .get(u.spec.id)
                .copied()
                .unwrap_or(u.spec.stats.speed);
            values.push((Property::Bonus(Attribute::Speed), -0.1 * base));
            self.prepare_speed(victim, false)?;
        }
        let source = self.units[actor].spec.id;
        let book = &mut self.units[victim].modifiers;
        let _stacks = book.apply(
            key,
            (actor, source),
            s.stacks,
            definition(element),
            values,
            None,
        );
        book.attach_break_tick(key, actor, element, s.per_stack, self.actions)?;
        self.has_normal_turn_start_end = true;
        self.listeners
            .register(listeners::Subscription::ModifierClock(
                BattleEvent::NormalTurnStartEnd,
            ));
        if element == Element::Imaginary {
            self.sync_speeds()?;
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
        self.dispatch_debuff(actor, action, victim)?;
        if kind == StatusKind::Control {
            self.control_applied(actor, victim, action)?;
        }
        Ok(())
    }

    /// 先结算回合开始伤害，再由 NormalTurnStartEnd 统一扣除寿命。
    pub(in crate::engine) fn tick_breaks(&mut self, victim: usize) -> Result<bool, String> {
        let scheduled: Vec<_> = self.units[victim]
            .modifiers
            .instances
            .iter()
            .filter_map(|m| m.break_tick.as_ref().map(|tick| tick.serial))
            .collect();
        self.resolve_break_ticks(victim, scheduled, None)
    }

    pub(in crate::engine) fn resolve_break_ticks(
        &mut self,
        victim: usize,
        scheduled: Vec<u64>,
        detonation: Option<f64>,
    ) -> Result<bool, String> {
        let mut frozen = false;
        let lives = self.units[victim].revivals_left;
        for serial in scheduled {
            let unit = &mut self.units[victim];
            if !unit.alive() || unit.revivals_left != lives {
                break;
            }
            let Some((actor, element, key, base)) =
                unit.modifiers.instances.iter_mut().find_map(|m| {
                    let tick = m.break_tick.as_mut()?;
                    if tick.serial != serial {
                        return None;
                    }
                    if detonation.is_none() {
                        tick.ticked = true;
                    }
                    Some((
                        m.source_index,
                        tick.element,
                        m.state.id,
                        tick.per_stack * f64::from(m.state.stacks) * detonation.unwrap_or(1.),
                    ))
                })
            else {
                continue;
            };
            if element == Element::Imaginary {
                continue;
            }
            let id = self.modifier_index[key].name;
            let amount =
                self.break_amount(actor, victim, id, element, base, BreakPhase::Periodic)?;
            let (mut report, broken) = self.apply_damage(
                HitKind::Break,
                actor.into(),
                victim,
                id,
                DamageResult::plain(amount),
            )?;
            report.dot_element = element.supports_dot().then_some(element);
            let context = EventContext {
                source: Some(actor.into()),
                target: Some(victim),
                change: EventResult::Damage(report),
            };
            self.settle_hp_loss(victim, context, id, &broken)?;
            if element == Element::Ice
                && self.units[victim].alive()
                && self.units[victim].revivals_left == lives
            {
                frozen = true;
                self.shift_axis(actor, id, self.primary(victim), 0.5, true, None)?;
            }
        }
        Ok(frozen)
    }
}
