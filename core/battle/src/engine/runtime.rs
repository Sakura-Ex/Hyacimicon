//! 角色与战斗的静态接点。校验动作和主目标，为内置自动战斗提供候选。
use super::performers::{ActionEnd, Cast};
use super::*;
mod transformation;
pub(super) use transformation::{Form, FormActions};

/// 原生响应按这里的顺序逐项结算。任务只描述要通知谁，执行资格由派发入口复查。
#[derive(Clone, Copy)]
enum CharacterHook {
    PerformerCast,
    UnitCast,
    LinkCast,
    Form,
    LinkEnd { unit: bool },
    PerformerEnd,
    Combo,
}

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

    fn action_modifier_allows(&self, actor: UnitId, id: ActionId) -> bool {
        let unit = &self.units[actor];
        self.selection(actor, id)
            .requirement
            .is_none_or(|(key, required)| unit.modifiers.contains(key) == required)
    }

    /// 动作替换、状态限制和起手目标先排除当前不可选的招式，再读取该招的实时条件。
    pub(super) fn character_allows(&self, actor: UnitId, id: ActionId) -> Result<bool, String> {
        let unit = &self.units[actor];
        let table = &unit.spec.actions;
        let action = table.get(id);
        let rules = &self.rules().action_replacements;
        if !rules.is_empty() && action.kind.is_turn_action() {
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
                return Ok(false);
            }
        }
        let allowed = self.action_modifier_allows(actor, id)
            && self
                .listeners
                .performers
                .personal(actor)
                .allows
                .is_none_or(|check| check(&action.id, unit))
            && self.companions.allows(actor, &action.id)
            && self.opening_targets_available(actor, id)
            && self.breath_allows(actor, id)?;
        if !allowed {
            return Ok(false);
        }
        match self.selection(actor, id).form_checks {
            Some(checks) => self.form_conditions_met(actor, id, "required", checks),
            None => Ok(true),
        }
    }

    /// 资格与自动优先级都按声明顺序短路。保留失败的动作、条件位置和底层原因。
    pub(super) fn form_conditions_met(
        &self,
        actor: UnitId,
        id: ActionId,
        list: &'static str,
        checks: &[Condition],
    ) -> Result<bool, String> {
        for (index, check) in checks.iter().enumerate() {
            let passes = self.condition(actor, check).map_err(|error| {
                let action = &self.action_table(actor).get(id).id;
                format!(
                    "form {actor:?} action {action:?} {list} condition {}: {error}",
                    index + 1
                )
            })?;
            if !passes {
                return Ok(false);
            }
        }
        Ok(true)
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

    pub(super) fn character_cast(&mut self, actor: UnitId, action: &Action) -> Result<(), String> {
        use CharacterHook::*;
        if self.current_summon.is_some() {
            return Ok(());
        }
        self.character_hooks(actor, action, &[PerformerCast, UnitCast, LinkCast])
    }

    pub(super) fn character_end(
        &mut self,
        actor: UnitId,
        action: &Action,
        unit: bool,
    ) -> Result<(), String> {
        use CharacterHook::*;
        if unit {
            self.character_hooks(
                actor,
                action,
                &[Form, LinkEnd { unit }, PerformerEnd, Combo],
            )
        } else {
            self.character_hooks(actor, action, &[LinkEnd { unit }])
        }
    }

    fn character_hooks(
        &mut self,
        actor: UnitId,
        action: &Action,
        hooks: &[CharacterHook],
    ) -> Result<(), String> {
        use CharacterHook::*;
        let origin = (&action.id).into();
        for &hook in hooks {
            if !self.cast_is_current() {
                // 变身、换命或撤场后仍须结清开始事件建立的临时联动记录。
                if matches!(hook, LinkEnd { .. }) {
                    self.companions.after_action();
                }
                continue;
            }
            match hook {
                PerformerCast => self.performer_event(actor, origin, Cast(action.kind))?,
                UnitCast => self.unit_event(Some(origin), Cast(action.kind), Some(actor))?,
                LinkCast => Links::dispatch(self, LinkEvent::Cast(actor, action))?,
                Form => {
                    if action.kind == ActionKind::Ultimate {
                        self.enter_form(actor, &action.id)?;
                    }
                }
                LinkEnd { unit } => Links::dispatch(self, LinkEvent::End(actor, action, unit))?,
                PerformerEnd => self.performer_event(actor, origin, ActionEnd(action.kind))?,
                Combo => {
                    if !self.rules().currency_wars.is_empty() {
                        self.try_currency_wars_combo(actor, action)?;
                    }
                }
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
            let waiting_av = form.schedule.distance() / speed;
            // 倒计时追加在最后，稳定排序时排在同刻其他轴之后。
            axis.push(AxisPosition {
                id: self.public_ids.axis(&id),
                summon_owner: Some(self.public_ids.unit(form.owner)),
                remaining_distance: form.schedule.distance(),
                speed,
                waiting_av: Some(waiting_av),
                display_av: waiting_av,
            });
        }
    }
}
