//! 大吉大利按完整攻击触发。原攻击者提供伤害来源和元素，爻光提供好活当赏。
use super::*;
use crate::characters::elation::yao_guang::FORTUNE;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn yao_attack_completed(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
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
        let fortune = kit.fortune(self.elation_promoted(owner), spent);
        let level = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing elation base")?
            .base_damage;
        // 固定本次命中名单。上次附伤可能击杀目标，下一次抽取前复核存活。
        let mut targets = self.attack.targets.clone();
        for _ in 0..fortune.repeats {
            targets.retain(|&i| !self.units[i].ally && self.units[i].alive());
            if targets.is_empty() {
                break;
            }
            let chosen = if fortune.needs_draw(targets.len()) {
                Some(self.draw_target(actor, action, &targets, rng::TargetDraw::UniformEnemy)?)
            } else {
                None
            };
            let victims = chosen
                .as_ref()
                .map_or(targets.as_slice(), std::slice::from_ref);
            let attacker = self.total(actor, Attribute::Elation)?;
            let source = self.total(owner, Attribute::Elation)?;
            let base = finite(
                fortune.damage(
                    level,
                    self.elation_multiplier(actor, points),
                    attacker,
                    source,
                ),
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
}
