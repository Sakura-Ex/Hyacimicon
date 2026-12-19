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
