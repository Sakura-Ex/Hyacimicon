//! 动态段沿用固定效果的伤害和削韧流程。每段重新选人，每个目标只求值一次。
use super::*;
use crate::expression::Expression;

pub(super) fn validate_elemental_attack(attack_type: AttackType) -> Result<(), String> {
    if attack_type == AttackType::Elation {
        return Err("use elation_damage for a moment hit".into());
    }
    if attack_type == AttackType::Dot {
        return Err("use instant_dot or a periodic modifier for DOT damage".into());
    }
    if attack_type == AttackType::TrueDamage {
        return Err("ordinary elemental damage cannot use the true damage classification".into());
    }

    Ok(())
}

impl<F: DamageFormula> State<'_, F> {
    /// 主动真伤在受击前、标记登记和扣血时使用同一类别。省略倍率时按当前生命结算。
    pub(super) fn true_damage_attack(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        max_hp_ratio: Option<f64>,
    ) -> Result<(), String> {
        if max_hp_ratio.is_some_and(|ratio| !ratio.is_finite() || ratio < 0.) {
            return Err("invalid max HP damage ratio".into());
        }
        if !self.ensure_attack(actor, action)? {
            return Ok(());
        }
        let opened = self.begin_segment();
        let context = state::DamageContext::new(None, AttackType::TrueDamage);
        self.with_damage_context(context, |state| {
            let mut victims = state.targets(actor, action, target)?;
            state.before_attack_hits(actor, action, victims.as_mut_slice())?;
            let guard = state.guard_candidate(actor, target, victims.as_mut_slice());
            for victim in victims {
                if !state.units[victim.index()].alive() {
                    continue;
                }
                let source = state.attack_source(actor);
                if !state.before_being_attacked(source, victim, action, None)?
                    || !state.offer_guard_and_recheck(actor, victim, action, guard, None)?
                {
                    continue;
                }
                let unit = &state.units[victim.index()];
                let amount = match max_hp_ratio {
                    Some(ratio) => finite(unit.health.max_hp * ratio, "true damage")?,
                    None => unit.hp,
                };
                state
                    .record_attack_recipient(actor, victim, target)
                    .confirm(state, victim, amount);
                state.resolve_hit(source, victim, action, DamageResult::plain(amount))?;
            }
            Ok(())
        })?;
        self.end_segment(actor, action, opened)
    }

    pub(super) fn formula_hit<const ADDITIONAL: bool>(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        base: impl Into<combat::DamageBase>,
        formula: FinalFormulaType,
        can_crit: bool,
        target: Target,
    ) -> Result<(), String> {
        let base = base.into();
        if formula == FinalFormulaType::Default {
            return self.damage_hits(
                actor,
                action,
                base,
                if ADDITIONAL {
                    DamageSequence::Additional {
                        counts_as_hit: false,
                    }
                } else {
                    DamageSequence::Attack(1)
                },
                can_crit,
                target,
            );
        }
        if !base.amount.is_finite() || base.amount < 0. {
            return Err("invalid formula damage".into());
        }
        let compute = |state: &Self, victim, amount| {
            if formula == FinalFormulaType::ByBaseDamage {
                return Ok(amount);
            }
            let mut attacker = state.units[actor.index()].spec.stats.clone();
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
        let linked = self.is_linked_actor(actor);
        let segment = !ADDITIONAL && self.begin_segment();
        let mut victims = self.targets(actor, action, target)?;
        let guard = if ADDITIONAL {
            None
        } else {
            self.before_attack_hits(actor, action, victims.as_mut_slice())?;
            self.guard_candidate(actor, target, victims.as_mut_slice())
        };
        let mut batch = self.damage_batch(victims.as_mut_slice());
        for victim in victims {
            self.recheck_damage_batch(&mut batch);
            if linked && !self.can_act(actor) {
                break;
            }
            if !self.units[victim.index()].alive() {
                continue;
            }
            if !ADDITIONAL
                && !self.before_attack_damage(actor, victim, action, guard, &mut batch)?
            {
                continue;
            }
            let attack_type = self.hit_attack_type(actor);
            if !self.before_damage_roll(actor, victim, action, Some(attack_type), ADDITIONAL)? {
                continue;
            }
            if linked && !self.can_act(actor) {
                break;
            }
            let credit = (!ADDITIONAL).then(|| self.record_attack_recipient(actor, victim, target));
            let amount = self.base_at_hit(actor, base)?;
            if amount < 0. {
                return Err("invalid formula damage".into());
            }
            let mut hit = DamageResult::plain(compute(self, victim, amount)?);
            self.split_hit::<ADDITIONAL>(
                &mut batch,
                actor,
                victim,
                action,
                &mut hit,
                |state, target, _| compute(state, target, amount),
            )?;
            if ADDITIONAL {
                self.derived_hit(&mut batch, actor, victim, action, hit)?;
            } else {
                self.direct_hit(&mut batch, actor.into(), victim, action, hit, credit)?;
            }
        }
        self.finish_damage_batch(action, batch)?;
        self.end_segment(actor, action, segment)
    }
    /// 欢愉技和借用队友面板的附伤共享基础量、欢愉度和元素命中流程。
    pub(in crate::engine) fn elation_hit(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        ratio: f64,
        sequence: DamageSequence,
        target: Target,
    ) -> Result<(), String> {
        self.elation_hit_at(
            actor.into(),
            action,
            element,
            (ratio, self.elation_points(actor)),
            sequence,
            target,
        )
    }

    pub(super) fn elation_hit_by(
        &mut self,
        source: combat::DamageSource,
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        ratio: f64,
        sequence: DamageSequence,
        target: Target,
    ) -> Result<(), String> {
        let amount = (ratio, self.elation_points(source.panel));
        // 收尾附伤沿用原命中顺序。动作中的全体伤害仍按当时的敌方阵容选人。
        let recipients = match (sequence, target) {
            (DamageSequence::Additional { .. }, Target::AllEnemies) => {
                self.finished_attack_recipients(source.actor)
            }
            _ => None,
        };
        let Some(hits) = recipients else {
            return self.elation_hit_at(source, action, element, amount, sequence, target);
        };
        let side = self.units[source.actor.index()].ally;
        let mut victims: Targets = hits
            .iter()
            .copied()
            .filter(|i| self.units[i.index()].ally != side)
            .collect();
        // 首个落点可能就是分摊者。全部落点共用一个批次，统一处理退场。
        let mut batch = self.damage_batch(victims.as_mut_slice());
        self.with_damage_element(
            source.actor,
            action,
            DamageElement::Fixed { element },
            AttackType::Elation,
            |state| {
                for (index, victim) in victims.enumerate() {
                    if state.units[victim.index()].alive() {
                        let frame = state.target_scope(state.bound_target, index + 1);
                        state.with_target_scope(victim, frame, |state| {
                            let base = state.elation_base(source, amount, sequence)?;
                            state.hit_in_batch::<true>(
                                source,
                                action,
                                base.into(),
                                true,
                                &mut batch,
                            )
                        })?;
                    }
                }
                state.finish_damage_batch(action, batch)
            },
        )
    }

    fn elation_base(
        &self,
        source: combat::DamageSource,
        (ratio, points): (f64, f64),
        sequence: DamageSequence,
    ) -> Result<f64, String> {
        let moment = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing elation base")?;
        finite(
            moment.hit_base(
                ratio,
                self.elation_multiplier(source.panel, points),
                self.extra_moment_multiplier(source.actor, sequence),
                self.total(source.panel, Attribute::Elation)?,
            ),
            "elation damage",
        )
    }

    /// 固定本段使用的笑点或好活当赏，面板及目标防御仍在命中时读取。
    pub(super) fn elation_hit_at(
        &mut self,
        source: combat::DamageSource,
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        amount: (f64, f64),
        sequence: DamageSequence,
        target: Target,
    ) -> Result<(), String> {
        let base = self.elation_base(source, amount, sequence)?;
        self.with_damage_element(
            source.actor,
            action,
            DamageElement::Fixed { element },
            AttackType::Elation,
            |state| state.damage_hits(source, action, base, sequence, true, target),
        )
    }
}

