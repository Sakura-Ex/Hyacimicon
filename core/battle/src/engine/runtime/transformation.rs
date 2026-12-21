//! 独立倒计时仅推进变身回合。普通行动轴保留原有进度。
use super::*;

pub(in crate::engine) struct Form<'a> {
    pub(in crate::engine) owner: usize,
    pub(in crate::engine) entity: usize,
    away: Vec<usize>,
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
        let mut entity_ids = std::collections::BTreeSet::new();
        for (owner, rule) in &s.mechanics.transformations {
            let mut actions = std::collections::BTreeSet::new();
            if rule.entity_actions.iter().any(|a| {
                a.id.is_empty() || !actions.insert(&a.id) || a.kind == ActionKind::Ultimate
            }) {
                return Err(format!("invalid temporary entity action for {owner:?}"));
            }
            state::validate_action_energy(&rule.entity_id, &rule.entity_actions)?;
            if s.allies.iter().filter(|u| u.id == *owner).count() != 1
                || rule.entity_id.is_empty()
                || !entity_ids.insert(&rule.entity_id)
                || s.allies
                    .iter()
                    .chain(s.waves.iter().flatten())
                    .any(|u| u.id == rule.entity_id)
                || s.mechanics
                    .memosprites
                    .iter()
                    .any(|m| m.unit.id == rule.entity_id)
                || s.mechanics
                    .traditional_summons
                    .iter()
                    .any(|m| m.id == rule.entity_id)
                || rule.turns == 0
                || rule.actions.is_empty()
                || rule.remaining_resource.is_empty()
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
                if !rule
                    .entity_actions
                    .iter()
                    .any(|a| a.id == *id && matches!(a.kind, ActionKind::Basic | ActionKind::Skill))
                {
                    return Err(format!("unknown transformation skill {owner:?}/{id:?}"));
                }
            }
            Self::follow_up_index(
                &rule.entity_actions,
                &rule.entity_id,
                &rule.finisher,
                "finisher",
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn transformed(&self, actor: usize) -> bool {
        self.form.as_ref().is_some_and(|f| f.entity == actor)
    }

    pub(super) fn form_allows(&self, actor: usize, action: &Action) -> bool {
        let Some(form) = self.form.as_ref().filter(|f| f.entity == actor) else {
            return true;
        };
        form.rule.required.get(&action.id).is_none_or(|checks| {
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

    pub(super) fn enter_form(&mut self, actor: usize, action: &str) -> Result<(), String> {
        let owner = &self.units[actor];
        if !owner.ally || !owner.alive() {
            return Ok(());
        }
        let Some(rule) = self.input.mechanics.transformations.get(owner.spec.id) else {
            return Ok(());
        };
        if self.form.is_some() {
            return Err("invalid transformation".into());
        }
        let finisher = Self::follow_up_index(
            &rule.entity_actions,
            &rule.entity_id,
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
        let owner = &self.units[actor];
        let spec = state::UnitSpec {
            id: &rule.entity_id,
            stats: owner.spec.stats,
            actions: &rule.entity_actions,
            max_energy: 0.,
            revival: None,
        };
        let mut unit = state::CombatUnit::from_spec(
            spec,
            true,
            owner.position.ok_or("missing form owner position")?,
            owner.hp,
            0.,
            &self.input.mechanics,
        );
        unit.form_owner = Some(actor);
        unit.dynamic_values.extend(owner.dynamic_values.clone());
        unit.dynamic_values
            .insert(rule.remaining_resource.clone(), f64::from(rule.turns));
        unit.modifiers = owner.modifiers.clone();
        unit.modifiers.instances.retain(|m| {
            m.dot.is_none()
                && m.break_tick.is_none()
                && self
                    .input
                    .mechanics
                    .status_rules
                    .get(&m.state.id)
                    .is_none_or(|s| s.kind == StatusKind::Buff)
        });
        unit.unmodified_speed = owner.unmodified_speed;
        unit.refresh_hp_limits()?;
        let away: Vec<_> = self
            .field
            .side(true)
            .iter()
            .copied()
            .filter(|&i| self.units[i].alive())
            .collect();
        for &i in &away {
            self.units[i].absent = true;
        }
        let entity = self.enter_unit(unit);
        self.formula.register_form(entity, actor)?;
        let axis = self.primary(entity);
        self.axes[axis].dormant = true;
        self.prepare_speed(entity, false)?;
        self.sync_speeds()?;
        self.transfer_controlled_summons(actor, entity);
        self.form = Some(Form {
            owner: actor,
            entity,
            away,
            rule,
            finisher,
            started_at: self.timeline.now,
            distance: 0.,
            remaining: rule.turns,
            lethal: false,
            selecting: false,
        });
        trace!(
            self,
            "form_enter",
            entity,
            Some(actor),
            Some(action),
            None,
            None
        );
        self.apply_effects(entity, action, &rule.enter_effects)
    }

    fn transfer_controlled_summons(&mut self, from: usize, to: usize) {
        for summon in &self.summons {
            let axis = &mut self.axes[summon.axis];
            if axis.unit() == from
                && self
                    .input
                    .mechanics
                    .controlled_summons
                    .contains_key(axis.id)
            {
                if let AxisKind::Summon { owner, .. } = &mut axis.kind {
                    *owner = UnitId(to);
                }
            }
        }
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
        let bonus = self.axes[self.primary(form.entity)].speed - base;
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

    pub(in crate::engine) fn finish_form(&mut self) -> Result<(), String> {
        let form = self.form.as_ref().ok_or("missing transformation")?;
        let entity = form.entity;
        let owner = form.owner;
        let rule = form.rule;
        self.act(entity, form.finisher, CastMode::Normal, None)?;
        let form = self
            .form
            .as_ref()
            .ok_or("missing transformation after finisher")?;
        let renew = match &rule.renew_after_finisher {
            Some(check) if !form.lethal && form.remaining == 0 => self.condition(entity, check)?,
            _ => false,
        };
        let mut form = self.form.take().ok_or("missing transformation")?;
        if renew {
            form.remaining = rule.turns;
            self.units[entity]
                .dynamic_values
                .insert(rule.remaining_resource.clone(), f64::from(rule.turns));
            self.form = Some(form);
            trace!(
                self,
                "form_renew",
                entity,
                Some(owner),
                Some(&rule.finisher),
                Some(f64::from(rule.turns)),
                None
            );
            return Ok(());
        }
        self.resume_character_countdowns(self.timeline.now - form.started_at);
        self.transfer_controlled_summons(entity, owner);
        self.remove_ally(entity);
        self.units[entity].absent = true;
        for i in form.away {
            self.units[i].absent = false;
        }
        for key in &rule.returned_values {
            let value = *self.units[entity]
                .dynamic_values
                .get(key)
                .ok_or_else(|| format!("missing returned variable {key:?}"))?;
            self.units[owner].dynamic_values.insert(key.clone(), value);
        }
        trace!(
            self,
            "form_exit",
            entity,
            Some(owner),
            Some(&rule.finisher),
            None,
            None
        );
        self.apply_effects(owner, &rule.finisher, &rule.end_effects)
    }
}
