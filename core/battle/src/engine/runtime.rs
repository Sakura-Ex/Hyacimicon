//! 动作合法性、自动偏好和主目标分别求值，手动决策和自动执行共享可选名单。
use super::*;
mod transformation;
pub(super) use transformation::{Form, FormActions};

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn status_immune(&self, actor: usize, kind: StatusKind) -> bool {
        self.units[actor].modifiers.immune(kind)
            || (kind == StatusKind::Control && self.transformed(actor))
    }

    pub(super) fn accepts_primary(&self, actor: usize, action: &Action, target: usize) -> bool {
        if self.front_weights(actor, action).is_some() {
            return self.units[target].ally
                && (self.units[actor].position != Some(BattlePosition::Beyond)
                    || self.is_participating_character(target))
                && self.units[target].on_row(BattleRow::Front)
                && self.selectable(actor, target);
        }
        true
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
        self.action_modifier_allows(actor, action)
            && self.form_allows(actor, action)
            && (self.front_weights(actor, action).is_none()
                || self
                    .living_allies()
                    .any(|i| self.accepts_primary(actor, action, i)))
    }

    pub(super) fn automatic_choice(&self, user: Option<usize>, op: &BoundOperation) -> bool {
        let actor = self.runtime_actor_index(op.actor);
        let unit = &self.units[actor];
        let action = unit.spec.actions.get(op.action);
        if self
            .basic_enhancement(actor)
            .is_some_and(|rule| action.id == rule.cancel)
            || !self.auto_assist(user, actor, action)
        {
            return false;
        }
        if let Some(id) = self
            .input
            .mechanics
            .auto_skip_with_modifier
            .get(unit.spec.id)
            .and_then(|actions| actions.get(&action.id))
        {
            if self.modifier_index.has(&unit.modifiers, id) {
                return false;
            }
        }
        true
    }

    pub(super) fn bind_primary(
        &self,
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
        let friendly = !summon && self.targets_allies(actor, action);
        let preferred = if friendly {
            self.preferred_ally(actor, action)?
        } else if !summon && self.units[actor].ally {
            self.preferred_enemy(actor, action)
        } else {
            None
        };
        Ok(preferred.or_else(|| self.lowest_hp_target(actor, friendly == self.units[actor].ally)))
    }

    /// 独立轴和传统召唤物也会形成行动边界，不占角色本人连续行动次数。
    pub(super) fn character_end(
        &mut self,
        (actor, action, unit): (usize, &Action, bool),
    ) -> Result<(), String> {
        if unit && action.kind == ActionKind::Ultimate {
            self.enter_form(actor, &action.id)?;
        }
        if unit && !self.input.mechanics.currency_wars.is_empty() {
            self.try_currency_wars_combo(actor, action)?;
        }
        Ok(())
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
