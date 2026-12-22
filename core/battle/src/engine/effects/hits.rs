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
    /// ByBaseDamage 用关卡基础量和目标防御面板，不叠加触发者的输出乘区。
    pub(super) fn trait_hit(
        &mut self,
        actor: usize,
        action: &str,
        element: Element,
        amount: f64,
        target: Target,
    ) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. {
            return Err("invalid trait damage".into());
        }
        let mut attacker = self.units[actor].spec.stats.clone();
        attacker.damage_bonus = 0.;
        attacker.defense_reduction = 0.;
        attacker.defense_ignore = 0.;
        attacker.resistance_penetration = 0.;
        attacker.independent_multiplier = 1.;
        self.with_damage_element(
            actor,
            action,
            DamageElement::Fixed { element },
            AttackType::Pursued,
            |state| {
                let segment = state.begin_segment();
                let mut victims = state.targets(actor, action, target)?;
                state.before_attack_hits(actor, action, victims.as_mut_slice())?;
                let mut batch = state.damage_batch(victims.as_mut_slice());
                for victim in victims {
                    if !state.units[victim].alive()
                        || !state.before_being_attacked(actor.into(), victim, action)?
                    {
                        continue;
                    }
                    state.record_attack_recipient(actor, victim);
                    let (input, retention) =
                        state.hit_input(victim, amount, &attacker, Some(element))?;
                    let damage = math::damage_with_retention(&input, false, retention)?;
                    let mut hit = DamageResult::plain(damage);
                    state.split_hit(
                        &mut batch,
                        actor,
                        victim,
                        action,
                        &mut hit,
                        |state, target, _| {
                            let (input, retention) =
                                state.hit_input(target, amount, &attacker, Some(element))?;
                            math::damage_with_retention(&input, false, retention)
                        },
                    )?;
                    state.direct_hit(&mut batch, actor.into(), victim, action, hit)?;
                }
                state.finish_damage_batch(action, batch)?;
                state.end_segment(actor, action, segment)
            },
        )
    }

    /// 欢愉技和借用队友面板的附伤共享基础量、欢愉度和元素命中流程。
    pub(in crate::engine) fn elation_hit(
        &mut self,
        actor: usize,
        action: &str,
        element: Element,
        ratio: f64,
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
            moment.base_damage
                * ratio
                * self.elation_multiplier(actor, self.elation_points(actor))
                * if self.independents.extra_points.is_some()
                    && matches!(sequence, DamageSequence::Attack(_))
                    && self.action_caster() == Some(actor)
                    && self
                        .current_action
                        .is_some_and(|a| a.kind == ActionKind::Elation)
                    && self.yao_rank() >= 4
                {
                    1.5
                } else {
                    1.
                }
                * (1. + self.total(actor, Attribute::Elation)?),
            "elation damage",
        )?;
        self.with_damage_element(
            actor,
            action,
            DamageElement::Fixed { element },
            AttackType::Elation,
            |state| state.damage_hits(actor, action, base, sequence, true, target),
        )
    }

    pub(super) fn yao_additional(&mut self, actor: usize, action: &str) -> Result<(), String> {
        if !self.units[actor].ally || !self.units[actor].alive() || self.is_opening_event(actor) {
            return Ok(());
        }
        let Some((owner, kit)) = self.yao_guang() else {
            return Ok(());
        };
        let points = self.banger(owner);
        if points <= 0. {
            return Ok(());
        }
        let id = self.units[self.roster_index(actor)].spec.id;
        let Some(&element) = kit.ally_elements.get(id) else {
            return Ok(());
        };
        let spent =
            self.action_caster() == Some(actor) && self.current_action.is_some_and(|a| a.spent_sp);
        let (ratio, repeats) = kit.bonus_ratio(self.elation_promoted(owner), spent);
        let level = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing elation base")?
            .base_damage;
        const FORTUNE: &str = "yao_guang/fortune";
        let mut targets = self.attack.targets.clone();
        for _ in 0..repeats {
            targets.retain(|&i| !self.units[i].ally && self.units[i].alive());
            if targets.is_empty() {
                break;
            }
            let chosen = if kit.war || targets.len() == 1 {
                None
            } else {
                Some(self.draw_target(actor, action, &targets, rng::TargetDraw::UniformEnemy)?)
            };
            let victims = chosen
                .as_ref()
                .map_or(targets.as_slice(), std::slice::from_ref);
            let elation = self
                .total(actor, Attribute::Elation)?
                .max(self.total(owner, Attribute::Elation)?);
            let base = finite(
                level * ratio * self.elation_multiplier(actor, points) * (1. + elation),
                "yao guang additional damage",
            )?;
            for (index, &victim) in victims.iter().enumerate() {
                if !self.units[victim].alive() {
                    continue;
                }
                let frame = self.target_scope(self.bound_target, index + 1);
                self.with_target_scope(victim, frame, |state| {
                    state.with_damage_element(
                        actor,
                        FORTUNE,
                        DamageElement::Fixed { element },
                        AttackType::Elation,
                        |state| {
                            state.damage_hits(
                                actor,
                                FORTUNE,
                                base,
                                DamageSequence::Additional {
                                    counts_as_hit: false,
                                },
                                true,
                                Target::ContextTarget,
                            )
                        },
                    )
                })?;
            }
        }
        Ok(())
    }

    pub(super) fn damage_coefficients(
        &self,
        actor: usize,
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
        actor: usize,
        action: &str,
        element: DamageElement,
        attack_type: AttackType,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let element = match element {
            DamageElement::Fixed { element } => element,
            DamageElement::RandomAll => self.draw_damage_element(actor, action)?,
        };
        trace!(
            self,
            &format!("damage_element_{}", element.name()),
            actor,
            self.context_target,
            Some(action),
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
        actor: usize,
        action: &str,
        seen: impl Fn(usize) -> bool,
    ) -> Result<Option<(usize, bool)>, String> {
        let mut candidates = self.targets(actor, action, Target::AllEnemies)?;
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
        actor: usize,
        action: &str,
        hits: u8,
        selection: BounceSelection,
        repeat_factor: f64,
        effects: &[Effect],
    ) -> Result<(), String> {
        if hits == 0 || !(0.0..=1.0).contains(&repeat_factor) {
            return Err("bounce requires positive hits and repeat_factor in [0, 1]".into());
        }
        // 常见小队在栈上按实例记数。只有本轮选中第七个不同实例时才分配完整表。
        let mut small = [(0, 0u8); 6];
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
            let anchor = self.units[victim].position;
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
        actor: usize,
        action: &str,
        target: Target,
        hit_index: usize,
        run: impl Fn(&mut Self, &mut combat::DamageBatch) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut victims = self.targets(actor, action, target)?;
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
            if state.units[victim].alive() {
                state.with_hit_context(target, victim, index + 1, hit_index, |state| {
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
