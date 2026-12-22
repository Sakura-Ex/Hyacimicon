//! 角色与战斗的静态接点。动作合法性、自动偏好和主目标分别求值，
//! 手动决策和自动执行共享可选名单。这里不另存角色状态。
use super::*;
mod transformation;
pub(super) use transformation::Form;

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn open_characters(&mut self) -> Result<(), String> {
        if !self.weaving.is_empty() {
            self.weaving_open()?;
        }
        Ok(())
    }

    pub(super) fn character_attribute(&self, actor: usize, stat: Attribute) -> f64 {
        let mut bonus = if self.weaving.is_empty() {
            0.
        } else {
            self.weaving_attribute(actor, stat)
        };
        if matches!(stat, Attribute::CritDamage | Attribute::Elation) {
            bonus += self.emanator_bonus(actor, stat);
        }
        bonus + self.performer_attribute(actor, stat) + self.wolf_attribute(actor, stat)
    }

    pub(super) fn status_immune(&self, actor: usize, kind: StatusKind) -> bool {
        self.units[actor].modifiers.immune(kind)
            || self.weaving_immune(actor, kind)
            || SilverWolf999::immune(kind, || self.wolf_transformed(actor))
            || (kind == StatusKind::Control && self.transformed(actor))
    }

    pub(super) fn clears_roster(&self, actor: usize, id: &str) -> bool {
        self.input
            .mechanics
            .aha
            .as_ref()
            .is_some_and(|s| s.clears_roster(self.units[actor].spec.id, id))
    }

    fn ally_choice(&self, actor: usize, action: &Action) -> Option<&'a AhaBuild> {
        self.input
            .mechanics
            .aha
            .as_ref()?
            .designation(self.units[actor].spec.id, action)
    }

    pub(super) fn accepts_primary(&self, actor: usize, action: &Action, target: usize) -> bool {
        if self.front_weights(actor, action).is_some() {
            return self.units[target].ally
                && (self.units[actor].position != Some(BattlePosition::Beyond)
                    || self.is_participating_character(target))
                && self.units[target].on_row(BattleRow::Front)
                && self.selectable(actor, target);
        }
        self.ally_choice(actor, action).is_none() || self.other_ally(actor, target)
    }

    fn other_ally(&self, actor: usize, target: usize) -> bool {
        target != actor && self.input.is_participant(target) && self.selectable(actor, target)
    }

    fn teammates(&self, actor: usize) -> impl Iterator<Item = (usize, &str)> {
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
            .is_none_or(|(id, required)| {
                unit.modifiers.instances.iter().any(|m| m.state.id == *id) == *required
            })
    }

    pub(super) fn character_allows(&self, actor: usize, action: &Action) -> bool {
        let unit = &self.units[actor];
        self.action_modifier_allows(actor, action)
            && self.form_allows(actor, action)
            && unit
                .action_rules
                .is_none_or(|rules| (rules.allows)(&action.id, &unit.dynamic_values))
            && self
                .weaving
                .iter()
                .all(|w| w.base.allows(actor, &action.id))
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
        index: usize,
    ) -> Result<Option<usize>, String> {
        let index = self.performance_index(actor, index)?;
        let unit = &self.units[actor];
        let actions = &unit.spec.actions;
        let replacement = unit.action_rules.and_then(|r| r.moment).filter(|rule| {
            actions[index].kind == ActionKind::Elation
                && actions[index].id == rule.base
                && (rule.when)(&unit.dynamic_values)
        });
        let index = match replacement {
            Some(rule) => actions
                .iter()
                .position(|a| a.kind == ActionKind::Elation && a.id == rule.enhanced)
                .ok_or(rule.missing)?,
            None => index,
        };
        Ok(self
            .action_modifier_allows(actor, &actions[index])
            .then_some(index))
    }

    pub(super) fn automatic_choice(&self, user: Option<usize>, op: &Operation) -> bool {
        let actor = self.runtime_actor_index(op.actor);
        let unit = &self.units[actor];
        let action = &unit.spec.actions[op.action];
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
            if unit.modifiers.instances.iter().any(|m| m.state.id == *id) {
                return false;
            }
        }
        (self.weaving.is_empty() || self.weaving_auto(actor, action))
            && self
                .ally_choice(actor, action)
                .is_none_or(|b| b.auto_skill(self.sp[self.side(actor)], self.emanator().is_some()))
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
        if let Some(rule) = self.ally_choice(actor, action) {
            return rule
                .choose_ally(self.teammates(actor))
                .map(Some)
                .ok_or_else(|| "missing selectable teammate".into());
        }
        let friendly = !summon && self.targets_allies(actor, action);
        let preferred = if friendly {
            self.preferred_ally(actor, action)?
        } else if !summon && self.units[actor].ally {
            self.preferred_enemy(actor, action)
        } else {
            None
        };
        Ok(preferred
            .or_else(|| self.weaving_target(actor, action))
            .or_else(|| self.lowest_hp_target(actor, friendly == self.units[actor].ally)))
    }

    /// 独立轴和传统召唤物也会形成行动边界，不占角色本人连续行动次数。
    pub(super) fn character_before(&mut self, actor: Option<usize>, ally: bool) {
        for w in &mut self.weaving {
            w.before(actor, ally);
        }
    }

    pub(super) fn character_cast(&mut self, actor: usize, action: &Action) -> Result<(), String> {
        if self.current_summon.is_none() {
            self.performer_event(
                actor,
                &action.id,
                super::performers::Event::Cast(action.kind),
            )?;
            self.wolf_cast(actor, action)?;
        }
        if !self.weaving.is_empty() && self.current_summon.is_none() {
            self.weaving_cast(actor, action)?;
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
            self.weaving_end(actor, action, unit)?;
            if unit {
                self.performer_event(
                    actor,
                    &action.id,
                    super::performers::Event::ActionEnd(action.kind),
                )?;
            }
            if unit && !self.input.mechanics.currency_wars.is_empty() {
                self.try_currency_wars_combo(actor, action)?;
            }
        } else {
            for dance in self.weaving.iter_mut().filter_map(|w| w.dance.as_mut()) {
                dance.after_action();
            }
        }
        Ok(())
    }

    pub(super) fn project_characters(&self, units: &mut [UnitResult]) {
        self.weaving_snapshot(units);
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
        for w in &self.weaving {
            let owner = w.base.owner();
            if self.units[owner].absent {
                continue;
            }
            if let Some((waiting_av, speed)) = w.base.countdown(self.timeline.now) {
                axis.push(AxisPosition {
                    id: format!("{}/countdown", self.units[owner].spec.id),
                    summon_owner: None,
                    remaining_distance: waiting_av * speed,
                    speed,
                    waiting_av,
                });
            }
        }
    }
}
