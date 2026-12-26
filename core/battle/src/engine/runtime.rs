//! 角色与战斗的静态接点。校验动作和主目标，为内置自动战斗提供候选。
use super::*;
mod transformation;
pub(super) use transformation::{Form, FormActions};

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn character_attribute(&self, actor: UnitId, stat: Attribute) -> f64 {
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

    pub(super) fn status_immune(&self, actor: UnitId, kind: StatusKind) -> bool {
        if self.units[actor.index()].modifiers.immune(kind) {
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
    pub(super) fn clears_roster(&self, actor: UnitId, id: &str) -> bool {
        self.input
            .mechanics
            .finale
            .as_ref()
            .filter(|f| f.owner == self.units[actor.index()].spec.rule_id)
            .and_then(|f| f.designation.as_ref())
            .is_some_and(|rule| rule.status == id)
    }

    /// 施放者与动作编号均匹配时，手动选人和自动选人共用同一条指定规则。
    pub(super) fn ally_choice(
        &self,
        actor: UnitId,
        action: &Action,
    ) -> Option<&'a DesignationRules> {
        self.input
            .mechanics
            .finale
            .as_ref()
            .filter(|f| f.owner == self.units[actor.index()].spec.rule_id)?
            .designation
            .as_ref()
            .filter(|rule| rule.action == action.id)
    }

    /// 按参战实例和动作查找额外选友约束。
    pub(super) fn ally_action_rule(
        &self,
        actor: UnitId,
        action: &Action,
    ) -> Option<&'a AllyActionRule> {
        self.input
            .mechanics
            .ally_action_rules
            .get(&self.units[actor.index()].spec.rule_id)?
            .get(&action.id)
    }

    pub(super) fn accepts_primary(&self, actor: UnitId, action: &Action, target: UnitId) -> bool {
        if self
            .ally_action_rule(actor, action)
            .is_some_and(|rule| rule.merge_memosprite)
            && self.memosprite_owner(target).is_some_and(|owner| {
                self.selectable(actor, owner)
                    && (self.front_weights(actor, action).is_none()
                        || self.units[owner.index()].on_row(BattleRow::Front))
            })
        {
            return false;
        }
        if self.front_weights(actor, action).is_some() {
            return self.units[target.index()].ally
                && (self.units[actor.index()].position != Some(BattlePosition::Beyond)
                    || self.is_participating_character(target))
                && self.units[target.index()].on_row(BattleRow::Front)
                && self.selectable(actor, target);
        }
        if self.ally_choice(actor, action).is_some() {
            return self.other_ally(actor, target);
        }
        true
    }

    fn other_ally(&self, actor: UnitId, target: UnitId) -> bool {
        target != actor
            && self
                .roster_position(target)
                .is_some_and(|index| self.input.is_participant(index))
            && self.selectable(actor, target)
    }

    /// 按参战顺序列出其余可选队员，排除召唤物和独立事件。
    pub(super) fn teammates(&self, actor: UnitId) -> impl Iterator<Item = (UnitId, UnitId)> + '_ {
        self.living_participants()
            .filter(move |&i| i != actor && self.selectable(actor, i))
            .map(|i| (i, self.units[i.index()].spec.rule_id))
    }

    fn action_modifier_allows(&self, actor: UnitId, id: ActionId) -> bool {
        let unit = &self.units[actor.index()];
        unit.spec.actions.choices.selections[id.0]
            .requirement
            .is_none_or(|(key, required)| unit.modifiers.contains(key) == required)
    }
    pub(super) fn character_allows(&self, actor: UnitId, id: ActionId) -> bool {
        let table = &self.units[actor.index()].spec.actions;
        let action = table.get(id);
        let allowed = self.action_modifier_allows(actor, id)
            && self.breath_allows(actor, action)
            && table.choices.selections[id.0]
                .form_checks
                .is_none_or(|checks| {
                    checks
                        .iter()
                        .all(|c| matches!(self.condition(actor, c), Ok(true)))
                })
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
        actor: UnitId,
        index: ActionId,
    ) -> Result<Option<ActionId>, String> {
        let index = self.performance_index(actor, index)?;
        Ok(self.action_modifier_allows(actor, index).then_some(index))
    }

    pub(super) fn bind_primary(
        &mut self,
        actor: UnitId,
        action: &Action,
        primary: Option<UnitId>,
        summon: bool,
    ) -> Result<Option<UnitId>, String> {
        if let Some(i) = primary {
            if !self.accepts_primary(actor, action, i) {
                return Err("invalid primary teammate".into());
            }
            return Ok(Some(i));
        }
        self.default_primary(actor, action, summon)
    }

    /// 独立轴和传统召唤物也会形成行动边界，不占角色本人连续行动次数。
    pub(super) fn character_before(&mut self, actor: Option<UnitId>, ally: bool) {
        self.companions.before(actor, ally);
    }

    pub(super) fn character_cast(&mut self, actor: UnitId, action: &Action) -> Result<(), String> {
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
        cast: Option<(UnitId, &Action, bool)>,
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
                id: EventId::Timer {
                    owner: self.public_ids.unit(form.entity),
                    key: "countdown".into(),
                },
                summon_owner: Some(self.public_ids.unit(form.owner)),
                remaining_distance: form.distance,
                speed,
                waiting_av: form.distance / speed,
            });
        }
    }
}
