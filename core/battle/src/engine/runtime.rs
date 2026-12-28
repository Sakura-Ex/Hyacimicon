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
    pub(super) fn clears_roster(&self, actor: UnitId, key: ModifierId) -> bool {
        self.modifier_index.designation == Some(key)
            && self
                .input
                .mechanics
                .finale
                .as_ref()
                .is_some_and(|f| f.owner == self.units[actor.index()].spec.rule_id)
    }

    /// 动作槽只在本次施放者的当前表中有效。
    pub(super) fn selection(&self, actor: UnitId, id: ActionId) -> &action::Selection<'a> {
        &self.units[actor.index()].spec.actions.choices.selections[id.0]
    }
    fn front_only(&self, actor: UnitId, id: ActionId) -> bool {
        let selection = self.selection(actor, id);
        selection.ally.is_some_and(|rule| rule.front_only)
            || (selection.friendly
                && self.units[actor.index()].position == Some(BattlePosition::Beyond)
                && self.memosprite_owner(actor).is_some())
    }

    pub(super) fn accepts_primary(&self, actor: UnitId, id: ActionId, target: UnitId) -> bool {
        let selection = self.selection(actor, id);
        if let Some(mark) = selection.required_enemy_mark {
            let caster = &self.units[actor.index()];
            return caster.ally != self.units[target.index()].ally
                && self.selectable_for(actor, target, Some(caster.spec.actions.get(id).kind))
                && self.units[target.index()].modifiers.has_source(mark, actor);
        }
        let front_only = self.front_only(actor, id);
        if front_only && !self.units[target.index()].on_row(BattleRow::Front) {
            return false;
        }
        if selection.designation.is_some()
            || selection.ally.is_some_and(|rule| rule.other_character)
        {
            return self.other_ally(actor, target);
        }
        if selection.ally.is_some_and(|rule| rule.merge_memosprite)
            && self.memosprite_owner(target).is_some_and(|owner| {
                self.selectable(actor, owner)
                    && (!front_only || self.units[owner.index()].on_row(BattleRow::Front))
            })
        {
            return false;
        }
        if front_only {
            return self.units[target.index()].ally
                && (self.units[actor.index()].position != Some(BattlePosition::Beyond)
                    || self.is_participating_character(target))
                && self.selectable(actor, target);
        }
        true
    }

    fn other_ally(&self, actor: UnitId, target: UnitId) -> bool {
        target != actor && self.is_participating_character(target) && self.selectable(actor, target)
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
        let rules = &self.input.mechanics.action_replacements;
        if !rules.is_empty() && matches!(action.kind, ActionKind::Basic | ActionKind::Skill) {
            let unit = &self.units[actor.index()];
            let active = unit.modifiers.instances.iter().find_map(|mark| {
                rules
                    .get(self.modifier_index[mark.state.id].name)
                    .filter(|names| {
                        table
                            .iter()
                            .any(|a| a.kind == action.kind && names.contains(&a.id))
                    })
            });
            if let Some(names) = active {
                if !names.contains(&action.id) {
                    return false;
                }
            } else if rules.values().any(|names| names.contains(&action.id)) {
                return false;
            }
        }
        let allowed = self.action_modifier_allows(actor, id)
            && self.breath_allows(actor, id)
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
        let selection = self.selection(actor, id);
        if selection.required_enemy_mark.is_some() {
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

    /// 返回当前动作可选的首个已标记敌人，手动和自动选人共用资格判断。
    pub(super) fn marked_enemy(&self, actor: UnitId, id: ActionId) -> Option<UnitId> {
        self.field
            .side(!self.units[actor.index()].ally)
            .iter()
            .copied()
            .find(|&i| self.accepts_primary(actor, id, i))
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
            let id = EventId::Timer {
                owner: form.entity,
                key: "countdown".into(),
            };
            if self.axis_visibility(&id) == AxisVisibility::Hidden {
                return;
            }
            let speed = self.form_speed(form);
            let waiting_av = form.distance / speed;
            // 倒计时在同一时刻的其他轴之后，等同于追加后稳定排序。
            let slot = axis.partition_point(|a| a.display_av.total_cmp(&waiting_av).is_le());
            axis.insert(
                slot,
                AxisPosition {
                    id: EventId::Timer {
                        owner: self.public_ids.unit(form.entity),
                        key: "countdown".into(),
                    },
                    summon_owner: Some(self.public_ids.unit(form.owner)),
                    remaining_distance: form.distance,
                    speed,
                    waiting_av: Some(waiting_av),
                    display_av: waiting_av,
                },
            );
        }
    }
}
