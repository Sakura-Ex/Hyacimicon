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
    pub(in crate::engine) schedule: timeline::FormSchedule,
    pub(in crate::engine) remaining: u8,
    pub(in crate::engine) lethal: bool,
    finisher: ActionId,
}

impl Form<'_> {
    pub(in crate::engine) fn finisher(&self) -> ActionId {
        self.finisher
    }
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
                    .any(|a| a.id == *id && a.kind.is_turn_action())
                {
                    return Err(format!("unknown transformation skill {owner:?}/{id:?}"));
                }
            }
            for id in rule.required.keys() {
                if !actions.contains(id) {
                    return Err(format!(
                        "form {:?} required references unknown action {id:?}",
                        rule.entity_id
                    ));
                }
            }
            // 诊断模式按实体布局核对持久变量句柄。条件值等到对应动作参与选招时再读。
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
        self.write_values(|write| {
            write.return_fields(form.entity, form.owner, &form.rule.returned_values)
        })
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
        if let Some(turn) = self.turns.natural_turn() {
            let current = turn.actor();
            if self.units[current].ally {
                if turn.summon().is_none() {
                    // TurnStart 已结算，仅补回本次 TurnEnd 将扣除的增益寿命。
                    self.extend_buff_clocks(current, Some(BattleEvent::TurnEnd));
                }
                self.turns.resolve_natural_turn();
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
        unit.load_form(owner, rule);
        unit.modifiers = owner.modifiers.inherited_buffs(&self.modifier_index);
        unit.unmodified_speed = owner.unmodified_speed;
        unit.refresh_hp_limits()?;
        let away: Vec<_> = self.living_allies().collect();
        for &i in &away {
            self.units[i].absent = true;
        }
        let entity = self.enter_unit(unit);
        self.formula.register_form(entity, actor)?;
        self.use_form_clock(entity);
        self.prepare_speed(entity, false)?;
        self.write_values(|writes| writes.limit_inherited_fields(entity))?;
        self.transfer_controlled_summons(actor, entity);
        self.form = Some(Form {
            owner: actor,
            entity,
            away,
            rule,
            finisher,
            schedule: timeline::FormSchedule::default(),
            remaining: rule.turns,
            lethal: false,
        });
        trace!(self, "form_enter", entity, actor, action);
        self.apply_effects(entity, action.into(), &rule.enter_effects)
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

    /// 扣减和续期共用同一笔时钟写入，回调读取的两个计数一致。
    fn set_form_remaining(&mut self, remaining: u8) -> Result<&mut Form<'a>, String> {
        self.write_values(|writes| writes.form_countdown(remaining))?;
        self.form
            .as_mut()
            .ok_or_else(|| "missing form countdown".into())
    }

    pub(in crate::engine) fn begin_form_turn(&mut self) -> Result<UnitId, String> {
        let form = self.form.as_ref().ok_or("missing form countdown")?;
        let remaining = form
            .remaining
            .checked_sub(1)
            .ok_or("exhausted form countdown")?;
        let form = self.set_form_remaining(remaining)?;
        form.schedule.begin_turn();
        Ok(form.entity)
    }

    pub(in crate::engine) fn finish_form(&mut self) -> Result<(), String> {
        let form = self.form.as_ref().ok_or("missing transformation")?;
        let entity = form.entity;
        let owner = form.owner;
        let rule = form.rule;
        self.cast_finisher()?;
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
        self.remove_ally(entity)?;
        self.listeners.retire_instance(entity);
        self.units[entity].absent = true;
        for &i in &form.away {
            self.units[i].absent = false;
        }
        self.return_form_values(&form)?;
        let finisher = &rule.finisher;
        if self.listeners.observes(BattleEvent::FormExit) {
            self.dispatch(BattleEvent::FormExit, Some(owner), Some(finisher.into()))?;
        }
        trace!(self, "form_exit", entity, owner, finisher.as_str());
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

#[cfg(all(test, feature = "diagnostics"))]
#[test]
fn pending_option_preserves_away_self_writes() -> Result<(), String> {
    use crate::{
        expression::Expression,
        modifiers::{ModifierDefinition, StackMode},
    };
    let mut scene =
        crate::diagnostics::ScenarioFile::from_slice(include_bytes!("../../../examples/duel.json"))
            .unwrap()
            .battle;
    let mut strike = scene.allies[0].actions[0].clone();
    strike.id = "strike".into();
    let owner = UnitId(0);
    scene.mechanics.transformations.insert(
        owner,
        Transformation {
            entity_id: UnitId(2),
            entity_actions: vec![
                strike.clone(),
                Action {
                    kind: ActionKind::FollowUp,
                    id: "exit".into(),
                    ..strike
                },
            ],
            enter_effects: vec![],
            returned_values: vec![],
            turns: 1,
            speed: 100.,
            speed_increment: 0.,
            speed_cap: 100.,
            speed_bonus_ratio: 0.,
            weakness: crate::elements::Element::Physical,
            actions: vec![("strike".into(), vec![])],
            required: Default::default(),
            finisher: "exit".into(),
            end_effects: vec![],
            renew_after_finisher: None,
            remaining_resource: "remaining".into(),
        },
    );
    scene.mechanics.modifier_definitions.insert(
        "saved".into(),
        ModifierDefinition {
            max_stacks: 2,
            stack_mode: StackMode::AddBySource,
            lifetime: None,
            properties: vec![],
        },
    );
    let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
    state.enter_form(owner, "enter")?;
    assert!(state.away_during_form(owner));
    for include in [false, true] {
        state.apply_effect(
            owner,
            "enter".into(),
            &Effect::ApplyModifier {
                id: "saved".into(),
                target: Target::SelfUnit,
                stacks: Expression::Constant { value: 1. },
                options: Box::new(ModifierOptions {
                    include_pending_death: include,
                    ..Default::default()
                }),
            },
        )?;
        assert_eq!(
            state.units[owner].modifiers.instances[0].state.stacks,
            1 + u32::from(include)
        );
    }
    Ok(())
}
