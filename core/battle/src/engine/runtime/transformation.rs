//! 独立倒计时仅推进变身回合。普通行动轴保留原有进度。
use super::*;

pub(in crate::engine) struct Form<'a> {
    pub(in crate::engine) owner: usize,
    pub(in crate::engine) rule: &'a Transformation,
    pub(in crate::engine) distance: f64,
    pub(in crate::engine) remaining: u8,
    pub(in crate::engine) lethal: bool,
    pub(in crate::engine) selecting: bool,
    finisher: usize,
    started_at: f64,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn validate_transformations(s: &Scenario) -> Result<(), String> {
        for (owner, rule) in &s.mechanics.transformations {
            let unit = s
                .allies
                .iter()
                .find(|u| u.id == *owner)
                .ok_or_else(|| format!("missing transformation owner {owner:?}"))?;
            if rule.turns == 0
                || rule.actions.is_empty()
                || !s
                    .mechanics
                    .modifier_definitions
                    .contains_key(&rule.modifier)
                || rule.remaining_resource.is_empty()
                || !(0. < rule.lethal_heal && rule.lethal_heal <= 1.)
                || !rule.speed.is_finite()
                || rule.speed <= 0.
                || !rule.speed_increment.is_finite()
                || rule.speed_increment < 0.
                || !rule.speed_cap.is_finite()
                || rule.speed_cap < rule.speed
                || !rule.speed_bonus_ratio.is_finite()
            {
                return Err(format!("invalid transformation for {owner:?}"));
            }
            for (id, _) in &rule.actions {
                if !unit
                    .actions
                    .iter()
                    .any(|a| a.id == *id && matches!(a.kind, ActionKind::Basic | ActionKind::Skill))
                {
                    return Err(format!("unknown transformation skill {owner:?}/{id:?}"));
                }
            }
            Self::follow_up_index(&unit.actions, owner, &rule.finisher, "finisher")?;
        }
        Ok(())
    }

    pub(in crate::engine) fn transformed(&self, actor: usize) -> bool {
        self.form.as_ref().is_some_and(|f| f.owner == actor)
    }

    fn transformation(&self, actor: usize) -> Option<&'a Transformation> {
        let unit = &self.units[actor];
        if !unit.ally || self.input.mechanics.transformations.is_empty() {
            return None;
        }
        self.input.mechanics.transformations.get(unit.spec.id)
    }

    pub(super) fn form_allows(&self, actor: usize, action: &Action) -> bool {
        let Some(rule) = self.transformation(actor) else {
            return true;
        };
        let active = self.transformed(actor);
        match action.kind {
            ActionKind::Ultimate if active => return false,
            ActionKind::Basic | ActionKind::Skill
                if active != rule.actions.iter().any(|(id, _)| id == &action.id) =>
            {
                return false
            }
            _ => {}
        }
        rule.required.get(&action.id).is_none_or(|checks| {
            checks
                .iter()
                .all(|c| matches!(self.condition(actor, c), Ok(true)))
        })
    }

    pub(in crate::engine) fn automatic_form_action(
        &self,
        actor: usize,
        point: DecisionPoint,
    ) -> Result<Operation, String> {
        let form = self.form.as_ref().ok_or("missing active transformation")?;
        for (id, checks) in &form.rule.actions {
            let Some(op) = self
                .turn_actions(actor, point)
                .find(|op| self.units[actor].spec.actions[op.action].id == *id)
            else {
                continue;
            };
            let mut allowed = true;
            for check in checks {
                if !self.condition(actor, check)? {
                    allowed = false;
                    break;
                }
            }
            if allowed {
                return Ok(op);
            }
        }
        Err("transformation policy declined all legal actions".into())
    }

    pub(super) fn enter_form(&mut self, actor: usize) -> Result<(), String> {
        let Some(rule) = self.transformation(actor) else {
            return Ok(());
        };
        let owner = &self.units[actor];
        if !owner.alive()
            || !owner
                .modifiers
                .instances
                .iter()
                .any(|m| m.state.id == rule.modifier)
        {
            return Ok(());
        }
        if self.form.is_some() {
            return Err("invalid transformation".into());
        }
        let finisher = Self::follow_up_index(
            owner.spec.actions,
            owner.spec.id,
            &rule.finisher,
            "finisher",
        )?;
        if let Some(turn) = self.turn {
            let axis = turn.axis();
            let current = self.axes[axis].unit();
            if self.units[current].ally {
                if self.axes[axis].summon().is_none() {
                    // 被打断的我方回合仍会派发 TurnEnd，所有按回合计时的增益补回一次。
                    for m in &mut self.units[current].modifiers.instances {
                        if m.shared()
                            || !m.definition.lifetime.as_ref().is_some_and(|l| {
                                matches!(l.event, BattleEvent::TurnStart | BattleEvent::TurnEnd)
                            })
                            || self
                                .input
                                .mechanics
                                .status_rules
                                .get(&m.state.id)
                                .is_some_and(|s| s.kind != StatusKind::Buff)
                            || m.dot.is_some()
                            || m.break_tick.is_some()
                        {
                            continue;
                        }
                        if let Some(left) = &mut m.state.remaining_ticks {
                            *left = left.saturating_add(1);
                        }
                    }
                }
                self.turn = Some(state::NaturalTurn::Resolving(axis));
            }
        }
        let primary = self.primary(actor);
        self.axes[primary].dormant = true;
        for (i, u) in self.units.iter_mut().enumerate() {
            if i != actor && u.ally && u.hp > 0. {
                u.absent = true;
            }
        }
        self.units[actor]
            .dynamic_values
            .insert(rule.remaining_resource.clone(), f64::from(rule.turns));
        self.form = Some(Form {
            owner: actor,
            rule,
            finisher,
            started_at: self.timeline.now,
            distance: 0.,
            remaining: rule.turns,
            lethal: false,
            selecting: false,
        });
        Ok(())
    }

    pub(in crate::engine) fn form_speed(&self, form: &Form<'_>) -> f64 {
        let rule = form.rule;
        let unit = &self.units[form.owner];
        let base = self
            .input
            .mechanics
            .base_speed
            .get(unit.spec.id)
            .copied()
            .unwrap_or(unit.spec.stats.speed);
        let bonus = self.axes[self.primary(form.owner)].speed - base;
        let speed = rule.speed + rule.speed_increment * f64::from(self.defeated_enemies);
        speed.min(rule.speed_cap) + bonus * rule.speed_bonus_ratio
    }

    pub(in crate::engine) fn form_wait(&self) -> Result<Option<f64>, String> {
        let Some(form) = &self.form else {
            return Ok(None);
        };
        let speed = self.form_speed(form);
        if speed <= 0. || !speed.is_finite() {
            return Err("invalid transformation speed".into());
        }
        Ok(Some(finite(form.distance / speed, "transformation wait")?))
    }

    pub(in crate::engine) fn advance_form(&mut self, delta: f64) {
        let Some(speed) = self.form.as_ref().map(|f| self.form_speed(f)) else {
            return;
        };
        if let Some(form) = &mut self.form {
            let distance = if form.distance / speed <= delta {
                0.
            } else {
                form.distance - speed * delta
            };
            form.distance = distance.max(0.);
        }
    }

    pub(in crate::engine) fn survive_in_form(&mut self, actor: usize, _action: &str) {
        let Some(form) = self.form.as_mut().filter(|f| f.owner == actor) else {
            return;
        };
        form.lethal = true;
        let u = &mut self.units[actor];
        u.pending_zero = false;
        u.hp = (u.health.max_hp * form.rule.lethal_heal).min(u.health.recoverable_hp_cap);
        trace!(
            self,
            "restore_hp",
            actor,
            Some(actor),
            Some(_action),
            Some(self.units[actor].hp),
            None
        );
    }

    pub(in crate::engine) fn finish_form(&mut self) -> Result<(), String> {
        let form = self.form.as_ref().ok_or("missing transformation")?;
        let actor = form.owner;
        let rule = form.rule;
        let started_at = form.started_at;
        self.act(actor, form.finisher, CastMode::Normal, None)?;
        self.resume_character_countdowns(self.timeline.now - started_at);
        self.form = None;
        let axis = self.primary(actor);
        self.axes[axis].dormant = false;
        for unit in &mut self.units {
            unit.absent = false;
        }
        self.apply_effects(actor, &rule.finisher, &rule.end_effects)
    }
}
