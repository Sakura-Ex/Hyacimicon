//! 同一次行动内的连续操作。每次提交仅执行所选效果，沿用外层行动和攻击帧。
use super::*;
use crate::engine::action::{BoundBreath, BoundCharge, BoundCombo};

impl<'a, F: DamageFormula> State<'a, F> {
    /// 读取当前忆灵与主人共享的施放条件。主人资源优先于生命阈值。
    pub(super) fn breath_skill(&self, actor: UnitId, rule: BoundBreath<'a>) -> ActionId {
        let unit = &self.units[actor.index()];
        let charged = self.memosprite_owner(actor).is_some_and(|owner| {
            self.sequence_value(owner, rule.config.ardor)
                .is_ok_and(|v| v > 0.)
        });
        if charged || unit.hp > unit.health.max_hp * rule.config.cost_fraction {
            rule.breath
        } else {
            rule.finish
        }
    }

    /// 已完成倒数第二个回合时，下一次行动必须连续施放至终演。
    pub(super) fn can_end_breath(&self, actor: UnitId, rule: BoundBreath<'a>) -> bool {
        self.memosprite_owner(actor).is_some_and(|owner| {
            self.sequence_value(owner, rule.config.turns)
                .is_ok_and(|v| v + 1. < f64::from(rule.config.limit))
        })
    }

    /// 初次选招与连续施放使用相同的生命、替代资源和回合限制。
    pub(in crate::engine) fn breath_allows(&self, actor: UnitId, id: ActionId) -> bool {
        let table = &self.units[actor.index()].spec.actions;
        let Some(rule) = table.choices.breath else {
            return true;
        };
        if rule.claw == id {
            return self.can_end_breath(actor, rule);
        }
        table.get(id).kind != ActionKind::Skill || self.breath_skill(actor, rule) == id
    }