impl<F: DamageFormula> operations::ValueContext<'_, '_, F> {
    pub(super) fn damage_coefficients(
        &mut self,
        actor: UnitId,
        ratio: &Expression,
        flat: &Expression,
    ) -> Result<(f64, f64), String> {
        let ratio = self.evaluate(actor, ratio)?;
        let flat = self.evaluate(actor, flat)?;
        if ratio < 0.0 || flat < 0.0 {
            return Err("negative dynamic damage coefficient".into());
        }

        Ok((ratio, flat))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同一段的全部目标共用一次元素抽取，出错也恢复原攻击类别。
    pub(super) fn with_damage_element(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        element: DamageElement,
        attack_type: AttackType,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.with_element_for(actor, actor, action, element, attack_type, run)
    }

    /// 附伤可由选中的单位出手。元素取值按出手单位解析自身，按施放者的动作槽绑定主目标。
    pub(super) fn with_element_for(
        &mut self,
        caster: UnitId,
        actor: UnitId,
        action: EffectOrigin<'_>,
        element: DamageElement,
        attack_type: AttackType,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let element = match element {
            DamageElement::Fixed { element } => element,
            DamageElement::Unit { target } => {
                let owner = self
                    .effect_values(caster, action)
                    .expression_target(actor, target)?;
                self.profile_element(owner)?
            }
            DamageElement::RandomAll => self.draw_damage_element(actor, action)?,
        };
        trace!(
            self,
            &format!("damage_element_{}", element.name()),
            actor,
            self.target_context.target,
            Some(action.label()),
            None,
            None,
        );
        self.with_damage_context(state::DamageContext::new(Some(element), attack_type), run)
    }

    /// 复用可选名单的存储，按原顺序把未选过的实例移到前缀。没有新目标时名单原样保留。
    fn prefer_unhit_target(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        seen: impl Fn(UnitId) -> bool,
    ) -> Result<Option<(UnitId, bool)>, String> {
        // 随机抽取沿用入场顺序，群体效果的阵位排序不改变同一随机种子的落点。
        let mut candidates: operations::Targets = self
            .candidates(actor, !self.units[actor.index()].ally)
            .collect();
        let pool = candidates.as_mut_slice();
        if pool.is_empty() {
            return Ok(None);
        }
        let mut fresh = 0;
        for at in 0..pool.len() {
            let target = pool[at];
            if !seen(target) {
                pool[fresh] = target;
                fresh += 1;
            }
        }
        let choices = if fresh == 0 { pool } else { &pool[..fresh] };
        self.draw_target(actor, action, choices, rng::TargetDraw::UniformEnemy)
            .map(|target| Some((target, fresh == 0)))
    }

    /// 固定首段检查动作绑定。随机段从当时的可选敌人中抽一次，整段共享落点。
    pub(super) fn bounce(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hits: u8,
        selection: BounceSelection,
        repeat_factor: f64,
        effects: &[Effect],
    ) -> Result<(), String> {
        if hits == 0 || !(0.0..=1.0).contains(&repeat_factor) {
            return Err("bounce requires positive hits and repeat_factor in [0, 1]".into());
        }
        // 常见小队在栈上按实例记数。只有本轮选中第七个不同实例时才分配完整表。
        let mut small: [(UnitId, u8); 6] = [(actor, 0); 6];
        let mut used = 0;
        let mut large = Vec::new();
        let mut cycle = Vec::new();
        // 绑定起手时冻结原主目标与格号，换人后仍供直接表达式计算距离。
        let mut frame = self.target_scope(self.bound_target, 1);
        let linked = self.is_linked_actor(actor);
        for index in 1..=hits {
            if linked && !self.can_act(actor) {
                break;
            }
            let counts = if large.is_empty() {
                &mut small[..used]
            } else {
                large.as_mut_slice()
            };
            let selected = match selection {
                BounceSelection::Random => {
                    self.random_enemy(actor, action, Target::EnemyRandomUniform)?
                }
                BounceSelection::RandomCycle => {
                    let Some((target, reset)) =
                        self.prefer_unhit_target(actor, action, |i| cycle.contains(&i))?
                    else {
                        break;
                    };
                    if reset {
                        cycle.clear();
                    }
                    cycle.push(target);
                    Some(target)
                }
                _ if index == 1 => self
                    .bound_target
                    .filter(|&i| self.is_primary_enemy(actor, i)),
                BounceSelection::PreferUnhit => self
                    .prefer_unhit_target(actor, action, |i| counts.iter().any(|&(j, _)| j == i))?
                    .map(|(target, _)| target),
                BounceSelection::BoundFirst => {
                    self.random_enemy(actor, action, Target::EnemyRandomUniform)?
                }
            };
            let Some(victim) = selected else { break };
            let anchor = self.units[victim.index()].position;
            frame.from_primary = index == 1
                && matches!(
                    selection,
                    BounceSelection::BoundFirst | BounceSelection::PreferUnhit
                );
            if matches!(
                selection,
                BounceSelection::Random | BounceSelection::RandomCycle
            ) {
                frame.primary = Some(victim);
                frame.anchor = anchor;
            }
            let previous_hits = if let Some((_, n)) = counts.iter_mut().find(|(i, _)| *i == victim)
            {
                *n += 1;
                *n - 1
            } else {
                if used < small.len() {
                    small[used] = (victim, 1);
                    used += 1;
                } else {
                    if large.is_empty() {
                        large.reserve(usize::from(hits).min(small.len() * 2));
                        large.extend(small);
                    }
                    large.push((victim, 1));
                }
                0
            };
            frame.bounce = Some(state::BounceFrame {
                landing: victim,
                anchor,
                index,
                previous_hits,
                repeat_factor: repeat_factor.powi(i32::from(previous_hits)),
            });
            if index == 1 && !self.ensure_attack(actor, action)? {
                break;
            }
            let segment = self.begin_segment();
            self.with_target_scope(victim, frame, |state| {
                state.apply_effects(actor, action, effects)
            })?;
            self.end_segment_at(actor, action, segment, Some(victim))?;
        }
        Ok(())
    }

    pub(super) fn hit_targets<const DAMAGE: bool>(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        hit_index: usize,
        run: impl Fn(&mut Self, &mut combat::DamageBatch) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut victims = self.targets(actor, action, target)?;
        // 命中前监听可重选后续效果的目标。本段的主目标与受击名单一起固定。
        let primary = self.bound_target;
        let saved = self.attack.guard_candidate;
        let mut batch = if DAMAGE {
            self.before_attack_hits(actor, action, victims.as_mut_slice())?;
            self.attack.guard_candidate =
                self.guard_candidate(actor, target, victims.as_mut_slice());
            self.damage_batch(victims.as_mut_slice())
        } else {
            combat::DamageBatch::default()
        };
        let result = self.for_each_active(actor, victims.enumerate(), |state, (index, victim)| {
            state.recheck_damage_batch(&mut batch);
            if state.units[victim.index()].alive() {
                state.with_hit_context(target, primary, victim, index + 1, hit_index, |state| {
                    run(state, &mut batch)
                })?;
            }
            Ok(())
        });
        self.attack.guard_candidate = saved;
        result?;
        self.finish_damage_batch(action, batch)
    }
}
