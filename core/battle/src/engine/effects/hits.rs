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
            let (mut input, retention) =
                state.hit_input(None, victim, amount, &attacker, state.damage_element)?;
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
            if linked && !self.can_act(actor) {
                break;
            }
            if !self.units[victim.index()].alive() {
                continue;
            }
            if !ADDITIONAL {
                if !self.before_being_attacked(actor.into(), victim, action)? {
                    continue;
                }
                if linked && !self.can_act(actor) {
                    break;
                }
                if guard == Some(victim) {
                    self.offer_attack_guard(actor, action, victim)?;
                }
            }
            if !self.before_damage_roll(
                actor,
                victim,
                action,
                Some(self.hit_attack_type(actor)),
                ADDITIONAL,
            )? {
                continue;
            }
            if linked && !self.can_act(actor) {
                break;
            }
            if !ADDITIONAL {
                self.record_attack_recipient(actor, victim, target);
            }
            let amount = self.base_at_hit(actor, base)?;
            if amount < 0. {
                return Err("invalid formula damage".into());
            }
            let mut hit = DamageResult::plain(compute(self, victim, amount)?);
            self.split_hit(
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
                self.direct_hit(&mut batch, actor.into(), victim, action, hit)?;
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
        let victims: Targets = hits
            .iter()
            .copied()
            .filter(|i| self.units[i.index()].ally != side)
            .collect();
        for (index, victim) in victims.enumerate() {
            if self.units[victim.index()].alive() {
                let frame = self.target_scope(self.bound_target, index + 1);
                self.with_target_scope(victim, frame, |state| {
                    state.elation_hit_at(
                        source,
                        action,
                        element,
                        amount,
                        sequence,
                        Target::ContextTarget,
                    )
                })?;
            }
        }
        Ok(())
    }

    /// 固定本段使用的笑点或好活当赏，面板及目标防御仍在命中时读取。
    pub(super) fn elation_hit_at(
        &mut self,
        source: combat::DamageSource,
        action: crate::engine::EffectOrigin<'_>,
        element: Element,
        (ratio, points): (f64, f64),
        sequence: DamageSequence,
        target: Target,
    ) -> Result<(), String> {
        let moment = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing elation base")?;
        let base = finite(
            moment.hit_base(
                ratio,
                self.elation_multiplier(source.panel, points),
                self.extra_moment_multiplier(source.actor, sequence),
                self.total(source.panel, Attribute::Elation)?,
            ),
            "elation damage",
        )?;
        self.with_damage_element(
            source.actor,
            action,
            DamageElement::Fixed { element },
            AttackType::Elation,
            |state| state.damage_hits(source, action, base, sequence, true, target),
        )
    }

    pub(super) fn damage_coefficients(
        &self,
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

    /// 同一段的全部目标共用一次元素抽取，出错也恢复原攻击类别。
    pub(super) fn with_damage_element(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        element: DamageElement,
        attack_type: AttackType,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let element = match element {
            DamageElement::Fixed { element } => element,
            DamageElement::Unit { target } => {
                self.profile_element(self.expression_target(actor, target)?)?
            }
            DamageElement::RandomAll => self.draw_damage_element(actor, action)?,
        };
        trace!(
            self,
            &format!("damage_element_{}", element.name()),
            actor,
            self.context_target,
            Some(action.label()),
            None,
            None,
        );
        let saved = self.damage_element.replace(element);
        let saved_attack_type = self.damage_attack_type.replace(attack_type);

        let result = run(self);
        self.damage_element = saved;
        self.damage_attack_type = saved_attack_type;
        result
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
