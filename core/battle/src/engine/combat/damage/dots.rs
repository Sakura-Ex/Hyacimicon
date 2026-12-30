//! 技能持续伤害和提前结算共用来源快照及目标实时面板。
use super::{hit::HitRuleInput, DamageBatch, DamageOrigin, DamagePreview, DamageSource, HitSource};
use crate::engine::*;
use crate::mechanics::binding::CapturePoint;
use crate::modifiers::{ActiveDot, DotBase, DotBinding, DotFormula, DotSnapshot};

/// 来源面板保存在快照中。受控攻击可把实际命中归给另一个单位。
pub(in crate::engine) enum DotTick {
    Attack(Target, super::PendingHit),
    Instant {
        source: DamageSource,
        nonlethal: bool,
    },
    Periodic {
        source: DamageSource,
        reference: state::DotRef,
        applied: Option<state::ModifierRef>,
        natural: bool,
        stacks: u32,
        multiplier: f64,
        burn: bool,
    },
}

/// 选择本次要结算的持续伤害。仅随机引爆需要抽取来源。
pub(in crate::engine) enum DotTrigger<'a> {
    TurnStart,
    /// 即时结算另需匹配本次安装，由施加方扣次，保留自然回合的计时标记。
    LifetimeStep(state::ModifierRef),
    Detonate(f64, Option<Element>),
    Random(UnitId, EffectOrigin<'a>, u32),
}

