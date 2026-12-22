//! 一次终结技内的连续操作。每次提交仅执行所选效果，不经过回合或插入队列。
use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn sequence_rule(&self, actor: usize, skill: &Action) -> Option<&'a ChargeSequence> {
        self.input
            .mechanics
            .charge_sequences
            .get(self.units[actor].spec.id)
            .filter(|rule| skill.kind == ActionKind::Ultimate && skill.id == rule.ultimate)
    }

    pub(in crate::engine) fn charge_sequence(
        &self,
        actor: usize,
        action: usize,
    ) -> Option<&'a ChargeSequence> {
        self.sequence_rule(actor, &self.units[actor].spec.actions[action])
    }

    pub(in crate::engine) fn choosing_sequence(&self) -> bool {
        self.segment
            .is_some_and(|s| self.charge_sequence(s.actor, s.action).is_some())
    }

    fn sequence_value(&self, actor: usize, key: &str) -> f64 {
        self.units[actor]
            .dynamic_values
            .get(key)
            .copied()
            .unwrap_or_default()
    }

    fn sequence_action(&self, actor: usize, id: &str) -> Result<usize, String> {
        self.units[actor]
            .spec
            .actions
            .iter()
            .position(|skill| skill.id == id)
            .ok_or_else(|| format!("missing sequence action {id}"))
    }

    pub(super) fn sequence_choices(
        &self,
        segment: Segment,
        rule: &ChargeSequence,
        legal: &mut Vec<Operation>,
    ) -> Result<(), String> {
        let actor = self.observed_actor_index(segment.actor);
        legal.push(Operation {
            actor,
            action: self.sequence_action(segment.actor, &rule.charge)?,
        });
        if self.sequence_value(segment.actor, &rule.resource) > 0. {
            legal.push(Operation {
                actor,
                action: self.sequence_action(segment.actor, &rule.release)?,
            });
        }
        Ok(())
    }

    pub(in crate::engine) fn start_sequence(
        &mut self,
        actor: usize,
        action: usize,
        mode: CastMode,
    ) -> Result<(), String> {
        let skill = &self.units[actor].spec.actions[action];
        self.begin_action(actor, skill, None, mode, None)?;
        self.apply_effects(actor, &skill.id, &skill.effects)?;
        self.advance_sequence(Segment {
            actor,
            action,
            offset: 0,
            index: 1,
            turn: None,
        })
    }

    pub(in crate::engine) fn resume_sequence(
        &mut self,
        choice: Option<usize>,
    ) -> Result<(), String> {
        let mut segment = self.segment.take().ok_or("missing sequence")?;
        let actor = segment.actor;
        let rule = self
            .charge_sequence(actor, segment.action)
            .ok_or("missing sequence rule")?;
        let energy = self.sequence_value(actor, &rule.resource);
        let index = match choice {
            Some(index) => index,
            None if energy > 0. && energy >= f64::from(rule.release_at) => {
                self.sequence_action(actor, &rule.release)?
            }
            None => self.sequence_action(actor, &rule.charge)?,
        };
        let child = &self.units[actor].spec.actions[index];
        let key = if child.id == rule.charge {
            &rule.remaining
        } else {
            &rule.resource
        };
        let before = self.sequence_value(actor, key);
        self.apply_effects(actor, &rule.ultimate, &child.effects)?;
        if self.units[actor].alive() && self.sequence_value(actor, key) >= before {
            return Err(format!("sequence action {} consumed no resource", child.id));
        }
        segment.index += 1;
        self.advance_sequence(segment)
    }

    fn advance_sequence(&mut self, segment: Segment) -> Result<(), String> {
        let actor = segment.actor;
        let rule = self
            .charge_sequence(actor, segment.action)
            .ok_or("missing sequence rule")?;
        let skill = &self.units[actor].spec.actions[segment.action];
        if self.units[actor].alive() && self.has_segment_target(actor) {
            if self.sequence_value(actor, &rule.remaining) > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            if self.sequence_value(actor, &rule.resource) > 0. {
                let release = self.sequence_action(actor, &rule.release)?;
                let effects = &self.units[actor].spec.actions[release].effects;
                self.apply_effects(actor, &skill.id, effects)?;
            }
        }
        self.apply_attack_effects(actor, &skill.id, &rule.finish)?;
        self.finish_action(actor, skill, None)
    }
}
