//! 一次终结技内的连续操作。每次提交仅执行所选效果，不经过回合或插入队列。
use super::*;

impl<'a, F: DamageFormula> State<'a, F> {
    /// 返回当前终结技的定目标连击配置，普通动作与独立追击不进入子动作选择。
    pub(in crate::engine) fn combo(
        &self,
        actor: usize,
        action: ActionId,
    ) -> Option<&'a ComboSequence> {
        let unit = &self.units[actor];
        let rule = self.input.mechanics.combo_sequences.get(unit.spec.id)?;
        let skill = unit.spec.actions.get(action);
        (skill.kind == ActionKind::Ultimate && skill.id == rule.ultimate).then_some(rule)
    }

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
        action: ActionId,
    ) -> Option<&'a ChargeSequence> {
        self.sequence_rule(actor, self.units[actor].spec.actions.get(action))
    }

    pub(in crate::engine) fn choosing_sequence(&self) -> bool {
        self.segment.is_some_and(|s| {
            self.charge_sequence(s.actor, s.action).is_some()
                || self.combo(s.actor, s.action).is_some()
        })
    }

    fn sequence_value(&self, actor: usize, key: &str) -> f64 {
        self.units[actor]
            .dynamic_values
            .get(key)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn sequence_action(&self, actor: usize, id: &str) -> Result<ActionId, String> {
        self.units[actor]
            .spec
            .actions
            .find(id, |_| true)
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
            action: self.sequence_action(segment.actor, &rule.charge)?.0,
        });
        if self.sequence_value(segment.actor, &rule.resource) > 0. {
            legal.push(Operation {
                actor,
                action: self.sequence_action(segment.actor, &rule.release)?.0,
            });
        }
        Ok(())
    }

    pub(in crate::engine) fn start_sequence(
        &mut self,
        actor: usize,
        action: ActionId,
        mode: CastMode,
    ) -> Result<(), String> {
        let skill = self.units[actor].spec.actions.get(action);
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
        choice: Option<ActionId>,
    ) -> Result<(), String> {
        let mut segment = self.segment.take().ok_or("missing sequence")?;
        if let Some(rule) = self.combo(segment.actor, segment.action) {
            let actor = segment.actor;
            let id = if let Some(id) = choice {
                id
            } else {
                let broken = self
                    .bound_target
                    .is_some_and(|i| self.units[i].toughness_broken);
                self.sequence_action(actor, if broken { &rule.broken } else { &rule.intact })?
            };
            let child = self.units[actor].spec.actions.get(id);
            let before = self.sequence_value(actor, &rule.remaining);
            self.combo_segment(actor, &rule.ultimate, &child.effects)?;
            if self.sequence_value(actor, &rule.remaining) >= before {
                return Err(format!("combo action {} consumed no segment", child.id));
            }
            segment.index += 1;
            return self.advance_combo(segment, rule);
        }
        let actor = segment.actor;
        let rule = self
            .charge_sequence(actor, segment.action)
            .ok_or("missing sequence rule")?;
        self.apply_sequence_action(actor, rule, choice)?;
        segment.index += 1;
        self.advance_sequence(segment)
    }

    fn apply_sequence_action(
        &mut self,
        actor: usize,
        rule: &ChargeSequence,
        choice: Option<ActionId>,
    ) -> Result<(), String> {
        let remaining = self.sequence_value(actor, &rule.remaining);
        let energy = self.sequence_value(actor, &rule.resource);
        let index = match choice {
            Some(index) => index,
            None if energy > 0. && energy >= f64::from(rule.release_at) => {
                self.sequence_action(actor, &rule.release)?
            }
            None => self.sequence_action(actor, &rule.charge)?,
        };
        let child = self.units[actor].spec.actions.get(index);
        self.apply_effects(actor, &rule.ultimate, &child.effects)?;
        if !self.units[actor].alive() {
            return Ok(());
        }

        // 释放若能补回充能次数，两个子动作就能交替恢复彼此的消耗。
        let after = self.sequence_value(actor, &rule.remaining);
        let consumed = if child.id == rule.charge {
            after < remaining
        } else if after > remaining {
            return Err(format!(
                "sequence action {} increased remaining charges",
                child.id
            ));
        } else {
            self.sequence_value(actor, &rule.resource) < energy
        };
        if !consumed {
            return Err(format!("sequence action {} consumed no resource", child.id));
        }
        Ok(())
    }

    /// 施放时完成一次扣费与目标绑定，所有子动作共用外层动作和攻击帧。
    pub(in crate::engine) fn start_combo(
        &mut self,
        actor: usize,
        action: ActionId,
        mode: CastMode,
        primary: Option<usize>,
        rule: &ComboSequence,
    ) -> Result<(), String> {
        let skill = self.units[actor].spec.actions.get(action);
        self.begin_action(actor, skill, None, mode, primary)?;
        // 连击的命中定义在子动作中，队友追击沿用外层动作自动选定的敌人。
        if let Some(active) = &mut self.current_action {
            active.accepts_primary = Some(self.bound_target.is_some());
        }
        self.apply_effects(actor, &skill.id, &skill.effects)?;
        self.advance_combo(
            Segment {
                actor,
                action,
                offset: 0,
                index: 1,
                turn: None,
            },
            rule,
        )
    }

    /// 同一段的多次命中与扩散共用段号，完整攻击在外层动作收尾时通知一次。
    fn combo_segment(
        &mut self,
        actor: usize,
        action: &str,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.ensure_attack(actor, action)?;
        let opened = self.begin_segment();
        self.apply_effects(actor, action, effects)?;
        self.end_segment(actor, action, opened)
    }

    /// 主目标退场时保留原绑定，不把剩余攻击移给下一位敌人。
    fn advance_combo(&mut self, segment: Segment, rule: &ComboSequence) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.units[actor].spec.actions.get(segment.action);
        if self.units[actor].alive()
            && self
                .bound_target
                .is_some_and(|i| self.is_primary_enemy(actor, i))
        {
            if self.sequence_value(actor, &rule.remaining) > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            self.combo_segment(actor, &skill.id, &rule.finish)?;
        }
        self.finish_action(actor, skill, None)
    }

    fn advance_sequence(&mut self, segment: Segment) -> Result<(), String> {
        let actor = segment.actor;
        let rule = self
            .charge_sequence(actor, segment.action)
            .ok_or("missing sequence rule")?;
        let skill = self.units[actor].spec.actions.get(segment.action);
        if self.units[actor].alive() && self.has_segment_target(actor) {
            if self.sequence_value(actor, &rule.remaining) > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            if self.sequence_value(actor, &rule.resource) > 0. {
                let release = self.sequence_action(actor, &rule.release)?;
                self.apply_sequence_action(actor, rule, Some(release))?;
            }
        }
        self.apply_attack_effects(actor, &skill.id, &rule.finish)?;
        self.finish_action(actor, skill, None)
    }
}
