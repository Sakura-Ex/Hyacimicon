//! 同一次行动内的连续操作。每次提交仅执行所选效果，沿用外层行动和攻击帧。
use super::*;
use crate::engine::action::{BoundBreath, BoundCharge, BoundCombo};
use crate::engine::effects::Script;

impl BoundCombo<'_> {
    /// 连击拥有起手绑定。开场、各次选段和尾击可在各自脚本中重选，返回时恢复外层目标。
    fn run_part<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        actor: UnitId,
        effects: &[Effect],
        script: Script<'_>,
    ) -> Result<(), String> {
        state.with_bound_target(state.bound_target(), |state| {
            state.run_script(actor, (&self.config.ultimate).into(), effects, script)
        })
    }
}

/// 本段的合法按钮和自动偏好同时派生。偏好只能在现有按钮之间切换。
pub(super) struct SequenceOptions {
    first: ActionId,
    second: Option<ActionId>,
    prefer_second: bool,
}

impl SequenceOptions {
    pub(super) fn actions(&self) -> impl Iterator<Item = ActionId> {
        std::iter::once(self.first).chain(self.second)
    }

    fn select(&self, choice: Option<ActionId>) -> Result<ActionId, String> {
        if let Some(id) = choice {
            return self
                .actions()
                .find(|&candidate| id == candidate)
                .ok_or_else(|| "invalid sequence choice".into());
        }
        Ok(self
            .second
            .filter(|_| self.prefer_second)
            .unwrap_or(self.first))
    }
}

