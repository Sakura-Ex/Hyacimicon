//! 角色与战斗的静态接点。校验动作和主目标，为内置自动战斗提供候选。
use super::performers::{ActionEnd, Cast};
use super::*;
mod transformation;
pub(super) use transformation::{Form, FormActions};

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn character_attribute(&self, actor: UnitId, stat: Attribute) -> f64 {
        let mut bonus = if self.companions.is_empty() {
            0.
        } else {
            self.companions.attribute(
                actor,
                stat,
                |owner| self.units[owner].alive(),
                |owner| self.base_speed(owner),
                |i| self.axes[self.primary(i)].speed,
            )
        };
        if matches!(stat, Attribute::CritDamage | Attribute::Elation) {
            bonus += self.emanator_bonus(actor, stat);
        }
        self.performer_attribute(actor, stat, bonus)
    }

    pub(super) fn status_immune(&self, actor: UnitId, kind: StatusKind) -> bool {
        self.units[actor].modifiers.immune(kind)
            || self.companions.immune(actor, kind)
            || self
                .listeners
                .performers
                .personal(actor)
                .immune
                .is_some_and(|check| check(kind, &self.units[actor]))
            || (kind == StatusKind::Control && self.transformed(actor))
    }

    /// 指定状态重新分配时清理原队员身上的标记，包括暂时不可选的队员。
    pub(super) fn clears_roster(&self, actor: UnitId, key: ModifierId) -> bool {
        self.modifier_index.designation == Some(key)
            && self
                .rules()
                .finale
                .as_ref()
                .is_some_and(|f| f.owner == self.rule_id(actor))
    }

    /// 动作槽只在本次施放者的当前表中有效。
    pub(super) fn selection(&self, actor: UnitId, id: ActionId) -> &action::Selection<'a> {
        &self.units[actor].spec.actions.choices.selections[id.0]
    }
    /// 按参战顺序列出其余可选队员，排除召唤物和独立事件。
    pub(super) fn teammates(&self, actor: UnitId) -> impl Iterator<Item = (UnitId, UnitId)> + '_ {
        self.living_participants()
            .filter(move |&i| i != actor && self.selectable(actor, i))
            .map(|i| (i, self.rule_id(i)))
    }

    fn action_modifier_allows(&self, actor: UnitId, id: ActionId) -> bool {
        let unit = &self.units[actor];
        self.selection(actor, id)
            .requirement
            .is_none_or(|(key, required)| unit.modifiers.contains(key) == required)
    }
    pub(super) fn character_allows(&self, actor: UnitId, id: ActionId) -> bool {
        let unit = &self.units[actor];
        let table = &unit.spec.actions;
        let action = table.get(id);
        let rules = &self.rules().action_replacements;
        if !rules.is_empty() && matches!(action.kind, ActionKind::Basic | ActionKind::Skill) {
            let active = unit.modifiers.instances.iter().find_map(|mark| {
                rules
                    .get(self.modifier_index[mark.state.id].name)
                    .filter(|names| {
                        table
                            .iter()
                            .any(|a| a.kind == action.kind && names.contains(&a.id))
                    })
            });
            let replaced = active.map_or_else(
                || rules.values().any(|names| names.contains(&action.id)),
                |names| !names.contains(&action.id),
            );
            if replaced {
                return false;
            }
        }
        let selection = self.selection(actor, id);
        let performers = &self.listeners.performers;
        let allowed = self.action_modifier_allows(actor, id)
            && self.breath_allows(actor, id)
            && selection.form_checks.is_none_or(|checks| {
                checks
                    .iter()
                    .all(|c| matches!(self.condition(actor, c), Ok(true)))
            })
            && performers
                .personal(actor)
                .allows
                .is_none_or(|check| check(&action.id, unit))
            && self.companions.allows(actor, &action.id);
        if selection.required_enemy_mark.is_some()
            || (selection.targets.primary
                && !self.targets_allies(actor, id)
                && action.next_target_segment(0).is_none())
        {
            return allowed && self.marked_enemy(actor, id).is_some();
        }
        let needs_target = selection.designation.is_some()
            || selection.ally.is_some_and(|rule| rule.other_character)
            || self.front_only(actor, id);
        allowed
            && (!needs_target
                || self
                    .living_allies()
                    .any(|i| self.accepts_primary(actor, id, i)))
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
        id: ActionId,
        primary: Option<UnitId>,
    ) -> Result<Option<UnitId>, String> {
        if self.selection(actor, id).required_enemy_mark.is_some() {
            return primary
                .map_or_else(
                    || self.marked_enemy(actor, id),
                    |i| self.accepts_primary(actor, id, i).then_some(i),
                )
                .map(Some)
                .ok_or_else(|| "missing selectable marked enemy".into());
        }
        if let Some(i) = primary {
            if !self.accepts_primary(actor, id, i) {
                return Err("invalid primary teammate".into());
            }
            return Ok(Some(i));
        }
        self.default_primary(actor, id)
    }

    pub(super) fn character_cast(&mut self, actor: UnitId, action: &Action) -> Result<(), String> {
        if self.current_summon.is_none() {
            let origin = (&action.id).into();
            self.performer_event(actor, origin, Cast(action.kind))?;
            self.unit_event(Some(origin), Cast(action.kind), Some(actor))?;
            if !self.companions.is_empty() {
                Links::dispatch(self, LinkEvent::Cast(actor, action))?;
            }
        }
        Ok(())
    }

    pub(super) fn character_end(
        &mut self,
        actor: UnitId,
        action: &Action,
        unit: bool,
    ) -> Result<(), String> {
        if unit && action.kind == ActionKind::Ultimate {
            self.enter_form(actor, &action.id)?;
        }
        Links::dispatch(self, LinkEvent::End(actor, action, unit))?;
        if unit {
            self.performer_event(actor, (&action.id).into(), ActionEnd(action.kind))?;
            if !self.rules().currency_wars.is_empty() {
                self.try_currency_wars_combo(actor, action)?;
            }
        }
        Ok(())
    }

    pub(super) fn project_countdowns(&self, axis: &mut Vec<AxisPosition>) {
        if let Some(form) = &self.form {
            let id = EventId::Timer {
                owner: form.entity,
                key: "countdown".into(),
            };
            if self.axis_visibility(&id) == AxisVisibility::Hidden {
                return;
            }
            let speed = self.form_speed(form);
            let waiting_av = form.distance / speed;
            // 倒计时追加在最后，稳定排序时排在同刻其他轴之后。
            axis.push(AxisPosition {
                id: self.public_ids.axis(&id),
                summon_owner: Some(self.public_ids.unit(form.owner)),
                remaining_distance: form.distance,
                speed,
                waiting_av: Some(waiting_av),
                display_av: waiting_av,
            });
        }
    }
}
