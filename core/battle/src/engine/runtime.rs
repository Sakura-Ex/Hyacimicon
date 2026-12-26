//! 角色与战斗的静态接点。校验动作和主目标，为内置自动战斗提供候选。
use super::*;
mod transformation;
pub(super) use transformation::{Form, FormActions};

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn character_attribute(&self, actor: usize, stat: Attribute) -> f64 {
        let mut bonus = if self.companions.is_empty() {
            0.
        } else {
            self.companion_attribute(actor, stat)
        };
        if matches!(stat, Attribute::CritDamage | Attribute::Elation) {
            bonus += self.emanator_bonus(actor, stat);
        }
        self.performer_attribute(actor, stat, bonus)
    }

    pub(super) fn status_immune(&self, actor: usize, kind: StatusKind) -> bool {
        if self.units[actor].modifiers.immune(kind) {
            return true;
        }
        if self.companion_immune(actor, kind) {
            return true;
        }
        self.listeners
            .performers
            .immune
            .get(&actor)
            .is_some_and(|check| check(kind, &self.performer_values(actor)))
            || (kind == StatusKind::Control && self.transformed(actor))
    }

    /// 指定状态重新分配时清理原队员身上的标记，包括暂时不可选的队员。
    pub(super) fn clears_roster(&self, actor: usize, id: &str) -> bool {
        self.input
            .mechanics
            .finale
            .as_ref()
            .filter(|f| f.owner == self.units[actor].spec.id)
            .and_then(|f| f.designation.as_ref())
            .is_some_and(|rule| rule.status == id)
    }

    /// 施放者与动作编号均匹配时，手动选人和自动选人共用同一条指定规则。
    pub(super) fn ally_choice(
        &self,
        actor: usize,
        action: &Action,
    ) -> Option<&'a DesignationRules> {
        self.input
            .mechanics
            .finale
            .as_ref()
            .filter(|f| f.owner == self.units[actor].spec.id)?
            .designation
            .as_ref()
            .filter(|rule| rule.action == action.id)
    }

    /// 按参战实例和动作查找额外选友约束。
    pub(super) fn ally_action_rule(
        &self,
        actor: usize,
        action: &Action,
    ) -> Option<&'a AllyActionRule> {
        self.input
            .mechanics
            .ally_action_rules
            .get(self.units[actor].spec.id)?
            .get(&action.id)
    }

    pub(super) fn accepts_primary(&self, actor: usize, action: &Action, target: usize) -> bool {
        if self
            .ally_action_rule(actor, action)
            .is_some_and(|rule| rule.merge_memosprite)
            && self.memosprite_owner(target).is_some_and(|owner| {
                self.selectable(actor, owner)
                    && (self.front_weights(actor, action).is_none()
                        || self.units[owner].on_row(BattleRow::Front))
            })
        {
            return false;
        }
        if self.front_weights(actor, action).is_some() {
            return self.units[target].ally
                && (self.units[actor].position != Some(BattlePosition::Beyond)
                    || self.is_participating_character(target))
                && self.units[target].on_row(BattleRow::Front)
                && self.selectable(actor, target);
        }
        if self.ally_choice(actor, action).is_some() {
            return self.other_ally(actor, target);
        }
        true
    }

    fn other_ally(&self, actor: usize, target: usize) -> bool {
        target != actor && self.input.is_participant(target) && self.selectable(actor, target)
    }

    /// 按参战顺序列出其余可选队员，排除召唤物和独立事件。
    pub(super) fn teammates(&self, actor: usize) -> impl Iterator<Item = (usize, &str)> {
        self.living_participants()
            .filter(move |&i| i != actor && self.selectable(actor, i))
            .map(|i| (i, self.units[i].spec.id))
    }

    fn action_modifier_allows(&self, actor: usize, action: &Action) -> bool {
        let unit = &self.units[actor];
        self.input
            .mechanics
            .action_modifier_requirements
            .get(unit.spec.id)
            .and_then(|actions| actions.get(&action.id))
            .is_none_or(|(id, required)| self.modifier_index.has(&unit.modifiers, id) == *required)
    }

    pub(super) fn character_allows(&self, actor: usize, action: &Action) -> bool {
        let allowed = self.action_modifier_allows(actor, action)
            && self.breath_allows(actor, action)
            && self.form_allows(actor, action)
            && self
                .listeners
                .performers
                .allows
                .get(&actor)
                .is_none_or(|check| check(&action.id, &self.performer_values(actor)));
        let allowed = allowed && self.companions.allows(actor, &action.id);
        allowed
            && (self.ally_choice(actor, action).is_none() || self.teammates(actor).next().is_some())
            && (self.front_weights(actor, action).is_none()
                || self
                    .living_allies()
                    .any(|i| self.accepts_primary(actor, action, i)))
    }

    /// 时刻内外都按实际欢愉技检查状态，普通选招的目标和资源条件由各自窗口处理。
    pub(super) fn moment_action(
        &self,
        actor: usize,
        index: ActionId,
    ) -> Result<Option<ActionId>, String> {
        let index = self.performance_index(actor, index)?;
        let actions = &self.units[actor].spec.actions;
        Ok(self
            .action_modifier_allows(actor, actions.get(index))
            .then_some(index))
    }

    pub(super) fn bind_primary(
        &mut self,
        actor: usize,
        action: &Action,
        primary: Option<usize>,
        summon: bool,
    ) -> Result<Option<usize>, String> {
        if let Some(i) = primary {
            if !self.accepts_primary(actor, action, i) {
                return Err("invalid primary teammate".into());
            }
            return Ok(Some(i));
        }
        self.default_primary(actor, action, summon)
    }

    /// 独立轴和传统召唤物也会形成行动边界，不占角色本人连续行动次数。
    pub(super) fn character_before(&mut self, actor: Option<usize>, ally: bool) {
        self.companions.before(actor, ally);
    }

    pub(super) fn character_cast(&mut self, actor: usize, action: &Action) -> Result<(), String> {
        if self.current_summon.is_none() {
            self.performer_event(
                actor,
                (&action.id).into(),
                super::performers::Cast(action.kind),
            )?;
            self.unit_event(
                Some((&action.id).into()),
                super::performers::Cast(action.kind),
                Some(actor),
            )?;
        }
        if !self.companions.is_empty() && self.current_summon.is_none() {
            self.companion_cast(actor, action)?;
        }
        Ok(())
    }

    pub(super) fn character_end(
        &mut self,
        cast: Option<(usize, &Action, bool)>,
    ) -> Result<(), String> {
        if let Some((actor, action, unit)) = cast {
            if unit && action.kind == ActionKind::Ultimate {
                self.enter_form(actor, &action.id)?;
            }
            self.companion_end(actor, action, unit)?;
            if unit {
                self.performer_event(
                    actor,
                    (&action.id).into(),
                    super::performers::ActionEnd(action.kind),
                )?;
            }
            if unit && !self.input.mechanics.currency_wars.is_empty() {
                self.try_currency_wars_combo(actor, action)?;
            }
        } else {
            self.companions.after_action();
        }
        Ok(())
    }

    pub(super) fn project_characters(&self, units: &mut [UnitResult]) {
        self.companion_snapshot(units);
    }

    pub(super) fn project_countdowns(&self, axis: &mut Vec<AxisPosition>) {
        if let Some(form) = &self.form {
            let speed = self.form_speed(form);
            axis.push(AxisPosition {
                id: format!("{}/countdown", self.units[form.entity].spec.id),
                summon_owner: Some(self.units[form.owner].spec.id.to_owned()),
                remaining_distance: form.distance,
                speed,
                waiting_av: form.distance / speed,
            });
        }
    }
}
