//! 动态段沿用固定效果的伤害和削韧流程。每段重新选人，每个目标只求值一次。
use super::*;
use crate::expression::Expression;

pub(super) fn validate_elemental_attack(attack_type: AttackType) -> Result<(), String> {
    if attack_type == AttackType::Dot {
        return Err("use instant_dot or a periodic modifier for DOT damage".into());
    }
    if attack_type == AttackType::TrueDamage {
        return Err("ordinary elemental damage cannot use the true damage classification".into());
    }

    Ok(())
}

impl<F: DamageFormula> State<'_, F> {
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
        #[cfg(not(feature = "diagnostics"))]
        let _ = (actor, action);
        let element = match element {
            DamageElement::Fixed { element } => element,
            DamageElement::RandomAll => {
                #[cfg(feature = "diagnostics")]
                if self.recorded_random.is_some() {
                    return Err(format!(
                        "recorded replay does not yet support random elements in {action:?}"
                    ));
                }
                Element::ALL[(uniform(&mut self.elements) * 7.0) as usize]
            }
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

    /// 首段沿用动作绑定。后续段先更新可选目标，再抽一次，整段共享结果。
    pub(super) fn bounce(
        &mut self,
        actor: usize,
        action: &str,
        hits: u8,
        repeat_factor: f64,
        effects: &[Effect],
    ) -> Result<(), String> {
        if hits == 0 || !(0.0..=1.0).contains(&repeat_factor) {
            return Err("bounce requires positive hits and repeat_factor in [0, 1]".into());
        }
        let Some(primary) = self
            .bound_target
            .filter(|&i| self.is_primary_enemy(actor, i))
        else {
            return Ok(());
        };
        let mut frame = self.target_scope(Some(primary), 1);
        let mut counts: Vec<(usize, u8)> = Vec::new();
        for index in 1..=hits {
            let victim = if index == 1 {
                primary
            } else if let Some(i) = self
                .targets(actor, action, Target::EnemyRandomUniform)?
                .next()
            {
                i
            } else {
                break;
            };
            let previous_hits = if let Some((_, n)) = counts.iter_mut().find(|(i, _)| *i == victim)
            {
                *n += 1;
                *n - 1
            } else {
                counts.push((victim, 1));
                0
            };
            frame.bounce = Some(state::BounceFrame {
                index,
                previous_hits,
                repeat_factor: repeat_factor.powi(i32::from(previous_hits)),
            });
            let segment = self.begin_segment(actor, action)?;
            self.with_target_scope(victim, frame, |state| {
                state.apply_effects(actor, action, effects)
            })?;
            self.end_segment(actor, action, segment)?;
        }
        Ok(())
    }

    pub(super) fn hit_targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
        hit_index: usize,
        run: impl Fn(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        for (index, victim) in self.targets(actor, action, target)?.enumerate() {
            if self.units[victim].alive() {
                self.with_hit_context(target, victim, index + 1, hit_index, &run)?;
            }
        }
        Ok(())
    }
}
