//! 战斗期间的数值写入和清除。字段用途由实际持有者决定。
use super::{ResourceId, ValueKey};
use crate::engine::*;
impl<F: DamageFormula> State<'_, F> {
    /// 仅在外部字段进入持有者时解析一次。角色的固定槽和终结技付款直接调用 write_slot。
    pub(in crate::engine) fn write_dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        let values = &mut self.units[recipient].dynamic_values;
        if let Some(id) = values.resolve(key) {
            return self.write_resource(actor, recipient, id, amount);
        }
        let slot = values.reserve(key);
        self.write_slot(actor, recipient, slot, amount)
    }

    /// 先提交实际值，再按持有者和键通知。空槽首次赋值只建立比较基线。
    pub(in crate::engine) fn write_slot(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        slot: state::ValueSlot,
        amount: f64,
    ) -> Result<(), String> {
        let event = BattleEvent::DynamicValueChanged;
        let before = if self.listeners.observes(event) {
            self.units[recipient].dynamic_values.read(slot)
        } else {
            None
        };
        let after = self.store_checked_slot(actor, recipient, slot, amount)?;
        if let Some(before) = before.filter(|&old| old != after) {
            // 回调可能立即按行动轴选人，其他单位的速度也可能由本次写入转化而来。
            if !self.speed_targets.is_empty() {
                self.sync_speeds()?;
            }
            let key = self.units[recipient].dynamic_values.slot_key(slot).clone();
            self.dispatch_unit_change(
                event,
                actor,
                recipient,
                Some(EffectOrigin::Variable(&key)),
                EventResult::DynamicValue { before, after },
            )?;
        }
        Ok(())
    }

    /// 普通写入和变身归还共用计时条保护和终结技余额限幅，返回实际保存的值。
    fn store_checked_slot(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        slot: state::ValueSlot,
        amount: f64,
    ) -> Result<f64, String> {
        if self.timer_owns_slot(recipient, slot) {
            return Err(format!("use SetTimer to change active timer {slot:?}"));
        }
        let unit = &self.units[recipient];
        let amount = unit.slot_balance(slot).map_or(amount, |balance| {
            balance.clamp(unit, amount, || self.elation_promoted(recipient))
        });
        self.store_slot(actor, recipient, slot, amount);
        Ok(amount)
    }

    /// 普通写入经校验后到达此处。计时条自身可直接更新已绑定的剩余行动值。
    pub(in crate::engine) fn store_slot(
        &mut self,
        _actor: UnitId,
        recipient: UnitId,
        slot: state::ValueSlot,
        amount: f64,
    ) {
        self.units[recipient].dynamic_values.write(slot, amount);
        #[cfg(feature = "diagnostics")]
        self.trace_value_write(_actor, recipient, amount, |v| v.slot_key(slot));
    }

    #[cfg(feature = "diagnostics")]
    fn trace_value_write(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        amount: f64,
        key: impl FnOnce(&super::DynamicValues) -> &ValueKey,
    ) {
        trace!(
            self,
            "dynamic_value",
            actor,
            recipient,
            key(&self.units[recipient].dynamic_values).clone().as_str(),
            amount
        );
    }

    /// 付款、角色事件和场景效果共用的写入顺序。仅诊断和奖励动作需要资源名称。
    pub(in crate::engine) fn write_resource(
        &mut self,
        _actor: UnitId,
        recipient: UnitId,
        id: ResourceId,
        amount: f64,
    ) -> Result<(), String> {
        let (old, amount, Some(rule)) = self.store_resource(_actor, recipient, id, amount) else {
            return Ok(());
        };
        if rule
            .extend_buffs
            .is_some_and(|trigger| trigger(old, amount))
        {
            self.extend_buffs(recipient);
        }
        let unit = &self.units[recipient];
        if let Some(on_gain) = rule.on_gain.filter(|_| amount > old && unit.alive()) {
            let effects = on_gain(unit, old, amount);
            let key = unit.dynamic_values.resource_key(id).clone();
            self.apply_effects(recipient, EffectOrigin::Variable(&key), &effects)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn extend_buffs(&mut self, i: UnitId) {
        for m in &mut self.units[i].modifiers.instances {
            if m.dot.is_some()
                || m.break_tick.is_some()
                || self.modifier_index[m.state.id]
                    .status
                    .is_some_and(|s| s.kind != StatusKind::Buff)
            {
                continue;
            }
            if let Some(left) = &mut m.state.remaining_ticks {
                *left = left.saturating_add(1);
            }
        }
    }

    /// 归还变身期间已结算的数值。限幅和刷新面板与正常写入一致，避免重复发放获取奖励。
    pub(in crate::engine) fn restore_dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        if let Some(id) = self.units[recipient].dynamic_values.resolve(key) {
            self.store_resource(actor, recipient, id, amount);
            return Ok(());
        }
        let slot = self.units[recipient].dynamic_values.reserve(key);
        self.store_checked_slot(actor, recipient, slot, amount)?;
        Ok(())
    }

    fn store_resource(
        &mut self,
        _actor: UnitId,
        recipient: UnitId,
        id: ResourceId,
        amount: f64,
    ) -> (f64, f64, Option<DynamicValueRule>) {
        let unit = &self.units[recipient];
        let rule = unit.value_rules.iter().find(|rule| rule.id == id).copied();
        let amount = match unit.ultimate_resource {
            Some(balance) if matches!(balance.storage, state::BalanceStorage::Bound(resource) if resource == id) => {
                balance.clamp(unit, amount, || self.elation_promoted(recipient))
            }
            _ => amount,
        };
        let values = &mut self.units[recipient].dynamic_values;
        let old = values.replace(id, amount);
        #[cfg(feature = "diagnostics")]
        self.trace_value_write(_actor, recipient, amount, |v| v.resource_key(id));

        // 奖励可再次写入变量或造成伤害，先让嵌套效果看到本次写入和新面板。
        let rule = rule.filter(|_| old != amount);
        if rule.is_some_and(|r| r.damage_bonus) {
            self.units[recipient].modifiers.currency_wars_revision += 1;
        }
        (old, amount, rule)
    }

    /// 未赋值的标记可重复清除，已绑定的资源与活动计时条保留原值并返回错误。
    pub(in crate::engine) fn clear_dynamic_value(
        &mut self,
        owner: UnitId,
        key: &ValueKey,
    ) -> Result<(), String> {
        let unit = &self.units[owner];
        if unit.dynamic_values.resolve(key).is_some() {
            return Err(format!("cannot clear bound resource {key:?}"));
        }
        let Some(slot) = unit.dynamic_values.slot(key) else {
            return Ok(());
        };
        if unit.slot_balance(slot).is_some() {
            return Err(format!("cannot clear ultimate balance {key:?}"));
        }
        if self.timer_owns_slot(owner, slot) {
            return Err(format!("use SetTimer to clear active timer {key:?}"));
        }
        self.units[owner].dynamic_values.clear_slot(slot);
        Ok(())
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod value_tests {
    use super::*;
    use crate::model::links::Battle;
    use crate::model::performers::Counters;

    fn duel() -> Scenario {
        crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../../examples/duel.json"
        ))
        .unwrap()
        .battle
    }

    #[test]
    fn combo_reset_cannot_overwrite_a_live_timer() {
        let scene = duel();
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let key = state.builtin_keys.combo.clone();
        state.set_timer(UnitId(0), &key, 100., 50., None).unwrap();
        let result = state.try_currency_wars_combo(UnitId(0), &scene.allies[0].actions[0]);
        assert!(result.is_err());
        assert_eq!(state.value(UnitId(0), &key), Some(50.));
    }

    #[test]
    fn clearing_protected_fields_preserves_values() {
        let mut scene = duel();
        let mut ultimate = scene.allies[0].actions[0].clone();
        ultimate.kind = ActionKind::Ultimate;
        ultimate.id = "ultimate".into();
        scene.allies[0].actions.push(ultimate);
        let mut resource = ResourceDefinition::paid(0., 8., 6.);
        resource.cost = None;
        resource.dynamic_key = Some("balance".into());
        scene.mechanics.resources.insert(UnitId(0), resource);
        scene.mechanics.dynamic_values.insert(
            UnitId(0),
            [("balance".into(), 3.), ("counter".into(), 2.)].into(),
        );
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        state.units[0]
            .dynamic_values
            .bind(UnitId(0), Counters::new(&["counter"]))
            .unwrap();
        state
            .set_timer(UnitId(0), &"timer".into(), 100., 50., None)
            .unwrap();
        let marker = "marker".into();
        state
            .write_dynamic_value(UnitId(0), UnitId(0), &marker, 1.)
            .unwrap();
        state.clear(UnitId(0), &marker).unwrap();
        state.clear(UnitId(0), &marker).unwrap();
        assert_eq!(state.value(UnitId(0), &marker), None);
        for (name, amount) in [("balance", 3.), ("counter", 2.), ("timer", 50.)] {
            let key = name.into();
            assert!(state.clear(UnitId(0), &key).is_err());
            assert_eq!(state.value(UnitId(0), &key), Some(amount));
        }
    }

    #[test]
    fn dynamic_value_change_skips_bound_resources_timers_and_restored_values() {
        fn energy(amount: f64) -> Effect {
            Effect::Energy {
                target: Target::SelfUnit,
                amount,
            }
        }
        static RULES: &[DynamicValueRule] = &[DynamicValueRule {
            id: ResourceId::new(0),
            ultimate_balance: false,
            damage_bonus: false,
            extend_buffs: None,
            on_gain: Some(|_, _, _| vec![energy(1.)]),
        }];
        let owner = UnitId(0);
        let mut scene = duel();
        let marker = ValueKey::from("marker");
        let counter = ValueKey::from("counter");
        scene
            .mechanics
            .dynamic_values
            .insert(owner, [(marker.clone(), 1.), (counter.clone(), 2.)].into());
        scene.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::DynamicValueChanged,
            vec![energy(10.)],
        ));
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        state.units[owner]
            .dynamic_values
            .bind(owner, Counters::new(&["counter"]))
            .unwrap();
        state.units[owner].value_rules = RULES;
        state
            .write_dynamic_value(owner, owner, &counter, 3.)
            .unwrap();
        state
            .restore_dynamic_value(owner, owner, &marker, 4.)
            .unwrap();
        state.set_timer(owner, &marker, 100., 5., None).unwrap();
        assert_eq!(state.units[owner].energy, 1.);
    }

    #[test]
    fn returning_a_bound_counter_refreshes_the_panel_without_replaying_rewards() {
        static RULES: [DynamicValueRule; 1] = [DynamicValueRule {
            id: ResourceId::new(0),
            ultimate_balance: false,
            damage_bonus: true,
            extend_buffs: None,
            on_gain: Some(|_, _, _| {
                vec![Effect::SetDynamicValue {
                    key: "reward".into(),
                    target: Target::SelfUnit,
                    value: crate::expression::Expression::Constant { value: 1. },
                }]
            }),
        }];
        let mut scene = duel();
        let key = ValueKey::from("counter");
        scene
            .mechanics
            .dynamic_values
            .insert(UnitId(0), [(key.clone(), 1.)].into());
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        state.units[0]
            .dynamic_values
            .bind(UnitId(0), Counters::new(&["counter"]))
            .unwrap();
        state.units[0].value_rules = &RULES;
        let before = state.units[0].modifiers.currency_wars_revision;
        state
            .restore_dynamic_value(UnitId(0), UnitId(0), &key, 2.)
            .unwrap();
        assert_eq!(state.value(UnitId(0), &key), Some(2.));
        assert_eq!(state.units[0].modifiers.currency_wars_revision, before + 1);
        assert_eq!(state.value(UnitId(0), &"reward".into()), None);
        state
            .write_dynamic_value(UnitId(0), UnitId(0), &key, 3.)
            .unwrap();
        assert_eq!(state.value(UnitId(0), &"reward".into()), Some(1.));
    }
}
