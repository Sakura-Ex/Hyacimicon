//! 按建场时检查过的队员下标绑定动作。角色只接收本人的变量和当前命中操作。
use super::*;
#[expect(deprecated, reason = "银狼沿用旧技能接口")]
use crate::characters::elation::runtime::{AttackContext, SkillRules, UnitContext, Values};
pub(in crate::engine) use crate::characters::elation::runtime::{SkillAttack, UnitEvent};
use crate::engine::performers::Slots;

struct ActionContext<'s, 'a, F> {
    state: &'s mut State<'a, F>,
    owner: usize,
    keys: &'static [&'static str],
    action: &'s str,
    own: bool,
}

impl<F> Values for ActionContext<'_, '_, F> {
    fn value(&self, slot: usize) -> f64 {
        self.state.units[self.owner].dynamic_values[self.keys[slot]]
    }
}

impl<F: DamageFormula> UnitContext for ActionContext<'_, '_, F> {
    fn own(&self) -> bool {
        self.own
    }
    fn write(&mut self, slot: usize, value: f64) -> Result<(), String> {
        let i = self.owner;
        let key = self.keys[slot];
        self.state
            .write_dynamic_value(i, i, key, finite(value, key)?)
    }
    fn promoted(&self) -> bool {
        self.state.elation_promoted(self.owner)
    }
    fn points(&self) -> f64 {
        self.state.elation_points(self.owner)
    }
    fn effects(&mut self, effects: &[Effect]) -> Result<(), String> {
        self.state.apply_effects(self.owner, self.action, effects)
    }
}

impl<F: DamageFormula> AttackContext for ActionContext<'_, '_, F> {
    fn alive(&self) -> bool {
        self.state.units[self.owner].alive()
    }
    fn extra_turn(&self) -> bool {
        self.state.in_extra_turn(self.owner)
    }
    fn enemy_count(&mut self) -> Result<usize, String> {
        Ok(self
            .state
            .targets(self.owner, self.action, Target::AllEnemies)?
            .count())
    }
    fn banger(&self) -> f64 {
        self.state.banger(self.owner)
    }
    fn skill_points(&self) -> f64 {
        f64::from(self.state.sp[0])
    }
    fn multiplier(&self, points: f64) -> f64 {
        self.state.elation_multiplier(self.owner, points)
    }
    fn attack_power(&self) -> Result<f64, String> {
        self.state.total(self.owner, Attribute::Attack)
    }
    fn damage_total(&self) -> f64 {
        self.state.attack.snapshot.map_or(0., |s| s.damage_total)
    }
    fn draw(&mut self, min: u32, max: u32) -> Result<u32, String> {
        self.state
            .draw_effect_integer(self.owner, self.action, min, max)
    }
    fn extend_buffs(&mut self) {
        self.state.extend_buffs(self.owner);
    }

    fn random_segment(
        &mut self,
        hit: &mut dyn FnMut(&mut dyn AttackContext) -> Result<(), String>,
    ) -> Result<(), String> {
        let keys = self.keys;
        let action = self.action;
        let i = self.owner;
        let target = self
            .state
            .targets(i, action, Target::EnemyRandomUniform)?
            .next()
            .ok_or("missing random segment target")?;
        let segment = self.state.begin_segment();
        let frame = self.state.target_scope(Some(target), 0);
        self.state.with_target_scope(target, frame, |state| {
            hit(&mut ActionContext {
                state,
                owner: i,
                keys,
                action,
                own: true,
            })
        })?;
        self.state.end_segment_at(i, action, segment, Some(target))
    }

