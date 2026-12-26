//! 完整攻击附伤沿用原攻击者，点数取自登记的持有者。
use super::*;
use crate::model::performers::AttackBonus;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn performer_attack_completed(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        if !self.units[actor.index()].ally
            || !self.units[actor.index()].alive()
            || self.is_opening_event(actor)
        {
            return Ok(());
        }
        for index in 0..self.listeners.performers.attacks.len() {
            let (owner, bonus) = self.listeners.performers.attacks[index];
            if self.units[owner.index()].alive() {
                self.apply_attack_bonus(actor, action, owner, bonus)?;
            }
        }
        Ok(())
    }

    fn apply_attack_bonus(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        owner: UnitId,
        bonus: &dyn AttackBonus,
    ) -> Result<(), String> {
        let points = self.banger(owner);
        let id = self.owner_id(actor);
        let spent =
            self.action_caster() == Some(actor) && self.current_action.is_some_and(|a| a.spent_sp);
        let Some(hit) = bonus.additional(id, points, spent, &|| self.elation_promoted(owner))
        else {
            return Ok(());
        };
        let level = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing elation base")?
            .base_damage;
        // 固定本次命中名单。上次附伤可能击杀目标，下一次抽取前复核存活。
        let mut snapshot: Targets = self.attack.targets.iter().copied().collect();
        let mut targets = snapshot.as_mut_slice();
        for _ in 0..hit.repeats {
            let mut live = 0;
            for i in 0..targets.len() {
                let victim = targets[i];
                if !self.units[victim.index()].ally && self.units[victim.index()].alive() {
                    targets[live] = victim;
                    live += 1;
                }
            }
            targets = &mut targets[..live];
            if targets.is_empty() {
                break;
            }
            let chosen = if !hit.all_targets && targets.len() > 1 {
                Some(self.draw_target(actor, action, targets, rng::TargetDraw::UniformEnemy)?)
            } else {
                None
            };
            let victims = chosen.as_ref().map_or(&targets[..], std::slice::from_ref);
            let attacker = self.total(actor, Attribute::Elation)?;
            let source = self.total(owner, Attribute::Elation)?;
            let base = finite(
                bonus.damage(
                    &hit,
                    level,
                    self.elation_multiplier(actor, points),
                    attacker,
                    source,
                ),
                "additional elation damage",
            )?;
            for (index, &victim) in victims.iter().enumerate() {
                if !self.units[victim.index()].alive() {
                    continue;
                }
                let frame = self.target_scope(self.bound_target, index + 1);
                self.with_target_scope(victim, frame, |state| {
                    state.with_damage_element(
                        actor,
                        hit.action.into(),
                        DamageElement::Fixed {
                            element: hit.element,
                        },
                        AttackType::Elation,
                        |state| {
                            state.damage_hits(
                                actor,
                                hit.action.into(),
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
