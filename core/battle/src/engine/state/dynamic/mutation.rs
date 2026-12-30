//! 键在持有者内解析为变量槽或计数器，普通写入和变身归还共用限幅与面板更新。
//! 专属余额直接提交已结算的 [ValueChange]。回调始终读取写入后的值。

use super::{DynamicValues, ResourceId, ValueKey, ValueSlot};
use crate::engine::resources::{ChangeReason, ValueChange};
use crate::engine::state::ValueField;
use crate::engine::*;
use crate::entries::Entries;

impl DynamicValues {
    /// 装配和运行时写入按同一顺序解析键。未登记的普通字段在本持有者末尾分配。
    pub(in crate::engine) fn writable(&mut self, key: &ValueKey) -> ValueField {
        match self.resolve(key) {
            Some(id) => ValueField::Counter(id),
            None => ValueField::Slot(self.reserve(key)),
        }
    }

    pub(in crate::engine) fn read_field(&self, field: ValueField) -> Option<f64> {
        match field {
            ValueField::Slot(slot) => self.read(slot),
            ValueField::Counter(id) => Some(self[id]),
        }
    }

    fn field_key(&self, field: ValueField) -> &ValueKey {
        match field {
            ValueField::Slot(slot) => self.slot_key(slot),
            ValueField::Counter(id) => self.resource_key(id),
        }
    }
}

/// 同笔费用的标记、次数和余额。所有字段校验成功后才能开始扣费。
#[must_use]
pub(in crate::engine) struct PaymentFields<'k> {
    actor: UnitId,
    recipient: UnitId,
    writes: Entries<(&'k ValueKey, f64), 3>,
}

