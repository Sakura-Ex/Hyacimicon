//! 动态段沿用固定效果的伤害和削韧流程。每段重新选人，每个目标只求值一次。
use super::*;
use crate::{entries::Entries, expression::Expression};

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
        let mut victims = self.impact_targets(actor, action, target)?;
        let mut batch = self.damage_batch(victims.as_mut_slice());
        self.for_each_active(actor, victims, |state, victim| {
            if state.can_hit(victim) {
                state.stage_dot(
                    &mut batch,
                    victim,
                    action,
                    &snapshot,
                    combat::DotTick::Instant {
                        source: actor,
                        nonlethal,
                    },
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
        if !self.ensure_attack(actor, action)? {
            return Ok(());
        }
        let opened = self.begin_segment();
        let context = state::DamageContext::new(None, AttackType::TrueDamage);
        self.with_damage_context(context, |state| {
            let mut victims = state.impact_targets(actor, action, target)?;
            state.before_attack_hits(actor, action, victims.as_mut_slice())?;
            let guard = state.guard_candidate(actor, target, victims.as_mut_slice());
            for victim in victims {
                if !state.can_hit(victim) {
                    continue;
                }
                let source = state.attack_source(actor);
                if !state.before_being_attacked(source, victim, action, None)?
                    || !state.offer_guard_and_recheck(actor, victim, action, guard, None)?
                {
                    continue;
                }
                let unit = &state.units[victim];
                let amount = match max_hp_ratio {
                    Some(ratio) => finite(unit.health.max_hp * ratio, "true damage")?,
                    None => unit.hp,
                };
                state
                    .record_attack_recipient(actor, victim, target)
                    .confirm(state, victim, amount);
                state.resolve_hit(source, victim, action, combat::DamageOrigin::Direct, amount)?;
            }
            Ok(())
        })?;
        self.end_segment(actor, action, opened)
    }

    /// 先绑定指定面板，攻击开始回调后复查。隐式来源保留原出手资格。
    pub(super) fn elation_source(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        source: Option<Target>,
        additional: bool,
    ) -> Result<Option<combat::DamageSource>, String> {
        let source = if let Some(target) = source {
            let panel = self
                .effect_values(actor, action)
                .expression_target(actor, target)?;
            if !self.units[panel].alive() {
                return Ok(None);
            }
            combat::DamageSource {
                actor: if additional && target == Target::EventSource {
                    panel
                } else {
                    actor
                },
                panel,
                binding: combat::LiveBinding::Panel,
            }
        } else {
            actor.into()
        };
        if !additional && !self.ensure_attack(actor, action)? {
            return Ok(None);
        }
        Ok(source.available(self).then_some(source))
    }

    /// 全体选人沿用原直接攻击的资格判定。分母与总倍率都在首个落点回调前确定。
    pub(super) fn split_elation(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        element: Element,
        total: impl FnOnce(&mut Self) -> Result<f64, String>,
    ) -> Result<(), String> {
        if !self.ensure_attack(actor, action)? {
            return Ok(());
        }
        let target = Target::AllEnemies;
        if let Some(count) = self
            .impact_targets(actor, action, target)?
            .selection_count()
        {
            let hit = ElationHit::Attack(total(self)? / count.get() as f64);
            self.elation_hit(actor, action, element, hit, target)?;
        }
        Ok(())
    }

    /// 欢愉技和借用队友面板的附伤共享基础量、欢愉度和元素命中流程。
    /// 本段固定笑点或好活当赏。直接攻击共用一次基础值，收尾附伤逐人读取面板。
    pub(super) fn elation_hit(
        &mut self,
        source: impl Into<combat::DamageSource>,
        action: EffectOrigin<'_>,
        element: Element,
        hit: ElationHit,
        target: Target,
    ) -> Result<(), String> {
        let source = source.into();
        let direct = matches!(hit, ElationHit::Attack(_));
        let (ratio, points) = match hit {
            ElationHit::Attack(ratio) | ElationHit::LinkedAdditional(ratio) => {
                (ratio, self.elation_points(source.panel))
            }
            ElationHit::Additional { ratio, points } => (ratio, points),
        };
        let roll = DamageRoll::Normal { can_crit: true };
        let recipients = match (hit, target) {
            (ElationHit::LinkedAdditional(_), Target::AllEnemies) => {
                self.finished_attack_recipients(source.actor)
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
                source.actor,
                action,
                element,
                AttackType::Elation,
                |state| state.damage_hits(source, action, base, roll, sequence),
            );
        };
        let side = self.units[source.actor].ally;
        let mut victims: Targets = hits
            .iter()
            .copied()
            .filter(|i| self.units[*i].ally != side)
            .collect();
        // 首个落点可能就是分摊者。全部落点共用一个批次，统一处理退场。
        let mut batch = self.damage_batch(victims.as_mut_slice());
        self.with_damage_element(
            source.actor,
            action,
            element,
            AttackType::Elation,
            |state| {
                for (index, victim) in victims.enumerate() {
                    if !source.available(state) {
                        break;
                    }
                    if state.can_hit(victim) {
                        let frame = state.target_scope(state.bound_target, index + 1);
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
        source: combat::DamageSource,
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
                self.elation_multiplier(source.panel, points),
                self.extra_moment_multiplier(source.actor, direct),
                self.total(source.panel, Attribute::Elation)?,
            ),
            "elation damage",
        )
    }
}

impl<F: DamageFormula> operations::ValueContext<'_, '_, F> {
    /// 同一次效果的两个来源都相对于执行者绑定，保留受控动作的主目标槽。
    pub(super) fn damage_source(
        &mut self,
        caster: UnitId,
        attacker: Target,
        panel: Target,
    ) -> Result<Option<combat::DamageSource>, String> {
        let Some(actor) = self.condition_unit(caster, &attacker, "damage attacker")? else {
            return Ok(None);
        };
        let Some(panel) = self.condition_unit(caster, &panel, "damage panel")? else {
            return Ok(None);
        };
        Ok(Some(combat::DamageSource {
            actor,
            panel,
            binding: combat::LiveBinding::Both,
        }))
    }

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
    /// 附伤切换出手单位时暂时移除召唤物身份和原状态的面板快照。
    pub(super) fn with_damage_source(
        &mut self,
        external: bool,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let summon = self.current_summon;
        let snapshot = if external {
            self.current_summon = None;
            self.modifier_snapshot.take()
        } else {
            None
        };
        let result = run(self);
        if external {
            self.modifier_snapshot = snapshot;
        }
        self.current_summon = summon;
        result
    }

    /// 元素取值按出手单位解析自身，按施放者的动作槽绑定主目标。
    pub(super) fn resolve_hit_element(
        &mut self,
        caster: UnitId,
        actor: UnitId,
        action: EffectOrigin<'_>,
        element: DamageElement,
    ) -> Result<Element, String> {
        match element {
            DamageElement::Fixed { element } => Ok(element),
            DamageElement::Unit { target } => {
                let owner = self
                    .effect_values(caster, action)
                    .expression_target(actor, target)?;
                self.profile_element(owner)
            }
            DamageElement::RandomAll => self.draw_damage_element(actor, action),
        }
    }

    /// 同一段共用已确定的元素，出错也恢复原攻击类别。
    pub(super) fn with_damage_element(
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
            self.target_context.target,
            _action.label()
        );
        self.with_damage_context(state::DamageContext::new(Some(element), attack_type), run)
    }

    /// 复用可选名单的存储，按原顺序把未选过的实例移到前缀。没有新目标时名单原样保留。
    fn prefer_unhit_target(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        seen: impl Fn(UnitId) -> bool,
    ) -> Result<Option<(UnitId, bool)>, String> {
        // 随机抽取沿用入场顺序，群体效果的阵位排序不改变同一随机种子的落点。
        let mut candidates: Targets = self.active_targets(actor).opponents().collect();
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
        action: EffectOrigin<'_>,
        hits: u8,
        selection: BounceSelection,
        repeat_factor: f64,
        effects: &[Effect],
    ) -> Result<(), String> {
        if hits == 0 || !(0.0..=1.0).contains(&repeat_factor) {
            return Err("bounce requires positive hits and repeat_factor in [0, 1]".into());
        }
        // 计数跟随实例，退场后补位的敌人从零开始。
        let mut counts = Entries::<(UnitId, u8), 6>::Empty;
        let mut cycle = Entries::<UnitId, 6>::Empty;
        let bound = matches!(
            selection,
            BounceSelection::BoundFirst | BounceSelection::PreferUnhit
        );
        // 绑定起手时冻结原主目标与格号，换人后仍供直接表达式计算距离。
        let mut frame = self.target_scope(self.bound_target, 1);
        let linked = self.is_linked_actor(actor);
        for index in 1..=hits {
            if linked && !self.can_act(actor) {
                break;
            }
            let selected = match selection {
                _ if bound && index == 1 => self
                    .bound_target
                    .filter(|&i| self.can_hit_bound_enemy(actor, i)),
                BounceSelection::Random | BounceSelection::BoundFirst => {
                    self.random_enemy(actor, action, rng::TargetDraw::UniformEnemy)?
                }
                BounceSelection::RandomCycle => {
                    let Some((target, reset)) =
                        self.prefer_unhit_target(actor, action, |i| cycle.as_slice().contains(&i))?
                    else {
                        break;
                    };
                    if reset {
                        cycle = Entries::Empty;
                    }
                    cycle.push(target);
                    Some(target)
                }
                BounceSelection::PreferUnhit => self
                    .prefer_unhit_target(actor, action, |i| {
                        counts.iter().any(|&(target, _)| target == i)
                    })?
                    .map(|(target, _)| target),
            };
            let Some(victim) = selected else { break };
            let anchor = self.units[victim].position;
            frame.from_primary = bound && index == 1;
            if !bound {
                frame.primary = Some(victim);
                frame.anchor = anchor;
            }
            let previous_hits = if let Some((_, count)) = counts
                .as_mut_slice()
                .iter_mut()
                .find(|(id, _)| *id == victim)
            {
                *count += 1;
                *count - 1
            } else {
                counts.push((victim, 1));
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
        action: EffectOrigin<'_>,
        target: Target,
        hit_index: usize,
        run: impl Fn(&mut Self, &mut combat::DamageBatch) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut victims = self.impact_targets(actor, action, target)?;
        // 命中前监听可重选后续效果的目标。本段的主目标与受击名单一起固定。
        let primary = self.bound_target;
        let count = victims.selection_count();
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
            if state.can_hit(victim) {
                let mut frame = state.selected_frame(target, primary, index + 1);
                // ContextTarget 沿用外层选人的序号与分母。独立选人按本段名单计算。
                frame.selection_count = frame.selection_count.or(count);
                frame.hit_index = Some(hit_index);
                state.with_target_scope(victim, frame, |state| run(state, &mut batch))?;
            }
            Ok(())
        });
        self.attack.guard_candidate = saved;
        result?;
        self.finish_damage_batch(action, batch)
    }
}
