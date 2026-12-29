//! 技能持续伤害和提前结算共用来源快照及目标实时面板。
use super::DamageBatch;
use crate::engine::*;
use crate::modifiers::{DotBase, DotSnapshot};

/// 单次结算的倍率和灼烧标记。伤害属性保留在持续伤害快照中。
struct DotTick {
    stacks: u32,
    multiplier: f64,
    burn: bool,
    // 主动持续伤害在所有命中前回调通过后登记攻击目标。
    attack_target: Option<Target>,
}

impl DotTick {
    fn instant(dot: &DotSnapshot, attack_target: Option<Target>) -> Self {
        Self {
            stacks: 1,
            multiplier: 1.,
            burn: dot.element == Element::Fire,
            attack_target,
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同阵营的独立增幅在每笔伤害时读取，覆盖光环生效前已经施加的状态。
    pub(super) fn team_dot_bonus(&self, actor: UnitId) -> Result<f64, String> {
        self.field
            .side(self.units[actor.index()].ally)
            .iter()
            .map(|id| &self.units[id.index()])
            .filter(|unit| unit.alive())
            .try_fold(0., |sum, unit| {
                Ok(sum + unit.modifiers.delta(Property::IndependentDotBonus)?)
            })
    }

    /// 只快照来源侧。两种裂伤上限分别在逐层和合计后生效。
    pub(in crate::engine) fn dot_base(
        element: Element,
        source: &Stats,
        ratio: f64,
        property: Property,
    ) -> Result<DotBase, String> {
        if matches!(property, Property::FormulaDot(_)) {
            let amount = finite(ratio, "base DOT damage per stack")?;
            if amount < 0. {
                return Err("base DOT damage per stack must be non-negative".into());
            }
            return Ok(DotBase::Fixed(amount));
        }
        if !ratio.is_finite() || ratio < 0. {
            return Err(if element == Element::Fire {
                "Burn ratio must be non-negative"
            } else {
                "invalid DOT ratio"
            }
            .into());
        }
        if property == Property::MaxHpBleed {
            return Ok(DotBase::MaxHp(ratio));
        }
        if let Property::TotalCappedBleed { source_hp_percent } = property {
            return Ok(DotBase::TotalCapped {
                fraction: ratio,
                cap: finite(
                    source.max_hp * (f64::from(source_hp_percent) / 100.),
                    "total bleed cap",
                )?,
            });
        }
        let base_per_stack = finite(source.attack * ratio, "base DOT damage per stack")?;
        if base_per_stack < 0. {
            return Err("base DOT damage per stack must be non-negative".into());
        }
        Ok(match property {
            Property::CappedBleed { max_hp_percent } => DotBase::Capped {
                fraction: f64::from(max_hp_percent) / 100.,
                cap: base_per_stack,
            },
            _ => DotBase::Fixed(base_per_stack),
        })
    }

    pub(in crate::engine) fn capture_dot(
        &self,
        actor: UnitId,
        element: Element,
        ratio: f64,
    ) -> Result<DotSnapshot, String> {
        self.capture_status_dot(actor, element, ratio, Property::Dot(element))
    }

    pub(in crate::engine) fn capture_status_dot(
        &self,
        actor: UnitId,
        element: Element,
        ratio: f64,
        property: Property,
    ) -> Result<DotSnapshot, String> {
        element.validate_dot()?;
        let mut attacker = self.snapshot_attack(actor, element)?;
        if matches!(property, Property::TotalCappedBleed { .. }) {
            attacker.max_hp = self.scale(actor, Scale::MaxHp)?;
        }
        let base = Self::dot_base(element, &attacker, ratio, property)?;
        attacker.damage_bonus += self.units[actor.index()]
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
        let book = &self.units[victim.index()].modifiers;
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
        let (mut input, retention) = self.hit_input(
            Some(dot.source.into()),
            victim,
            base,
            attacker,
            Some(dot.element),
        )?;
        let extra = self.hit_bonuses(
            dot.source.into(),
            victim,
            super::hit::HitRuleInput {
                kind: HitKind::Attack(AttackType::Dot),
                action: None,
                alias,
                element: Some(dot.element),
                base_break_effect: 0.,
            },
        )?;
        input.damage_bonus += extra.damage;
        input.defense_ignore += extra.defense_ignore;
        input.independent_multiplier += self.team_dot_bonus(dot.source)?;
        input.damage_bonus += self.units[dot.source.index()]
            .modifiers
            .bonus_against_dot(&self.units[victim.index()].modifiers)?;
        input.vulnerability += self.dot_vulnerability(victim)?;
        Ok((input, retention))
    }

    pub(in crate::engine) fn instant_dot(
        &mut self,
        batch: &mut DamageBatch,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        dot: &DotSnapshot,
        attack_target: Option<Target>,
    ) -> Result<(), String> {
        self.stage_instant_dot(batch, dot.source, victim, action, dot, attack_target)
    }

    /// 面板和玩法倍率取快照来源，扣血、事件和击杀归属取实际命中来源。
    pub(in crate::engine) fn instant_dot_from(
        &mut self,
        source: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        dot: &DotSnapshot,
    ) -> Result<(), String> {
        let mut batch = self.damage_batch(&[victim]);
        self.stage_instant_dot(&mut batch, source, victim, action, dot, None)?;
        self.finish_damage_batch(action, batch)
    }

    /// 主动持续伤害按联动出手的原实例复查行动权限，状态跳伤和引爆沿用来源快照。
    fn linked_dot_interrupted(&self, source: UnitId, attack_target: Option<Target>) -> bool {
        attack_target.is_some() && self.is_linked_actor(source) && !self.can_act(source)
    }

    fn stage_instant_dot(
        &mut self,
        batch: &mut DamageBatch,
        source: UnitId,
        victim: UnitId,
        id: crate::engine::EffectOrigin<'_>,
        dot: &DotSnapshot,
        attack_target: Option<Target>,
    ) -> Result<(), String> {
        if !self.before_damage_event(
            source,
            victim,
            id,
            Some(AttackType::Dot),
            false,
            attack_target.is_some(),
        )? || self.linked_dot_interrupted(source, attack_target)
        {
            return Ok(());
        }
        self.stage_dot(
            batch,
            source,
            victim,
            id,
            dot,
            DotTick::instant(dot, attack_target),
        )
    }

    /// 调用方已派发 BeforeDamage，并取得回调结束后生效的层数和快照。
    fn stage_dot(
        &mut self,
        batch: &mut DamageBatch,
        source: UnitId,
        victim: UnitId,
        id: crate::engine::EffectOrigin<'_>,
        dot: &DotSnapshot,
        tick: DotTick,
    ) -> Result<(), String> {
        let stacks = f64::from(tick.stacks);
        let factor = tick.multiplier * stacks;
        let base = match dot.base {
            DotBase::Fixed(amount) => amount * factor,
            DotBase::MaxHp(fraction) => self.scale(victim, Scale::MaxHp)? * fraction * factor,
            DotBase::Capped { fraction, cap } => {
                (self.scale(victim, Scale::MaxHp)? * fraction).min(cap) * factor
            }
            DotBase::TotalCapped { fraction, cap } => {
                (self.scale(victim, Scale::MaxHp)? * fraction * stacks).min(cap) * tick.multiplier
            }
        };
        let base = finite(base, "stacked DOT damage")?;
        // 原命中和分摊共用实际出手者的别名。引爆队友的状态时，来源仍是施加者。
        let alias = self.regarded_hit_attack_type(source, AttackType::Dot);
        let calculate = |state: &mut Self, target| {
            let Some(attacker) = &dot.attacker else {
                return Ok(DamageResult::plain(base));
            };
            let (input, retention) = state.with_hit_weakness(victim, Some(dot.element), |s| {
                s.dot_input(target, dot, alias, attacker, base)
            })?;
            state.calculate_damage(HitContext {
                source: dot.source.into(),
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
        hit.burn = tick.burn;
        // 登记命中和分摊前再次确认目标生命与联动出手者。
        if !self.before_dot_hit(source.into(), victim, id, Some(AttackType::Dot))?
            || self.linked_dot_interrupted(source, tick.attack_target)
        {
            return Ok(());
        }
        self.with_damage_context(
            state::DamageContext::new(Some(dot.element), AttackType::Dot),
            |state| {
                // 分组标记按本次持续伤害的类别和别名登记，随后随原命中一起确认。
                let origin = tick
                    .attack_target
                    .map_or(super::DamageOrigin::Direct, |target| {
                        super::DamageOrigin::Attack(
                            state.record_attack_recipient(source, victim, target),
                        )
                    });
                state.split_hit::<false>(
                    batch,
                    source,
                    victim,
                    id,
                    &mut hit,
                    |state, target, _| Ok(calculate(state, target)?.amount),
                )?;
                state.stage_hit(batch, source.into(), victim, id, hit, origin)
            },
        )
    }

    /// 引爆在第一次回调前固定两类状态的实例，按序列号复查驱散和重挂。
    pub(in crate::engine) fn detonate_random(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        victim: UnitId,
        count: u32,
    ) -> Result<(), String> {
        self.resolve_dot_selection(victim, Some((1., None)), Some((actor, action, count)))
    }

    pub(in crate::engine) fn resolve_dots(
        &mut self,
        victim: UnitId,
        detonation: Option<(f64, Option<Element>)>,
    ) -> Result<(), String> {
        self.resolve_dot_selection(victim, detonation, None)
    }

    /// 将状态持有者设为事件目标，分派结束后恢复外层攻击的目标上下文。
    pub(in crate::engine) fn before_periodic_damage(
        &mut self,
        event: BattleEvent,
        source: UnitId,
        victim: UnitId,
        key: ModifierId,
    ) -> Result<(), String> {
        self.with_target_context(
            state::TargetContext {
                target: Some(victim),
                frame: None,
            },
            |state| {
                state.dispatch_event(
                    event,
                    Some(victim.into()),
                    Some(state.modifier_index[key].name.into()),
                    None,
                    EventContext {
                        source: Some(source.into()),
                        target: Some(victim),
                        change: EventResult::None,
                    },
                )
            },
        )
    }

    fn resolve_dot_selection(
        &mut self,
        victim: UnitId,
        detonation: Option<(f64, Option<Element>)>,
        sample: Option<(UnitId, crate::engine::EffectOrigin<'_>, u32)>,
    ) -> Result<(), String> {
        let life = self.damage_life(victim);
        let (ratio, filter) = detonation.unwrap_or((1., None));
        let mut scheduled = Vec::new();
        let mut breaks = Vec::new();
        for m in &self.units[victim.index()].modifiers.instances {
            if !filter.map_or_else(|| m.dot_element().is_some(), |e| m.matches_dot(e)) {
                continue;
            }
            if let Some(dot) = &m.dot {
                scheduled.push((m.state.id, dot.serial));
            } else if let (Some(_), Some(tick)) = (detonation, &m.break_tick) {
                breaks.push(tick.serial);
            }
        }
        // 先确定子集，再沿用技能、击破的结算顺序。全部入选时保留随机流。
        if let Some((actor, action, count)) = sample {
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
        for (key, serial) in scheduled {
            let id = self.modifier_index[key].name;
            if !life.is_current(self) {
                return Ok(());
            }
            for event in [BattleEvent::BeforeDotDamage, BattleEvent::BeforeBurnDamage] {
                if event == BattleEvent::BeforeDotDamage && detonation.is_some() {
                    continue;
                }
                let modifiers = &self.units[victim.index()].modifiers;
                let Some((position, _, dot)) = modifiers.active_dot(serial) else {
                    break;
                };
                if event == BattleEvent::BeforeBurnDamage
                    && !modifiers.instances[position].matches_dot(Element::Fire)
                {
                    break;
                }
                let source = dot.source;
                self.before_periodic_damage(event, source, victim, key)?;
                if !life.is_current(self) {
                    return Ok(());
                }
            }
            let Some((_, _, dot)) = self.units[victim.index()].modifiers.active_dot(serial) else {
                continue;
            };
            let source = dot.source;
            let mut batch = self.damage_batch(&[victim]);
            if !self.before_damage_roll(source, victim, id.into(), Some(AttackType::Dot), false)? {
                return Ok(());
            }
            // 回调可给同一实例叠层或换成新实例。只结算原序号，按最新层数计算。
            let Some((position, stacks, dot)) =
                self.units[victim.index()].modifiers.active_dot(serial)
            else {
                continue;
            };
            let dot = dot.clone();
            if detonation.is_none() {
                if let Some(dot) = &mut self.units[victim.index()].modifiers.instances[position].dot
                {
                    dot.ticked = true;
                }
            }
            self.stage_dot(
                &mut batch,
                dot.source,
                victim,
                id.into(),
                &dot,
                DotTick {
                    stacks,
                    multiplier: ratio,
                    attack_target: None,
                    burn: self.units[victim.index()].modifiers.instances[position]
                        .matches_dot(Element::Fire),
                },
            )?;
            self.finish_damage_batch(id.into(), batch)?;
        }
        if !breaks.is_empty() && life.is_current(self) {
            self.resolve_break_ticks(victim, breaks, Some(ratio))?;
        }
        Ok(())
    }
}
