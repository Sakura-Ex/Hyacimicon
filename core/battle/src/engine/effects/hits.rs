//! 动态段沿用固定效果的伤害和削韧流程。每段重新选人，每个目标只求值一次。
use super::*;
use crate::expression::Expression;

pub(super) enum ElationHit {
    Attack(f64),
    Additional {
        ratio: f64,
        points: f64,
    },
    /// 指定面板的收尾附伤。全体目标优先沿用刚结束的攻击名单。
    LinkedAdditional(f64),
}

impl ElationHit {
    pub(super) fn by_source(ratio: f64, additional: bool) -> Self {
        if additional {
            Self::LinkedAdditional(ratio)
        } else {
            Self::Attack(ratio)
        }
    }
}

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
    pub(super) fn instant_dot_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        snapshot: crate::modifiers::DotSnapshot,
        nonlethal: bool,
        target: Target,
    ) -> Result<(), String> {
        let source = self.unit_participants(actor);
        let mut victims = self.impact_targets(actor, action, target)?;
        let mut batch = self.damage_batch(victims.as_mut_slice());
        let primary = self.bound_target();
        let count = victims.selection_count();
        self.for_each_active(actor, victims.enumerate(), |state, (index, victim)| {
            if state.can_hit(victim) {
                if state.captures_outcome(crate::model::OutcomeKind::Damage) {
                    let frame = state.damage_target_frame(target, primary, index, count, 1);
                    batch.begin_direct(state.unit_life(victim), frame);
                }
                state.stage_dot(
                    &mut batch,
                    victim,
                    action,
                    &snapshot,
                    combat::DotTick::Instant { source, nonlethal },
                )?;
            }
            Ok(())
        })?;
        self.finish_damage_batch(action, batch)
    }

    /// 主动真伤在受击前、标记登记和扣血时使用同一类别。省略倍率时按当前生命结算。
    pub(super) fn true_damage_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        max_hp_ratio: Option<f64>,
    ) -> Result<(), String> {
        if max_hp_ratio.is_some_and(|ratio| !ratio.is_finite() || ratio < 0.) {
            return Err("invalid max HP damage ratio".into());
        }
        let source = self.unit_participants(actor);
        if !self.begin_effect_attack(actor, action)? || !source.available(self) {
            return Ok(());
        }
        let segment = self.begin_segment(action);
        let context = state::DamageContext::new(None, AttackType::TrueDamage);
        self.with_damage_context(context, |state| {
            let mut victims = state.impact_targets(actor, action, target)?;
            state.before_attack_hits(actor, action, victims.as_mut_slice())?;
            let guard = state.guard_candidate(actor, target, victims.as_mut_slice());
            for victim in victims {
                if !state.can_hit(victim) {
                    continue;
                }
                let Some(pending) = state.reserve_attack_hit(
                    source,
                    victim,
                    action,
                    guard,
                    &mut combat::DamageBatch::default(),
                )?
                else {
                    continue;
                };
                let unit = &state.units[victim];
                let amount = match max_hp_ratio {
                    Some(ratio) => finite(unit.health.max_hp * ratio, "true damage")?,
                    None => unit.hp,
                };
                state.resolve_direct_hit(pending, target, action, amount)?;
            }
            Ok(())
        })?;
        self.end_segment(segment, None)
    }

    /// 全体选人沿用原直接攻击的资格判定。分母与总倍率都在首个落点回调前确定。
    pub(super) fn split_elation(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        element: Element,
        total: impl FnOnce(&mut Self) -> Result<f64, String>,
    ) -> Result<(), String> {
        if !self.begin_effect_attack(actor, action)? {
            return Ok(());
        }
        let target = Target::AllEnemies;
        if let Some(count) = self
            .impact_targets(actor, action, target)?
            .selection_count()
        {
            let hit = ElationHit::Attack(total(self)? / count.get() as f64);
            self.elation_hit(self.unit_participants(actor), action, element, hit, target)?;
        }
        Ok(())
    }

    /// 欢愉技和借用队友面板的附伤共享基础量、欢愉度和元素命中流程。
    /// 本段固定笑点或好活当赏。直接攻击共用一次基础值，收尾附伤逐人读取面板。
    pub(super) fn elation_hit(
        &mut self,
        source: Participants,
        action: EffectOrigin<'_>,
        element: Element,
        hit: ElationHit,
        target: Target,
    ) -> Result<(), String> {
        self.with_damage_source(source, |state| {
            state.resolve_elation_hit(source, action, element, hit, target)
        })
    }

    fn resolve_elation_hit(
        &mut self,
        source: Participants,
        action: EffectOrigin<'_>,
        element: Element,
        hit: ElationHit,
        target: Target,
    ) -> Result<(), String> {
        let direct = matches!(hit, ElationHit::Attack(_));
        let (ratio, points) = match hit {
            ElationHit::Attack(ratio) | ElationHit::LinkedAdditional(ratio) => {
                (ratio, self.elation_points(source.panel()))
            }
            ElationHit::Additional { ratio, points } => (ratio, points),
        };
        let roll = DamageRoll::Normal { can_crit: true };
        let recipients = match (hit, target) {
            (ElationHit::LinkedAdditional(_), Target::AllEnemies) => {
                self.finished_attack_recipients(source.actor())
            }
            _ => None,
        };
        let Some(hits) = recipients else {
            let base = self.elation_base(source, ratio, points, direct)?;
            let sequence = if direct {
                DamageSequence::Attack(target, 1)
            } else {
                DamageSequence::Additional {
                    target,
                    counts_as_hit: false,
                }
            };
            return self.with_damage_element(
                source.actor(),
                action,
                element,
                AttackType::Elation,
                |state| state.damage_hits(source, action, base, roll, sequence),
            );
        };
        let side = self.units[source.actor()].ally;
        let mut victims: Targets = hits
            .iter()
            .copied()
            .filter(|i| self.units[*i].ally != side)
            .collect();
        // 首个落点可能就是分摊者。全部落点共用一个批次，统一处理退场。
        let mut batch = self.damage_batch(victims.as_mut_slice());
        self.with_damage_element(
            source.actor(),
            action,
            element,
            AttackType::Elation,
            |state| {
                for (index, victim) in victims.enumerate() {
                    if !source.available(state) {
                        break;
                    }
                    if state.can_hit(victim) {
                        let frame = state.target_scope(state.bound_target(), index + 1);
                        state.with_target_scope(victim, frame, |state| {
                            let base = state.elation_base(source, ratio, points, false)?;
                            state.damage_hits(
                                source,
                                action,
                                base,
                                roll,
                                DamageSequence::LinkedAdditional(&mut batch),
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
        source: Participants,
        ratio: f64,
        points: f64,
        direct: bool,
    ) -> Result<f64, String> {
        let moment = self
            .rules()
            .aha_moment
            .as_ref()
            .ok_or("missing elation base")?;
        finite(
            moment.hit_base(
                ratio,
                self.elation_multiplier(source.panel(), points),
                self.extra_moment_multiplier(source.actor(), direct),
                self.total(source.panel(), Attribute::Elation)?,
            ),
            "elation damage",
        )
    }
}

impl<F: DamageFormula> operations::ValueContext<'_, '_, F> {
    pub(in crate::engine) fn damage_coefficients(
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
    /// 借面板时先检查在场资格。攻击开始回调可能移除已绑定实例，
    /// 所以在求值和消耗随机数前复查，保留已绑定的出手者和面板。
    pub(super) fn damage_source(
        &mut self,
        caster: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<Option<Participants>, String> {
        let direct = effect.semantics().direct_attack_target().is_some();
        if direct && !self.attack_source_current() {
            return Ok(None);
        }
        let Some(source) = self.bind_participants(caster, action, effect)? else {
            return Ok(None);
        };
        if direct && (!self.begin_effect_attack(caster, action)? || !source.available(self)) {
            return Ok(None);
        }
        Ok(Some(source))
    }

    /// 元素取值按出手单位解析自身，按施放者的动作槽绑定主目标。
    pub(in crate::engine) fn resolve_hit_element(
        &mut self,
        source: Participants,
        action: EffectOrigin<'_>,
        element: DamageElement,
    ) -> Result<Element, String> {
        match element {
            DamageElement::Fixed { element } => Ok(element),
            DamageElement::Unit { target } => {
                let unit = self
                    .effect_values(source.caster, action)
                    .expression_target(source.actor(), target)?;
                self.profile_element(unit)
            }
            DamageElement::RandomAll => self.draw_damage_element(source.actor(), action),
        }
    }

    /// 同一段共用已确定的元素，出错也恢复原攻击类别。
    pub(in crate::engine) fn with_damage_element(
        &mut self,
        _actor: UnitId,
        _action: EffectOrigin<'_>,
        element: Element,
        attack_type: AttackType,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        trace!(
            self,
            &format!("damage_element_{}", element.name()),
            _actor,
            self.target_context().target,
            _action.label()
        );
        self.with_damage_context(state::DamageContext::new(Some(element), attack_type), run)
    }

    /// 固定首段检查动作绑定。随机段从当时的可选敌人中抽一次，整段共享落点。
    pub(super) fn bounce(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        hits: u8,
        selection: BounceSelection,
        repeat_factor: f64,
        effects: &[Effect],
    ) -> Result<(), String> {
        if hits == 0 || !(0.0..=1.0).contains(&repeat_factor) {
            return Err("bounce requires positive hits and repeat_factor in [0, 1]".into());
        }
        let mut targets = BounceTargets::new(selection, self.target_scope(self.bound_target(), 1));
        for index in 1..=hits {
            if !self.attack_source_current() || !self.can_resume_effects(actor) {
                break;
            }
            let Some(occurrence) = targets.next(self, actor, action, index, repeat_factor)? else {
                break;
            };
            if index == 1 && !self.begin_effect_attack(actor, action)? {
                break;
            }
            let segment = self.begin_segment(action);
            occurrence.apply(self, |state| state.apply_effects(actor, action, effects))?;
            self.end_segment(segment, Some(occurrence.target))?;
        }
        Ok(())
    }

    pub(super) fn hit_targets<const DAMAGE: bool>(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        hit_index: usize,
        run: impl Fn(&mut Self, &mut combat::DamageBatch) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut victims = self.impact_targets(actor, action, target)?;
        // 命中前监听可重选后续效果的目标。本段的主目标与受击名单一起固定。
        let primary = self.bound_target();
        let count = victims.selection_count();
        let saved = self.attack.guard_candidate();
        let mut batch = if DAMAGE {
            self.before_attack_hits(actor, action, victims.as_mut_slice())?;
            let candidate = self.guard_candidate(actor, target, victims.as_mut_slice());
            self.attack.replace_guard_candidate(candidate);
            self.damage_batch(victims.as_mut_slice())
        } else {
            combat::DamageBatch::default()
        };
        let result = self.for_each_active(actor, victims.enumerate(), |state, (index, victim)| {
            state.recheck_damage_batch(&mut batch);
            if state.can_hit(victim) {
                let mut frame = state.selected_frame(target, primary, index + 1);
                // ContextTarget 沿用外层选人的序号与分母。独立选人按本段名单计算。
                frame.selection_count = frame.selection_count.or(count);
                frame.hit_index = Some(hit_index);
                state.with_target_scope(victim, frame, |state| run(state, &mut batch))?;
            }
            Ok(())
        });
        self.attack.replace_guard_candidate(saved);
        result?;
        self.finish_damage_batch(action, batch)
    }
}