    /// 只在可重复的战技进入连续操作，首招选普攻或终演时按普通回合结算。
    pub(super) fn breath_sequence(
        &self,
        actor: UnitId,
        action: ActionId,
    ) -> Option<BoundBreath<'a>> {
        let unit = &self.units[actor.index()];
        unit.spec
            .actions
            .choices
            .breath
            .filter(|rule| action == rule.breath)
    }

    /// 普攻可用时，所有敌人都触发战技的低生命乘零条件才停止吐息。
    pub(in crate::engine) fn auto_end_breath(&self, actor: UnitId, rule: BoundBreath<'a>) -> bool {
        rule.config.stop_at_enemy_hp > 0
            && self.can_end_breath(actor, rule)
            && self
                .candidates(actor, false)
                .all(|i| self.units[i.index()].hp <= f64::from(rule.config.stop_at_enemy_hp))
    }

    /// 每一段都可手动选择，自动按当前生命重算。子动作复用外层吐息的攻击帧。
    pub(super) fn advance_breath(
        &mut self,
        mut segment: Segment,
        rule: BoundBreath<'a>,
        choice: Option<ActionId>,
    ) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.units[actor.index()].spec.actions.get(segment.action);
        let selected = match choice {
            Some(id) => id,
            None if self.auto_end_breath(actor, rule) => rule.claw,
            None => self.breath_skill(actor, rule),
        };
        let child = self.units[actor.index()].spec.actions.get(selected);
        self.combo_segment(actor, &skill.id, &child.effects)?;
        if selected == segment.action
            && self.units[actor.index()].alive()
            && self.has_segment_target(actor)
        {
            segment.index += 1;
            self.segment = Some(segment);
            return Ok(());
        }
        self.finish_action(actor, skill, None)
    }

    /// 返回当前终结技的定目标连击配置，普通动作与独立追击不进入子动作选择。
    pub(in crate::engine) fn combo(
        &self,
        actor: UnitId,
        action: ActionId,
    ) -> Option<BoundCombo<'a>> {
        let unit = &self.units[actor.index()];
        unit.spec
            .actions
            .choices
            .combo
            .filter(|rule| action == rule.ultimate)
    }

    pub(in crate::engine) fn charge_sequence(
        &self,
        actor: UnitId,
        action: ActionId,
    ) -> Option<BoundCharge<'a>> {
        self.units[actor.index()]
            .spec
            .actions
            .choices
            .charge
            .filter(|rule| action == rule.ultimate)
    }

    pub(in crate::engine) fn choosing_sequence(&self) -> bool {
        self.segment.is_some_and(|s| {
            self.charge_sequence(s.actor, s.action).is_some()
                || self.combo(s.actor, s.action).is_some()
                || self.breath_sequence(s.actor, s.action).is_some()
        })
    }

    fn sequence_value(
        &self,
        actor: UnitId,
        id: crate::variables::VariableId,
    ) -> Result<f64, String> {
        Ok(self.units[actor.index()]
            .dynamic_values
            .get_local(id)?
            .unwrap_or_default())
    }

    pub(super) fn sequence_choices(
        &self,
        segment: Segment,
        rule: BoundCharge<'a>,
        legal: &mut Vec<Operation>,
    ) -> Result<(), String> {
        let actor = self.observed_actor_index(segment.actor);
        legal.push(Operation {
            actor,
            action: rule.charge.0,
        });
        if self.sequence_value(segment.actor, rule.config.resource)? > 0. {
            legal.push(Operation {
                actor,
                action: rule.release.0,
            });
        }
        Ok(())
    }

    pub(in crate::engine) fn start_sequence(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: CastMode,
    ) -> Result<(), String> {
        let skill = self.units[actor.index()].spec.actions.get(action);
        if !self.begin_action(actor, skill, Some(action), None, mode, None)? {
            return Ok(());
        }
        self.apply_effects(actor, (&skill.id).into(), &skill.effects)?;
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
        if let Some(rule) = self.breath_sequence(segment.actor, segment.action) {
            return self.advance_breath(segment, rule, choice);
        }
        if let Some(rule) = self.combo(segment.actor, segment.action) {
            let actor = segment.actor;
            let id = if let Some(id) = choice {
                id
            } else {
                let broken = self
                    .bound_target
                    .is_some_and(|i| self.units[i.index()].toughness_broken);
                if broken {
                    rule.broken
                } else {
                    rule.intact
                }
            };
            let child = self.units[actor.index()].spec.actions.get(id);
            let before = self.sequence_value(actor, rule.config.remaining)?;
            self.combo_segment(actor, &rule.config.ultimate, &child.effects)?;
            if self.sequence_value(actor, rule.config.remaining)? >= before {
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
        actor: UnitId,
        rule: BoundCharge<'a>,
        choice: Option<ActionId>,
    ) -> Result<(), String> {
        let remaining = self.sequence_value(actor, rule.config.remaining)?;
        let energy = self.sequence_value(actor, rule.config.resource)?;
        let index = match choice {
            Some(index) => index,
            None => {
                if energy > 0. && energy >= f64::from(rule.config.release_at) {
                    rule.release
                } else {
                    rule.charge
                }
            }
        };
        let child = self.units[actor.index()].spec.actions.get(index);
        self.apply_effects(actor, (&rule.config.ultimate).into(), &child.effects)?;
        if !self.units[actor.index()].alive() {
            return Ok(());
        }

        // 释放若能补回充能次数，两个子动作就能交替恢复彼此的消耗。
        let after = self.sequence_value(actor, rule.config.remaining)?;
        let consumed = if index == rule.charge {
            after < remaining
        } else if after > remaining {
            return Err(format!(
                "sequence action {} increased remaining charges",
                child.id
            ));
        } else {
            self.sequence_value(actor, rule.config.resource)? < energy
        };
        if !consumed {
            return Err(format!("sequence action {} consumed no resource", child.id));
        }
        Ok(())
    }

    /// 施放时完成一次扣费与目标绑定，所有子动作共用外层动作和攻击帧。
    pub(in crate::engine) fn start_combo(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: CastMode,
        primary: Option<UnitId>,
        rule: BoundCombo<'a>,
    ) -> Result<(), String> {
        let skill = self.units[actor.index()].spec.actions.get(action);
        if !self.begin_action(actor, skill, Some(action), None, mode, primary)? {
            return Ok(());
        }
        self.apply_effects(actor, (&skill.id).into(), &skill.effects)?;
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
        actor: UnitId,
        action: &str,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.ensure_attack(actor, action.into())?;
        let opened = self.begin_segment();
        self.apply_effects(actor, action.into(), effects)?;
        self.end_segment(actor, action.into(), opened)
    }

    /// 主目标退场时保留原绑定，不把剩余攻击移给下一位敌人。
    fn advance_combo(&mut self, segment: Segment, rule: BoundCombo<'a>) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.units[actor.index()].spec.actions.get(segment.action);
        if self.units[actor.index()].alive()
            && self
                .bound_target
                .is_some_and(|i| self.is_primary_enemy(actor, i))
        {
            if self.sequence_value(actor, rule.config.remaining)? > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            self.combo_segment(actor, &skill.id, &rule.config.finish)?;
        }
        self.finish_action(actor, skill, None)
    }

    fn advance_sequence(&mut self, segment: Segment) -> Result<(), String> {
        let actor = segment.actor;
        let rule = self
            .charge_sequence(actor, segment.action)
            .ok_or("missing sequence rule")?;
        let skill = self.units[actor.index()].spec.actions.get(segment.action);
        if self.units[actor.index()].alive() && self.has_segment_target(actor) {
            if self.sequence_value(actor, rule.config.remaining)? > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            if self.sequence_value(actor, rule.config.resource)? > 0. {
                let release = rule.release;
                self.apply_sequence_action(actor, rule, Some(release))?;
            }
        }
        self.apply_attack_effects(actor, (&skill.id).into(), &rule.config.finish)?;
        self.finish_action(actor, skill, None)
    }
}