impl PaymentFields<'_> {
    /// 先保存整笔付款，再按声明顺序发布原快照。回调写入的新余额由回调保留。
    pub(in crate::engine) fn commit<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
    ) -> Result<(), String> {
        let mut changes = Entries::<_, 3>::default();
        for &(key, amount) in &self.writes {
            let field = state.units[self.recipient].dynamic_values.writable(key);
            let change =
                state.field_assignment(self.recipient, field, amount, ChangeReason::Assign);
            state.store_field(self.actor, self.recipient, field, change.after);
            changes.push((field, change));
        }
        state.publish_fields(self.actor, self.recipient, changes.as_slice())
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 付款前只检查键与计时条，等费用检查通过后再为新标记分配槽位。
    pub(in crate::engine) fn prepare_payment_fields<'k>(
        &self,
        actor: UnitId,
        recipient: UnitId,
        values: impl IntoIterator<Item = (&'k ValueKey, f64)>,
    ) -> Result<PaymentFields<'k>, String> {
        let mut writes = Entries::default();
        for (key, amount) in values {
            if writes.iter().any(|&(saved, _)| saved == key) {
                return Err(format!("duplicate payment field {key:?}"));
            }
            if let Some(slot) = self.units[recipient].dynamic_values.slot(key) {
                self.check_variable_slot(recipient, slot)?;
            }
            writes.push((key, amount));
        }
        Ok(PaymentFields {
            actor,
            recipient,
            writes,
        })
    }

    fn check_variable_slot(&self, recipient: UnitId, slot: ValueSlot) -> Result<(), String> {
        if self.timer_owns_slot(recipient, slot) {
            return Err(format!("use SetTimer to change active timer {slot:?}"));
        }
        Ok(())
    }

    pub(in crate::engine) fn write_dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        let field = self.units[recipient].dynamic_values.writable(key);
        self.assign_field(actor, recipient, field, amount, ChangeReason::Assign)
    }

    /// 归还变身期间已结算的值。整批归还后统一刷新面板，跳过通知、续时和奖励。
    pub(in crate::engine) fn restore_dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        let field = self.units[recipient].dynamic_values.writable(key);
        self.assign_field(actor, recipient, field, amount, ChangeReason::Restore)
    }

    pub(in crate::engine) fn write_slot(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        slot: ValueSlot,
        amount: f64,
    ) -> Result<(), String> {
        self.assign_field(
            actor,
            recipient,
            ValueField::Slot(slot),
            amount,
            ChangeReason::Assign,
        )
    }

    pub(in crate::engine) fn write_resource(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        id: ResourceId,
        amount: f64,
    ) -> Result<(), String> {
        self.assign_field(
            actor,
            recipient,
            ValueField::Counter(id),
            amount,
            ChangeReason::Assign,
        )
    }

    /// 只有绑定为终结技余额的字段才按当前上限限幅。空槽首次写入建立比较基线。
    fn assign_field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        amount: f64,
        reason: ChangeReason,
    ) -> Result<(), String> {
        if let ValueField::Slot(slot) = field {
            self.check_variable_slot(recipient, slot)?;
        }
        let change = self.field_assignment(recipient, field, amount, reason);
        self.commit_field(actor, recipient, field, change)
    }

    fn field_assignment(
        &self,
        recipient: UnitId,
        field: ValueField,
        amount: f64,
        reason: ChangeReason,
    ) -> ValueChange {
        let unit = &self.units[recipient];
        // 空槽首次写入建立基线。专属余额和计数器在建场时已有初值。
        let before = unit.dynamic_values.read_field(field).unwrap_or(amount);
        let maximum = unit
            .field_balance(field)
            .map(|balance| balance.current_maximum(unit, || self.elation_promoted(recipient)));
        ValueChange::assign(before, amount, maximum, reason)
    }

    /// 计时条已取得槽位的独占写权限，直接同步剩余行动值。
    pub(in crate::engine) fn store_slot(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        slot: ValueSlot,
        amount: f64,
    ) {
        self.store_field(actor, recipient, ValueField::Slot(slot), amount);
    }

    /// 写入和追踪使用同一字段地址，回调开始前完成。
    fn store_field(&mut self, _actor: UnitId, recipient: UnitId, field: ValueField, amount: f64) {
        let unit = &mut self.units[recipient];
        match field {
            ValueField::Slot(slot) => unit.dynamic_values.write(slot, amount),
            ValueField::Counter(id) => {
                let before = unit.dynamic_values.replace(id, amount);
                if before != amount
                    && unit
                        .value_rules
                        .iter()
                        .any(|r| r.id == id && r.damage_bonus)
                {
                    unit.modifiers.currency_wars_revision += 1;
                }
            }
        }
        trace!(
            self,
            "dynamic_value",
            _actor,
            recipient,
            self.units[recipient]
                .dynamic_values
                .field_key(field)
                .clone()
                .as_str(),
            amount
        );
    }

    /// 普通赋值已检查计时条占用，专属余额槽在创建计时条时即被排除。
    /// 同值写入仍留追踪，归队时由调用方在所有字段写入后更新面板。
    pub(in crate::engine) fn commit_field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        change: ValueChange,
    ) -> Result<(), String> {
        self.store_field(actor, recipient, field, change.after);
        if change.reason == ChangeReason::Restore {
            return Ok(());
        }
        self.publish_fields(actor, recipient, &[(field, change)])
    }

    // 单笔写入和多字段付款共用结算顺序。空槽首次赋值也可能改变实时速度。
    fn publish_fields(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        changes: &[(ValueField, ValueChange)],
    ) -> Result<(), String> {
        self.settle_live_panel()?;
        for &(field, change) in changes {
            self.notify_field(actor, recipient, field, change)?;
        }
        Ok(())
    }

    fn notify_field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        change: ValueChange,
    ) -> Result<(), String> {
        if change.before == change.after {
            return Ok(());
        }
        if let ValueField::Counter(id) = field {
            return self.apply_counter_rule(recipient, id, change);
        }
        let event = BattleEvent::DynamicValueChanged;
        if self.listeners.observes(event) {
            let key = self.units[recipient]
                .dynamic_values
                .field_key(field)
                .clone();
            self.dispatch_unit_change(
                event,
                actor,
                recipient,
                Some(EffectOrigin::Variable(&key)),
                EventResult::DynamicValue(change),
            )?;
        }
        Ok(())
    }

    /// 面板已随写入刷新。续时和奖励读取这笔变更的快照。
    fn apply_counter_rule(
        &mut self,
        recipient: UnitId,
        id: ResourceId,
        change: ValueChange,
    ) -> Result<(), String> {
        let unit = &self.units[recipient];
        let Some(rule) = unit.value_rules.iter().find(|rule| rule.id == id).copied() else {
            return Ok(());
        };
        if rule
            .extend_buffs
            .is_some_and(|trigger| trigger(change.before, change.after))
        {
            self.extend_buffs(recipient);
        }
        let unit = &self.units[recipient];
        if let Some(on_gain) = rule
            .on_gain
            .filter(|_| change.after > change.before && unit.alive())
        {
            let effects = on_gain(unit, change.before, change.after);
            let key = unit.dynamic_values.resource_key(id).clone();
            self.apply_response_effects(recipient, EffectOrigin::Variable(&key), &effects)?;
        }
        Ok(())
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
        self.settle_live_panel()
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
    fn restored_balances_clamp_once_and_only_new_gains_notify_or_reward() {
        static RULES: &[DynamicValueRule] = &[DynamicValueRule {
            id: ResourceId::new(0),
            ultimate_balance: true,
            damage_bonus: true,
            extend_buffs: None,
            on_gain: Some(|_, before, after| {
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: after - before,
                }]
            }),
        }];
        let owner = UnitId(0);
        let key = ValueKey::from("balance");
        let mut scene = duel();
        let mut ultimate = scene.allies[0].actions[0].clone();
        ultimate.kind = ActionKind::Ultimate;
        ultimate.id = "burst".into();
        scene.allies[0].actions.push(ultimate);
        let mut resource = ResourceDefinition::paid(0., 8., 6.);
        resource.cost = None;
        resource.dynamic_key = Some(key.clone());
        scene.mechanics.resources.insert(owner, resource);
        scene
            .mechanics
            .dynamic_values
            .insert(owner, [(key.clone(), 3.)].into());
        scene.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::DynamicValueChanged,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 1.,
            }],
        ));
        for bound in [false, true] {
            let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
            let unit = &mut state.units[owner];
            if bound {
                unit.dynamic_values
                    .bind(owner, Counters::new(&["balance"]))
                    .unwrap();
                unit.ultimate_resource.as_mut().unwrap().storage =
                    state::BalanceStorage::Field(ValueField::Counter(ResourceId::new(0)));
                unit.value_rules = RULES;
            }
            let revision = unit.modifiers.currency_wars_revision;
            state
                .restore_dynamic_value(owner, owner, &key, 20.)
                .unwrap();
            assert_eq!(state.value(owner, &key), Some(8.));
            state.write_dynamic_value(owner, owner, &key, 12.).unwrap();
            state
                .restore_dynamic_value(owner, owner, &key, -5.)
                .unwrap();
            assert_eq!(state.value(owner, &key), Some(0.));
            assert_eq!(state.units[owner].energy, 0.);
            if bound {
                assert_eq!(
                    state.units[owner].modifiers.currency_wars_revision,
                    revision + 2
                );
            }
            state
                .activate_ultimate(false, owner, owner, "activate".into())
                .unwrap();
            assert_eq!(state.value(owner, &key), Some(6.));
            state
                .change_ultimate_resource(owner, "charge".into(), Target::SelfUnit, 12.)
                .unwrap();
            assert_eq!(state.value(owner, &key), Some(8.));
            assert_eq!(state.units[owner].energy, if bound { 8. } else { 2. });
        }
    }

    #[test]
    fn restoration_respects_live_timers_and_the_next_write_uses_the_restored_baseline() {
        let mut scene = duel();
        let owner = UnitId(0);
        let key = ValueKey::from("marker");
        scene.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::DynamicValueChanged,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: crate::expression::Expression::Event {
                    field: EventValue::DynamicValueBefore,
                },
            }],
        ));
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        state.write_dynamic_value(owner, owner, &key, 1.).unwrap();
        state.restore_dynamic_value(owner, owner, &key, 4.).unwrap();
        state.write_dynamic_value(owner, owner, &key, 8.).unwrap();
        assert_eq!(state.units[owner].energy, 4.);
        state.set_timer(owner, &key, 100., 5., None).unwrap();
        let error = state
            .restore_dynamic_value(owner, owner, &key, 7.)
            .unwrap_err();
        assert!(error.starts_with("use SetTimer to change active timer"));
        assert_eq!(state.value(owner, &key), Some(5.));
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
