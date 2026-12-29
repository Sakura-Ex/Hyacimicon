//! 独立倒计时仅推进变身回合。普通行动轴保留原有进度。
use super::*;
use std::{collections::BTreeMap, sync::Arc};

/// 建场时按变身持有者绑定临时实体动作，重复变身和分支模拟共享同一份定义。
pub(in crate::engine) type FormActions = Option<Arc<BTreeMap<UnitId, ActionId>>>;

#[derive(Clone)]
pub(in crate::engine) struct Form<'a> {
    pub(in crate::engine) owner: UnitId,
    pub(in crate::engine) entity: UnitId,
    away: Vec<UnitId>,
    pub(in crate::engine) rule: &'a Transformation,
    pub(in crate::engine) distance: f64,
    pub(in crate::engine) remaining: u8,
    pub(in crate::engine) lethal: bool,
    pub(in crate::engine) selecting: bool,
    finisher: ActionId,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn bind_transformations(s: &'a Scenario) -> Result<FormActions, String> {
        let mut bindings = BTreeMap::<UnitId, _>::new();
        for (owner, rule) in &s.mechanics.transformations {
            let mut actions = std::collections::BTreeSet::new();
            if rule.entity_actions.iter().any(|a| {
                a.id.is_empty() || !actions.insert(&a.id) || a.kind == ActionKind::Ultimate
            }) {
                return Err(format!("invalid temporary entity action for {owner:?}"));
            }
            state::validate_action_energy(rule.entity_id, &rule.entity_actions)?;
            if owner.index() >= s.allies.len()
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
            // 选招接口只返回可用性，提前校验所有分支，避免将字段误用当作条件不满足。
            #[cfg(feature = "diagnostics")]
            for (action, conditions) in &rule.required {
                let layout = s.mechanics.variable_keys.get(&rule.entity_id);
                for condition in conditions {
                    check_required_fields(condition, layout).map_err(|error| {
                        format!("form {:?} action {action:?}: {error}", rule.entity_id)
                    })?;
                }
            }
            let table = ActionTable::new(&rule.entity_actions);
            let finisher =
                Self::follow_up_index(&table, rule.entity_id, &rule.finisher, "finisher")?;
            bindings.insert(*owner, finisher);
        }
        Ok((!bindings.is_empty()).then(|| Arc::new(bindings)))
    }

    pub(in crate::engine) fn away_during_form(&self, actor: UnitId) -> bool {
        self.units[actor].absent
            && self
                .form
                .as_ref()
                .is_some_and(|form| form.away.contains(&actor))
    }

    pub(in crate::engine) fn transformed(&self, actor: UnitId) -> bool {
        self.form.as_ref().is_some_and(|form| form.entity == actor)
    }

    /// 只有约定归队时交还的变量在变身期间改由临时实体持有。
    pub(in crate::engine) fn ally_value(
        &self,
        owner: UnitId,
        key: &crate::variables::ValueKey,
    ) -> Option<f64> {
        let holder = self
            .form
            .as_ref()
            .filter(|form| form.owner == owner && form.rule.returned_values.contains(key))
            .map_or(owner, |form| form.entity);
        self.units[holder].dynamic_values.get(key).copied()
    }

    /// 归队交还最终值，保留退场实例的快照，避免重复触发资源变化事件。
    fn return_form_values(&mut self, form: &Form<'_>) -> Result<(), String> {
        for key in &form.rule.returned_values {
            let value = *self.units[form.entity]
                .dynamic_values
                .get(key)
                .ok_or_else(|| format!("missing returned variable {key:?}"))?;
            self.restore_dynamic_value(form.entity, form.owner, key, value)?;
        }
        Ok(())
    }

    pub(super) fn enter_form(&mut self, actor: UnitId, action: &str) -> Result<(), String> {
        let owner = &self.units[actor];
        if !owner.ally || !owner.alive() {
            return Ok(());
        }
        let transformations = &self.rules().transformations;
        let Some(rule) = transformations.get(&owner.spec.rule_id) else {
            return Ok(());
        };
        if self.form.is_some() {
            return Err("invalid transformation".into());
        }
        let actions = self.units[rule.entity_id].spec.actions.clone();
        let finisher = self
            .form_actions
            .as_ref()
            .and_then(|forms| forms.get(&owner.spec.rule_id))
            .cloned()
            .ok_or("missing transformation action binding")?;
        let inherited = |m: &crate::modifiers::ModifierInstance<'_>| {
            m.dot.is_none()
                && m.break_tick.is_none()
                && self.modifier_index[m.state.id]
                    .status
                    .is_none_or(|s| s.kind == StatusKind::Buff)
        };
        if let Some(turn) = self.turn {
            let axis = turn.axis();
            let current = self.axes[axis].unit();
            if self.units[current].ally {
                if self.axes[axis].summon().is_none() {
                    // TurnStart 已结算，仅补回本次 TurnEnd 将扣除的增益寿命。
                    for m in &mut self.units[current].modifiers.instances {
                        if !m.ticks_on(BattleEvent::TurnEnd, Some(current), true) || !inherited(m) {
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
            rule_id: rule.entity_id,
            stats: owner.spec.stats,
            actions,
            max_energy: 0.,
            revival: None,
        };
        let mut unit = state::CombatUnit::from_spec(
            spec,
            true,
            owner.position.ok_or("missing form owner position")?,
            owner.hp,
            0.,
            self.rules(),
        );
        unit.form_owner = Some(actor);
        unit.dynamic_values
            .inherit_form(&owner.dynamic_values, rule);
        unit.modifiers = owner.modifiers.clone();
        unit.modifiers.instances.retain(inherited);
        unit.unmodified_speed = owner.unmodified_speed;
        unit.refresh_hp_limits()?;
        let away: Vec<_> = self.living_allies().collect();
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
            distance: 0.,
            remaining: rule.turns,
            lethal: false,
            selecting: false,
        });
        trace!(self, "form_enter", entity, actor, action, None);
        self.apply_effects(entity, action.into(), &rule.enter_effects)
    }

    fn transfer_controlled_summons(&mut self, from: UnitId, to: UnitId) {
        for summon in self.summons.iter().filter(|s| s.controlled) {
            if let AxisKind::Summon { owner, .. } = &mut self.axes[summon.axis].kind {
                if *owner == from {
                    *owner = to;
                }
            }
        }
    }

    pub(in crate::engine) fn form_speed(&self, form: &Form<'_>) -> f64 {
        let rule = form.rule;
        let unit = &self.units[form.owner];
        let base = self
            .rules()
            .base_speed
            .get(&unit.spec.rule_id)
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
            form.distance = if form.distance / speed <= delta {
                0.
            } else {
                (form.distance - speed * delta).max(0.)
            };
        }
    }

    /// 扣减与续期先检查字段占用，写入成功后再更新回合调度用的计数。
    fn set_form_remaining(&mut self, remaining: u8) -> Result<&mut Form<'a>, String> {
        let form = self.form.as_ref().ok_or("missing form countdown")?;
        let entity = form.entity;
        let key = &form.rule.remaining_resource;
        self.write_dynamic_value(entity, entity, key, f64::from(remaining))?;
        let form = self.form.as_mut().ok_or("missing form countdown")?;
        form.remaining = remaining;
        Ok(form)
    }

    pub(in crate::engine) fn begin_form_turn(&mut self) -> Result<UnitId, String> {
        let form = self.form.as_ref().ok_or("missing form countdown")?;
        let remaining = form
            .remaining
            .checked_sub(1)
            .ok_or("exhausted form countdown")?;
        let form = self.set_form_remaining(remaining)?;
        form.distance = DISTANCE;
        form.selecting = true;
        Ok(form.entity)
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
        if renew {
            self.set_form_remaining(rule.turns)?;
            trace!(
                self,
                "form_renew",
                entity,
                owner,
                rule.finisher.as_str(),
                f64::from(rule.turns)
            );
            return Ok(());
        }
        let form = self.form.take().ok_or("missing transformation")?;
        self.transfer_controlled_summons(entity, owner);
        self.remove_ally(entity);
        self.units[entity].absent = true;
        for &i in &form.away {
            self.units[i].absent = false;
        }
        self.return_form_values(&form)?;
        let finisher = &rule.finisher;
        if self.listeners.observes(BattleEvent::FormExit) {
            self.dispatch(BattleEvent::FormExit, Some(owner), Some(finisher.into()))?;
        }
        trace!(self, "form_exit", entity, owner, finisher.as_str(), None);
        self.apply_effects(owner, finisher.into(), &rule.end_effects)
    }
}