impl state::DotRef {
    /// 同源重写可延续伤害快照。施加时的即时结算还须属于原先那次安装。
    fn active_dot<'s, F>(
        self,
        state: &'s mut State<'_, F>,
        applied: Option<state::ModifierRef>,
    ) -> Option<(&'s mut ActiveDot, u32, bool)> {
        let m = self.get_mut(state)?;
        if applied.is_some_and(|r| r != state::ModifierRef::capture(self.id().holder, None, m)) {
            return None;
        }
        let stacks = m.dot_stacks();
        let burn = m.matches_dot(Element::Fire);
        Some((m.dot.as_deref_mut()?, stacks, burn))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同阵营的独立增幅在每笔伤害时读取，覆盖光环生效前已经施加的状态。
    pub(super) fn team_dot_bonus(&self, actor: UnitId) -> Result<f64, String> {
        self.living_side(self.units[actor].ally)
            .try_fold(0., |sum, id| {
                Ok(sum
                    + self.units[id]
                        .modifiers
                        .delta(Property::IndependentDotBonus)?)
            })
    }

    /// 只快照来源侧。两种裂伤上限分别在逐层和合计后生效。
    fn dot_base(
        element: Element,
        source: &Stats,
        ratio: f64,
        formula: DotFormula,
    ) -> Result<DotBase, String> {
        let per_stack = |amount| {
            let amount = finite(amount, "base DOT damage per stack")?;
            if amount < 0. {
                return Err("base DOT damage per stack must be non-negative".to_owned());
            }
            Ok(amount)
        };
        if !matches!(formula, DotFormula::PerStack) && (!ratio.is_finite() || ratio < 0.) {
            return Err(if element == Element::Fire {
                "Burn ratio must be non-negative"
            } else {
                "invalid DOT ratio"
            }
            .into());
        }
        Ok(match formula {
            DotFormula::Attack => DotBase::Fixed(per_stack(source.attack * ratio)?),
            DotFormula::PerStack => DotBase::Fixed(per_stack(ratio)?),
            DotFormula::TargetHp => DotBase::MaxHp(ratio),
            DotFormula::CapPerStack { max_hp_percent } => DotBase::Capped {
                fraction: f64::from(max_hp_percent) / 100.,
                cap: per_stack(source.attack * ratio)?,
            },
            DotFormula::CapTotal { source_hp_percent } => DotBase::TotalCapped {
                fraction: ratio,
                cap: finite(
                    source.max_hp * (f64::from(source_hp_percent) / 100.),
                    "total bleed cap",
                )?,
            },
        })
    }

    pub(in crate::engine) fn capture_dot(
        &self,
        actor: UnitId,
        element: Element,
        ratio: f64,
    ) -> Result<DotSnapshot, String> {
        self.capture_status_dot(actor, element, ratio, DotFormula::Attack)
    }

    /// 成功安装时按目标独立捕获倍率。刷新只重算声明允许更新的部分，沿用旧来源面板。
    pub(in crate::engine) fn bind_status_dot(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        binding: DotBinding<'_>,
        prior: Option<DotSnapshot>,
    ) -> Result<DotSnapshot, String> {
        let DotBinding {
            element,
            formula,
            mut amount,
        } = binding;
        let mut evaluate = |expr| self.effect_value(actor, action, expr);
        if prior.is_none() {
            amount.capture(CapturePoint::DotFirstInstall, &mut evaluate)?;
        }
        let refreshed = amount.capture(CapturePoint::DotInstall, &mut evaluate)?;
        if let Some(mut snapshot) = prior {
            if let Some(ratio) = refreshed {
                let (attacker, formula) = snapshot
                    .attacker
                    .as_ref()
                    .zip(formula)
                    .ok_or("missing DOT panel on refresh")?;
                snapshot.base = Self::dot_base(element, attacker, ratio, formula)?;
            }
            return Ok(snapshot);
        }
        let value = amount.read(evaluate)?;
        if let Some(formula) = formula {
            self.capture_status_dot(actor, element, value, formula)
        } else {
            check_nonnegative(value, "invalid base DOT damage")?;
            Ok(DotSnapshot {
                source: actor,
                element,
                base: DotBase::Fixed(value),
                attacker: None,
            })
        }
    }

    fn capture_status_dot(
        &self,
        actor: UnitId,
        element: Element,
        ratio: f64,
        formula: DotFormula,
    ) -> Result<DotSnapshot, String> {
        element.validate_dot()?;
        let mut attacker = self.snapshot_attack(actor, element)?;
        if matches!(formula, DotFormula::CapTotal { .. }) {
            attacker.max_hp = self.scale(actor, Scale::MaxHp)?;
        }
        let base = Self::dot_base(element, &attacker, ratio, formula)?;
        self.dot_snapshot(actor, element, attacker, base)
    }

    /// 即时公式指定伤害分类与元素，和元素击破能否附加周期状态分别判定。
    pub(in crate::engine) fn formula_dot(
        &self,
        actor: UnitId,
        element: Element,
        scale: Scale,
        ratio: f64,
        flat: f64,
    ) -> Result<DotSnapshot, String> {
        let attacker = match self.modifier_snapshot.as_deref() {
            Some((e, stats)) if *e == element => stats.clone(),
            _ => self.snapshot_attack(actor, element)?,
        };
        let value = match scale {
            Scale::Attack => attacker.attack,
            _ => self.scale(actor, scale)?,
        };
        let amount = value * ratio + flat;
        let base = Self::dot_base(element, &attacker, amount, DotFormula::PerStack)?;
        self.dot_snapshot(actor, element, attacker, base)
    }

    fn dot_snapshot(
        &self,
        actor: UnitId,
        element: Element,
        mut attacker: Stats,
        base: DotBase,
    ) -> Result<DotSnapshot, String> {
        attacker.damage_bonus += self.units[actor]
            .modifiers
            .delta(Property::DotDamageBonus)?;
        attacker.crit_damage = 0.;
        Ok(DotSnapshot {
            source: actor,
            element,
            base,
            attacker: Some(attacker),
        })
    }

    pub(super) fn dot_vulnerability(&self, victim: UnitId) -> Result<f64, String> {
        let book = &self.units[victim].modifiers;
        let mut bonus = book.delta(Property::DotVulnerability)?;
        for mark in &book.instances {
            for &(property, ratio) in &mark.values {
                if let Property::DotVulnerabilityPerDebuff { cap } = property {
                    let count = self
                        .debuff_count_from(victim, Some(mark.state.source))
                        .min(usize::from(cap));
                    bonus += ratio * (count as f64) * f64::from(mark.state.stacks);
                }
            }
        }
        Ok(bonus)
    }

    fn dot_input(
        &self,
        victim: UnitId,
        dot: &DotSnapshot,
        alias: Option<AttackType>,
        attacker: &Stats,
        base: f64,
    ) -> Result<(math::DamageInput, f64), String> {
        let source = self.unit_participants(dot.source);
        let element = Some(dot.element);
        let (mut input, retention) =
            self.hit_input(Some(source), victim, base, attacker, element)?;
        let extra = self.hit_bonuses(
            source,
            victim,
            HitRuleInput {
                kind: HitKind::Attack(AttackType::Dot),
                action: None,
                alias,
                element,
                base_break_effect: 0.,
            },
        )?;
        input.damage_bonus += extra.damage;
        input.defense_ignore += extra.defense_ignore;
        input.independent_multiplier += self.team_dot_bonus(dot.source)?;
        input.damage_bonus += self.units[dot.source]
            .modifiers
            .bonus_against_dot(&self.units[victim].modifiers)?;
        input.vulnerability += self.dot_vulnerability(victim)?;
        Ok((input, retention))
    }

    /// 周期结算在 BeforeDamage 之后重读实例。即时伤害在这里发出该事件。
    pub(in crate::engine) fn stage_dot(
        &mut self,
        batch: &mut DamageBatch,
        victim: UnitId,
        id: EffectOrigin<'_>,
        dot: &DotSnapshot,
        tick: DotTick,
    ) -> Result<(), String> {
        let binding = match tick {
            DotTick::Attack(_, ref pending) => pending.binding(),
            DotTick::Instant { source, .. } | DotTick::Periodic { source, .. } => {
                HitSource::unit(source)
            }
        };
        let source = binding
            .actor()
            .unit()
            .ok_or("DOT hit requires a unit source")?;
        let panel = self.unit_participants(dot.source);
        let interrupted = |state: &Self| {
            matches!(tick, DotTick::Attack(..))
                && state.is_linked_actor(source)
                && !state.can_act(source)
        };
        let (stacks, multiplier, burn) = match tick {
            DotTick::Periodic {
                stacks,
                multiplier,
                burn,
                ..
            } => (f64::from(stacks), multiplier, burn),
            _ => {
                let preview = if let DotTick::Attack(_, ref pending) = tick {
                    DamagePreview::Attack(AttackType::Dot, pending, batch)
                } else {
                    DamagePreview::Periodic(binding)
                };
                if !self.before_damage_roll(victim, id, preview)? || interrupted(self) {
                    return Ok(());
                }
                (1., 1., dot.element == Element::Fire)
            }
        };
        let factor = multiplier * stacks;
        let base = match dot.base {
            DotBase::Fixed(amount) => amount * factor,
            DotBase::MaxHp(fraction) => self.scale(victim, Scale::MaxHp)? * fraction * factor,
            DotBase::Capped { fraction, cap } => {
                (self.scale(victim, Scale::MaxHp)? * fraction).min(cap) * factor
            }
            DotBase::TotalCapped { fraction, cap } => {
                (self.scale(victim, Scale::MaxHp)? * fraction * stacks).min(cap) * multiplier
            }
        };
        let base = finite(base, "stacked DOT damage")?;
        // 原命中和分摊共用实际出手者的别名。引爆队友的状态时，来源仍是施加者。
        let alias = self.regarded_hit_attack_type(source, AttackType::Dot);
        let calculate = |state: &mut Self, target| {
            let Some(attacker) = &dot.attacker else {
                return Ok(base.into());
            };
            let (input, retention) = state.with_hit_weakness(victim, Some(dot.element), |s| {
                s.dot_input(target, dot, alias, attacker, base)
            })?;
            state.calculate_damage(HitContext {
                source: panel,
                victim: target,
                action: id,
                kind: HitKind::Attack(AttackType::Dot),
                direct_action: None,
                input,
                retention,
                factor: 1.,
                crit_rate: None,
            })
        };
        let mut hit = calculate(self, victim)?;
        hit.burn = burn;
        hit.nonlethal = matches!(
            tick,
            DotTick::Instant {
                nonlethal: true,
                ..
            }
        );
        // 登记命中和分摊前再次确认目标生命与联动出手者。
        if !self.before_dot_hit(binding.event(), victim, id, Some(AttackType::Dot))?
            || interrupted(self)
        {
            return Ok(());
        }
        // 最后的命中预览仍可撤销原件。确认后再登记自然扣次，命中回调中新挂的实例不继承。
        if let DotTick::Periodic {
            reference,
            applied,
            natural,
            ..
        } = tick
        {
            let Some((active, ..)) = reference.active_dot(self, applied) else {
                return Ok(());
            };
            if natural {
                active.ticked = true;
            }
        }
        self.with_damage_context(
            state::DamageContext::new(Some(dot.element), AttackType::Dot),
            |state| {
                // 分组标记按本次持续伤害的类别和别名登记，随后随原命中一起确认。
                let origin = match tick {
                    DotTick::Attack(target, pending) => {
                        let ty = state.classify_hit(source.into(), AttackType::Dot);
                        state.direct_origin(pending, target, ty)
                    }
                    _ => DamageOrigin::independent(state, binding, super::IndependentDamage::Plain),
                };
                let plan = state.plan_hit(victim, hit, origin);
                state.split_hit(batch, id, plan, |state, target, _| {
                    Ok(calculate(state, target)?.amount)
                })
            },
        )
    }

    /// 将状态持有者设为事件目标，分派结束后恢复外层攻击的目标上下文。
    pub(in crate::engine) fn before_periodic_damage(
        &mut self,
        event: BattleEvent,
        source: UnitId,
        victim: UnitId,
        key: ModifierId,
    ) -> Result<(), String> {
        let target = Some(victim);
        let action = self.modifier_index[key].name.into();
        self.with_target_context(
            state::TargetContext {
                target,
                frame: None,
            },
            |state| {
                state.dispatch_unit_change(event, source, victim, Some(action), EventResult::None)
            },
        )
    }

    /// 在第一次回调前固定两类状态的实例，按序列号复查驱散和重挂。
    pub(in crate::engine) fn resolve_dots(
        &mut self,
        victim: UnitId,
        trigger: DotTrigger<'_>,
    ) -> Result<(), String> {
        let life = self.damage_life(victim);
        let natural = matches!(trigger, DotTrigger::TurnStart);
        let (ratio, filter, applied) = match trigger {
            DotTrigger::Detonate(ratio, element) => (ratio, element, None),
            DotTrigger::LifetimeStep(reference) => (1., None, Some(reference)),
            _ => (1., None, None),
        };
        let periodic = natural || applied.is_some();
        let mut scheduled = Vec::new();
        let mut breaks = Vec::new();
        let candidates = match applied {
            Some(reference) => {
                let Some(m) = reference.get(self) else {
                    return Ok(());
                };
                std::slice::from_ref(m)
            }
            None => self.units[victim].modifiers.instances.as_slice(),
        };
        for m in candidates {
            if !filter.map_or_else(|| m.dot_element().is_some(), |e| m.matches_dot(e)) {
                continue;
            }
            if let Some(dot) = state::DotRef::on_unit(victim, m) {
                scheduled.push((m.state.id, dot));
            } else if !periodic {
                breaks.extend(state::BreakRef::on_unit(victim, m));
            }
        }
        // 先确定子集，再沿用技能、击破的结算顺序。全部入选时保留随机流。
        if let DotTrigger::Random(actor, action, count) = trigger {
            let total = scheduled.len() + breaks.len();
            if count == 0 {
                return Ok(());
            }
            if (count as usize) < total {
                let mut indices: Vec<_> = (0..total).collect();
                let mut selected = vec![false; total];
                for _ in 0..count {
                    let max = u32::try_from(indices.len() - 1).map_err(|_| "too many DOTs")?;
                    let index = self.draw_effect_integer(actor, action, 0, max)?;
                    selected[indices.swap_remove(index as usize)] = true;
                }
                let mut flags = selected.into_iter();
                scheduled.retain(|_| flags.next() == Some(true));
                breaks.retain(|_| flags.next() == Some(true));
            }
        }
        for (key, reference) in scheduled {
            let id = self.modifier_index[key].name;
            if !life.is_current(self) {
                return Ok(());
            }
            for event in [BattleEvent::BeforeDotDamage, BattleEvent::BeforeBurnDamage] {
                if event == BattleEvent::BeforeDotDamage && !periodic {
                    continue;
                }
                let Some((dot, _, burn)) = reference.active_dot(self, applied) else {
                    break;
                };
                if event == BattleEvent::BeforeBurnDamage && !burn {
                    break;
                }
                let source = dot.snapshot.source;
                self.before_periodic_damage(event, source, victim, key)?;
                if !life.is_current(self) {
                    return Ok(());
                }
            }
            let Some((dot, _, _)) = reference.active_dot(self, applied) else {
                continue;
            };
            let source = dot.snapshot.source;
            let source = self.unit_participants(source);
            let mut batch = self.damage_batch(&[victim]);
            if !self.before_damage_roll(
                victim,
                id.into(),
                DamagePreview::Periodic(HitSource::unit(source)),
            )? {
                return Ok(());
            }
            // 回调可给同一实例叠层或换成新实例，按原快照的最新层数结算。
            let Some((dot, stacks, burn)) = reference.active_dot(self, applied) else {
                continue;
            };
            let dot = dot.snapshot.clone();
            let tick = DotTick::Periodic {
                source,
                reference,
                applied,
                natural,
                stacks,
                multiplier: ratio,
                burn,
            };
            self.stage_dot(&mut batch, victim, id.into(), &dot, tick)?;
            self.finish_damage_batch(id.into(), batch)?;
        }
        if !breaks.is_empty() && life.is_current(self) {
            self.resolve_break_ticks(victim, breaks, Some(ratio))?;
        }
        Ok(())
    }
}