    fn direct_hit(&mut self, element: Element, base: f64, target: Target) -> Result<(), String> {
        let i = self.owner;
        let action = self.action;
        self.state.with_damage_element(
            i,
            action,
            DamageElement::Fixed { element },
            AttackType::Direct,
            |state| state.damage_hits(i, action, base, DamageSequence::Attack(1), true, target),
        )
    }
    fn elation_hit(&mut self, element: Element, ratio: f64, target: Target) -> Result<(), String> {
        self.state.elation_hit(
            self.owner,
            self.action,
            element,
            ratio,
            DamageSequence::Attack(1),
            target,
        )
    }
    fn toughness(
        &mut self,
        element: Element,
        amount: f64,
        break_damage: BreakDamage,
        target: Target,
    ) -> Result<(), String> {
        // 同一击内直接削韧。效果列表会在联动角色每个效果前重新检查行动权限。
        self.state.apply_effect(
            self.owner,
            self.action,
            &Effect::ElementalToughness {
                amount,
                element,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target,
            },
        )
    }
    fn true_damage_highest_hp(&mut self, amount: f64) -> Result<(), String> {
        let i = self.owner;
        let targets = self.state.targets(i, self.action, Target::AllEnemies)?;
        let Some(victim) = targets.max_by(|&a, &b| {
            self.state.units[a]
                .hp
                .total_cmp(&self.state.units[b].hp)
                .then(b.cmp(&a))
        }) else {
            return Ok(());
        };
        let previous = self
            .state
            .damage_attack_type
            .replace(AttackType::TrueDamage);
        let result =
            self.state
                .resolve_hit(i.into(), victim, self.action, DamageResult::plain(amount));
        self.state.damage_attack_type = previous;
        result
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    #[expect(deprecated, reason = "取得银狼的技能与持有者变量")]
    pub(in crate::engine) fn action_runtime(
        &self,
        actor: usize,
    ) -> Option<(&'a dyn SkillRules, Slots<'_>)> {
        let skills = self.units[actor].unit_rules?.skills;
        let binding = self.performers.iter().find(|b| b.owner == actor)?;
        Some((skills, self.performer_values(binding)))
    }

    pub(in crate::engine) fn weakness_override(&self, target: usize) -> Option<fn(f64) -> f64> {
        if self.units[target].ally {
            return None;
        }
        self.performers
            .iter()
            .find_map(|b| b.support.all_weaknesses)
    }

    #[expect(deprecated, reason = "向银狼派发原技能来源和事件")]
    pub(in crate::engine) fn unit_event(
        &mut self,
        action: Option<&str>,
        event: UnitEvent,
        actor: Option<usize>,
    ) -> Result<(), String> {
        for index in 0..self.performers.len() {
            let binding = &self.performers[index];
            let owner = binding.owner;
            let Some(rules) = self.units[owner].unit_rules else {
                continue;
            };
            let own = actor == Some(owner);
            match event {
                UnitEvent::Cast(_) | UnitEvent::Banger(_) if !own => continue,
                UnitEvent::Cast(_) | UnitEvent::Control { .. } => {}
                _ if !self.units[owner].alive() => continue,
                _ => {}
            }
            let keys = binding.keys;
            let action = action.unwrap_or_else(|| binding.rules.base());
            rules.skills.react(
                event,
                &mut ActionContext {
                    state: self,
                    owner,
                    keys,
                    action,
                    own,
                },
            )?;
        }
        Ok(())
    }

    pub(super) fn control_applied(
        &mut self,
        source: usize,
        target: usize,
        action: &str,
    ) -> Result<(), String> {
        self.unit_event(
            Some(action),
            UnitEvent::Control {
                source_ally: self.units[source].ally,
                target_ally: self.units[target].ally,
            },
            None,
        )
    }

    #[expect(deprecated, reason = "执行银狼的盲盒与弹幕")]
    pub(super) fn unit_attack(
        &mut self,
        actor: usize,
        action: &str,
        attack: SkillAttack,
    ) -> Result<(), String> {
        let (skills, values) = self
            .action_runtime(actor)
            .ok_or("missing performer attack owner")?;
        let keys = values.keys;
        if !self.ensure_attack(actor, action)? {
            return Ok(());
        }
        skills.attack(
            &mut ActionContext {
                state: self,
                owner: actor,
                keys,
                action,
                own: true,
            },
            action,
            attack,
        )
    }

    #[expect(deprecated, reason = "补位后恢复银狼弹幕")]
    pub(in crate::engine) fn resume_unit_actions(&mut self) -> Result<(), String> {
        for index in 0..self.performers.len() {
            let binding = &self.performers[index];
            let i = binding.owner;
            let Some(rules) = self.units[i].unit_rules else {
                continue;
            };
            let Some((slot, next)) = rules.skills.continuation(&self.performer_values(binding))
            else {
                continue;
            };
            let key = binding.keys[slot];
            if !self.can_act(i) {
                continue;
            }
            if !self
                .field
                .side(false)
                .iter()
                .any(|&j| self.units[j].alive())
            {
                self.refill_queue()?;
            }
            if self
                .field
                .side(false)
                .iter()
                .any(|&j| self.is_primary_enemy(i, j))
            {
                self.write_dynamic_value(i, i, key, next)?;
                self.enqueue(Pending {
                    actor: i,
                    summon: None,
                    kind: RequestKind::ExtraTurn,
                    action: None,
                    primary_target: None,
                    target_policy: state::TargetPolicy::Normal,
                })?;
            }
        }
        Ok(())
    }
}