/// 变身选招条件在临时实体上求值。建场时只核对字段布局，数值可以在入场后赋予。
#[cfg(feature = "diagnostics")]
fn check_required_fields(
    condition: &Condition,
    layout: Option<&crate::variables::VariableLayout>,
) -> Result<(), String> {
    use crate::expression::Expression as Expr;
    fn check(expr: &Expr, layout: Option<&crate::variables::VariableLayout>) -> Result<(), String> {
        match expr {
            Expr::LocalVariable { id } | Expr::LocalVariableOrDefault { id, .. } => {
                id.registered_key(layout)?;
            }
            Expr::Add { left, right }
            | Expr::Subtract { left, right }
            | Expr::Multiply { left, right }
            | Expr::Divide { left, right }
            | Expr::Minimum { left, right }
            | Expr::Maximum { left, right } => {
                check(left, layout)?;
                check(right, layout)?;
            }
            Expr::Floor { value } | Expr::Negate { value } => check(value, layout)?,
            _ => {}
        }
        Ok(())
    }
    match condition {
        Condition::Compare { left, right, .. } => {
            check(left, layout)?;
            check(right, layout)
        }
        Condition::CanFundFollowUp { available, .. } => check(available, layout),
        Condition::Not { condition } => check_required_fields(condition, layout),
        Condition::All { conditions } | Condition::Any { conditions } => conditions
            .iter()
            .try_for_each(|c| check_required_fields(c, layout)),
        _ => Ok(()),
    }
}