impl<'a> ActionTable<'a> {
    /// 只在可重复的战技进入连续操作，首招选普攻或终演时按普通回合结算。
    pub(super) fn breath_sequence(&self, id: ActionId) -> Option<BoundBreath<'a>> {
        self.choices.breath.filter(|r| r.breath == id)
    }

    /// 返回当前终结技的定目标连击配置，普通动作与独立追击不进入子动作选择。
    pub(super) fn combo(&self, id: ActionId) -> Option<BoundCombo<'a>> {
        self.choices.combo.filter(|r| r.ultimate == id)
    }

    pub(super) fn charge_sequence(&self, id: ActionId) -> Option<BoundCharge<'a>> {
        self.choices.charge.filter(|r| r.ultimate == id)
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 读取当前忆灵与主人共享的施放条件。主人资源优先于生命阈值。
    pub(super) fn breath_skill(&self, actor: UnitId, rule: BoundBreath<'a>) -> ActionId {
        let unit = &self.units[actor];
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
        let table = self.action_table(actor);
        let Some(rule) = table.choices.breath else {
            return true;
        };
        if rule.claw == id {
            return self.can_end_breath(actor, rule);
        }
        table.get(id).kind != ActionKind::Skill || self.breath_skill(actor, rule) == id
    }

    pub(super) fn sequence_options(
        &self,
        segment: Segment,
    ) -> Result<Option<SequenceOptions>, String> {
        let actor = segment.actor;
        let table = self.action_table(actor);
        let action = segment.action;
        let options = if let Some(rule) = table.combo(action) {
            SequenceOptions {
                first: rule.broken,
                second: Some(rule.intact),
                prefer_second: self
                    .bound_target()
                    .is_none_or(|i| !self.units[i].toughness_broken),
            }
        } else if let Some(rule) = table.breath_sequence(action) {
            SequenceOptions {
                first: self.breath_skill(actor, rule),
                second: self.can_end_breath(actor, rule).then_some(rule.claw),
                prefer_second: false,
            }
        } else if let Some(rule) = table.charge_sequence(action) {
            let energy = self.sequence_value(actor, rule.config.resource)?;
            SequenceOptions {
                first: rule.charge,
                second: (energy > 0.).then_some(rule.release),
                prefer_second: energy >= f64::from(rule.config.release_at),
            }
        } else {
            return Ok(None);
        };
        Ok(Some(options))
    }

    /// 子动作复用外层吐息的攻击帧。
    pub(super) fn advance_breath(
        &mut self,
        mut segment: Segment,
        selected: ActionId,
    ) -> Result<(), String> {
        let actor = segment.actor;
        let table = self.action_table(actor);
        let skill = table.get(segment.action);
        let child = table.get(selected);
        self.apply_combo_segment(actor, (&skill.id).into(), &child.effects)?;
        if selected == segment.action
            && self.cast_is_current()
            && self.units[actor].alive()
            && self.has_selectable_enemy(actor)
        {
            segment.index += 1;
            self.segment = Some(segment);
            return Ok(());
        }
        self.finish_action(actor, skill, None)
    }

    pub(in crate::engine) fn choosing_sequence(&self) -> bool {
        self.segment.is_some_and(|s| {
            let table = self.action_table(s.actor);
            table.charge_sequence(s.action).is_some()
                || table.combo(s.action).is_some()
                || table.breath_sequence(s.action).is_some()
        })
    }

    pub(super) fn sequence_value(
        &self,
        actor: UnitId,
        id: crate::variables::VariableId,
    ) -> Result<f64, String> {
        Ok(self.units[actor]
            .dynamic_values
            .get_local(id)?
            .unwrap_or_default())
    }

    /// 终结技只消费一次施放授权。连击保留起手绑定，蓄力和分段动作在各自节点选人。
    pub(super) fn cast_ultimate(&mut self, cast: AuthorizedCast<'a>) -> Result<CastStart, String> {
        let actor = cast.actor;
        let action = cast.source.slot().ok_or("missing ultimate action")?;
        let table = self.action_table(actor);
        let skill = cast.definition;
        let combo = table.combo(action);
        let sequence = combo.is_some() || table.charge_sequence(action).is_some();
        let offset = if sequence {
            0
        } else if let Some(first) = skill.next_target_segment(0) {
            first
        } else {
            return self.cast_slot(cast);
        };
        let segment = Segment {
            actor,
            action,
            offset,
            index: 1,
            turn: None,
        };
        let start = self.try_begin_action(cast)?;
        if matches!(start, CastStart::Started) {
            if let Some(rule) = combo {
                rule.run_part(self, actor, &skill.effects, Script::Sequence)?;
                self.advance_combo(segment, rule)?;
            } else if sequence {
                self.apply_effects(actor, (&skill.id).into(), &skill.effects)?;
                self.advance_sequence(segment)?;
            } else {
                self.advance_segments(segment, None)?;
            }
        }
        Ok(start)
    }

    pub(in crate::engine) fn resume_sequence(
        &mut self,
        choice: Option<ActionId>,
    ) -> Result<(), String> {
        let mut segment = self.segment.ok_or("missing sequence")?;
        let id = self
            .sequence_options(segment)?
            .ok_or("missing sequence rule")?
            .select(choice)?;
        self.segment = None;
        let actor = segment.actor;
        let table = self.action_table(actor);
        if table.breath_sequence(segment.action).is_some() {
            return self.advance_breath(segment, id);
        }
        if let Some(rule) = table.combo(segment.action) {
            let child = table.get(id);
            let before = self.sequence_value(actor, rule.config.remaining)?;
            rule.run_part(self, actor, &child.effects, Script::Combo)?;
            if self.cast_is_current()
                && self.sequence_value(actor, rule.config.remaining)? >= before
            {
                return Err(format!("combo action {} consumed no segment", child.id));
            }
            segment.index += 1;
            return self.advance_combo(segment, rule);
        }
        let rule = table
            .charge_sequence(segment.action)
            .ok_or("missing sequence rule")?;
        self.apply_sequence_action(actor, rule, id)?;
        segment.index += 1;
        self.advance_sequence(segment)
    }

    fn apply_sequence_action(
        &mut self,
        actor: UnitId,
        rule: BoundCharge<'a>,
        index: ActionId,
    ) -> Result<(), String> {
        let remaining = self.sequence_value(actor, rule.config.remaining)?;
        let energy = self.sequence_value(actor, rule.config.resource)?;

        let child = self.action_table(actor).get(index);
        self.apply_effects(actor, (&rule.config.ultimate).into(), &child.effects)?;
        if !self.cast_is_current() || !self.units[actor].alive() {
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

    /// 主目标退场时保留原绑定，不把剩余攻击移给下一位敌人。
    fn advance_combo(&mut self, segment: Segment, rule: BoundCombo<'a>) -> Result<(), String> {
        let actor = segment.actor;
        let skill = self.action_table(actor).get(segment.action);
        if self.cast_is_current()
            && self.units[actor].alive()
            && self
                .bound_target()
                .is_some_and(|i| self.is_primary_enemy(actor, i))
        {
            if self.sequence_value(actor, rule.config.remaining)? > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            rule.run_part(self, actor, &rule.config.finish, Script::Combo)?;
        }
        self.finish_action(actor, skill, None)
    }

    fn advance_sequence(&mut self, segment: Segment) -> Result<(), String> {
        let actor = segment.actor;
        let table = self.action_table(actor);
        let rule = table
            .charge_sequence(segment.action)
            .ok_or("missing sequence rule")?;
        let skill = table.get(segment.action);
        if self.cast_is_current() && self.units[actor].alive() && self.has_selectable_enemy(actor) {
            if self.sequence_value(actor, rule.config.remaining)? > 0. {
                self.segment = Some(segment);
                return Ok(());
            }
            if self.sequence_value(actor, rule.config.resource)? > 0. {
                self.apply_sequence_action(actor, rule, rule.release)?;
            }
        }
        if self.cast_is_current() {
            self.apply_attack_effects(actor, (&skill.id).into(), &rule.config.finish)?;
        }
        self.finish_action(actor, skill, None)
    }
}
