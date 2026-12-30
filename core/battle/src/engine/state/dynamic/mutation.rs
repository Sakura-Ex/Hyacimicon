//! 键在持有者内解析为变量槽或计数器，普通写入和变身归还共用限幅与面板更新。
//! 专属余额直接提交已结算的 [ValueChange]。回调始终读取写入后的值。

use super::{DynamicValues, ResourceId, ValueKey, ValueSlot};
use crate::engine::resources::{ChangeReason, Request, ValueChange};
use crate::engine::state::ValueField;
use crate::engine::*;
use crate::entries::Entries;

impl DynamicValues {
    /// 装配和运行时写入按同一顺序解析键。未登记的普通字段在本持有者末尾分配。
    pub(in crate::engine::state) fn writable(&mut self, key: &ValueKey) -> ValueField {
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

    pub(in crate::engine) fn field_key(&self, field: ValueField) -> &ValueKey {
        match field {
            ValueField::Slot(slot) => self.slot_key(slot),
            ValueField::Counter(id) => self.resource_key(id),
        }
    }

    pub(in crate::engine) fn field(&self, key: &ValueKey) -> Option<ValueField> {
        self.resolve(key)
            .map(ValueField::Counter)
            .or_else(|| self.slot(key).map(ValueField::Slot))
    }
}

/// 同笔费用的标记、次数和余额。所有字段校验成功后才能开始扣费。
#[must_use]
pub(in crate::engine) struct PaymentFields<'k> {
    pub(in crate::engine) actor: UnitId,
    recipient: UnitId,
    writes: Entries<(&'k ValueKey, ValueChange), 3>,
    adjusted: Vec<(ValueField, ValueChange)>,
}

impl PaymentFields<'_> {
    /// 同笔费用在付款前已经核对完整限域。写入原请求，再写上限变化引起的连带调整。
    pub(in crate::engine) fn stage<F: DamageFormula>(self, write: &mut state::Writes<'_, '_, F>) {
        for &(key, change) in &self.writes {
            let field = write.state.units[self.recipient]
                .balances
                .dynamic_values
                .writable(key);
            write.stage_field(self.actor, self.recipient, field, change);
        }
        for (field, change) in self.adjusted {
            write.stage_field(self.actor, self.recipient, field, change);
        }
    }
}

/// 数值写入可以复用资源槽，清空和绑定计时条需要普通变量槽。
#[derive(Clone, Copy)]
enum SlotChange {
    Write(ChangeReason),
    Clear,
    Timer,
}

/// 已校验的纯计时槽绑定到创建计时条时的实例，普通字段和资源编号不能代用。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) struct TimerSlot {
    owner: UnitId,
    slot: ValueSlot,
}

impl TimerSlot {
    pub(in crate::engine) fn belongs_to(self, owner: UnitId, slot: ValueSlot) -> bool {
        (owner, slot) == (self.owner, self.slot)
    }
}

impl<'a, F: DamageFormula> state::Writes<'_, 'a, F> {
    /// 设置和取消保留赋值追踪，时钟推进与变速静默同步。同刻更新共用一次提交。
    pub(in crate::engine) fn start_timer(&mut self, timer: TimerSlot, amount: f64) {
        let TimerSlot { owner, slot } = timer;
        self.store_field(owner, owner, ValueField::Slot(slot), amount);
    }

    pub(in crate::engine) fn advance_timer(&mut self, timer: TimerSlot, amount: f64) {
        self.state.units[timer.owner]
            .balances
            .dynamic_values
            .write(timer.slot, amount);
    }

    /// 变身继承前身的最新值，入场效果之前按新实体的声明收紧余额。
    pub(in crate::engine) fn limit_inherited_fields(
        &mut self,
        entity: UnitId,
    ) -> Result<(), String> {
        let rules = self.state.rules();
        let Some(limits) = rules.resource_limits.get(&self.state.rule_id(entity)) else {
            return Ok(());
        };
        let values = &self.state.units[entity].dynamic_values;
        let mut fields = Vec::with_capacity(limits.len());
        for key in limits.keys() {
            let amount = *values.get(key).ok_or("missing inherited resource")?;
            fields.push((key, amount));
        }
        self.restore_fields(entity, entity, fields)
    }

    /// 剩余回合属于变身时钟。先验证字段所有权，同笔更新调度计数与公开读数。
    pub(in crate::engine) fn form_countdown(&mut self, remaining: u8) -> Result<(), String> {
        let form = self.state.form.as_ref().ok_or("missing form countdown")?;
        let entity = form.entity;
        let field = self.state.units[entity]
            .dynamic_values
            .field(&form.rule.remaining_resource)
            .ok_or("missing form countdown field")?;
        self.assign_field(
            entity,
            entity,
            field,
            f64::from(remaining),
            ChangeReason::FormClock,
        )?;
        self.state
            .form
            .as_mut()
            .ok_or("missing form countdown")?
            .remaining = remaining;
        Ok(())
    }

    /// 归还值只参与限幅和面板结算。变身实体保留退场快照。
    pub(in crate::engine) fn return_fields(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        keys: &[ValueKey],
    ) -> Result<(), String> {
        let mut fields = Vec::with_capacity(keys.len());
        for key in keys {
            let amount = *self.state.units[actor]
                .dynamic_values
                .get(key)
                .ok_or_else(|| format!("missing returned variable {key:?}"))?;
            fields.push((key, amount));
        }
        self.restore_fields(actor, recipient, fields)
    }

    /// 先收集整批最终值。上限优先，同一层保留声明顺序，静默写入沿用一般字段的限幅。
    fn restore_fields(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        mut fields: Vec<(&ValueKey, f64)>,
    ) -> Result<(), String> {
        let rules = self.state.rules();
        let owner = self.state.rule_id(recipient);
        if rules.resource_limits.contains_key(&owner) {
            fields.sort_by_key(|(key, _)| rules.resource_depth(owner, key));
        }
        for (key, amount) in fields {
            self.restore_dynamic_value(actor, recipient, key, amount)?;
        }
        Ok(())
    }

    /// 归还变身期间已结算的值。整批归还后统一刷新面板，跳过通知、续时和奖励。
    fn restore_dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        let field = self.state.units[recipient]
            .balances
            .dynamic_values
            .writable(key);
        self.assign_field(actor, recipient, field, amount, ChangeReason::Restore)
    }

    /// 同笔费用的回执字段与正式赋值共用限幅、通知和计数器规则。
    pub(in crate::engine::state) fn dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        let field = self.state.units[recipient]
            .balances
            .dynamic_values
            .writable(key);
        self.assign_field(actor, recipient, field, amount, ChangeReason::Assign)
    }

    /// 键、计数器和局部槽使用同一份限域。空槽首次写入建立比较基线。
    fn assign_field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        amount: f64,
        reason: ChangeReason,
    ) -> Result<(), String> {
        let change = self
            .state
            .field_assignment(recipient, field, amount, reason, &[])?;
        self.field(actor, recipient, field, change)
    }

    /// 写入和追踪使用同一字段地址，回调开始前完成。
    fn store_field(&mut self, _actor: UnitId, recipient: UnitId, field: ValueField, amount: f64) {
        let unit = &mut self.state.units[recipient];
        match field {
            ValueField::Slot(slot) => unit.balances.dynamic_values.write(slot, amount),
            ValueField::Counter(id) => {
                let before = unit.balances.dynamic_values.replace(id, amount);
                if before != amount
                    && unit
                        .value_rules
                        .iter()
                        .any(|r| r.id == id && r.damage_bonus)
                {
                    unit.modifiers.invalidate_currency_wars();
                }
            }
        }
        trace!(
            self.state,
            "dynamic_value",
            _actor,
            recipient,
            self.state.units[recipient]
                .dynamic_values
                .field_key(field)
                .clone()
                .as_str(),
            amount
        );
    }

    /// 旧参演者接口以一次回调为单位编辑计数器。只合并改过的字段，保留静默写入语义。
    pub(in crate::engine) fn performer_counters(
        &mut self,
        owner: UnitId,
        counters: &crate::model::performers::Counters,
    ) -> Result<(), String> {
        let previous = self.state.units[owner]
            .dynamic_values
            .bound
            .as_ref()
            .ok_or("missing performer counters")?;
        if previous.keys() != counters.keys() {
            return Err("changed performer counter layout".into());
        }
        let mut fields = Vec::new();
        for (index, key) in counters.keys().iter().enumerate() {
            let id =
                ResourceId::new(u8::try_from(index).map_err(|_| "too many performer counters")?);
            let value = finite(counters[id], "performer counter")?;
            if previous[id] != value {
                fields.push((key, value));
            }
        }
        self.restore_fields(owner, owner, fields)
    }

    /// 先核对整条上限依赖链，再一次提交。首个通知即可观察最终余额。
    pub(in crate::engine) fn field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        change: ValueChange,
    ) -> Result<(), String> {
        if let ValueField::Slot(slot) = field {
            self.state
                .check_slot(recipient, slot, SlotChange::Write(change.reason))?;
        }
        let dependents = self
            .state
            .dependent_changes(recipient, field, change, &[])?;
        self.stage_field(actor, recipient, field, change);
        for (dependent, adjusted) in dependents {
            self.stage_field(actor, recipient, dependent, adjusted);
        }
        Ok(())
    }

    fn stage_field(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        field: ValueField,
        change: ValueChange,
    ) {
        self.store_field(actor, recipient, field, change.after);
        if change.reason != ChangeReason::Restore {
            self.record_field(actor, recipient, field, change);
        }
    }

    pub(in crate::engine) fn ultimate(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        mut balance: state::UltimateBalance<'a>,
        change: ValueChange,
    ) -> Result<(), String> {
        match balance.storage {
            state::BalanceStorage::Field(field) => self.field(actor, recipient, field, change)?,
            state::BalanceStorage::Direct(_) => {
                balance.storage = state::BalanceStorage::Direct(change.after);
                self.state.units[recipient].balances.ultimate_resource = Some(balance);
            }
        }
        Ok(())
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 付款要求所有字段都能按原数额写入。整批检查通过后再为新标记分配槽位。
    pub(in crate::engine) fn prepare_payment_fields<'k>(
        &self,
        actor: UnitId,
        recipient: UnitId,
        values: impl IntoIterator<Item = (&'k ValueKey, f64)>,
    ) -> Result<PaymentFields<'k>, String> {
        // 先收齐本笔声明，允许同批写入上限和余额，通知顺序仍由声明顺序决定。
        let mut requested = Entries::<_, 3>::default();
        for (key, amount) in values {
            if requested.iter().any(|&(saved, _)| saved == key) {
                return Err(format!("duplicate payment field {key:?}"));
            }
            requested.push((key, finite(amount, "payment field")?));
        }
        let mut writes = Entries::default();
        for &(key, amount) in &requested {
            let change = if let Some(field) = self.units[recipient].dynamic_values.field(key) {
                if let ValueField::Slot(slot) = field {
                    self.check_slot(recipient, slot, SlotChange::Write(ChangeReason::Payment))?;
                }
                let change = self.field_assignment(
                    recipient,
                    field,
                    amount,
                    ChangeReason::Assign,
                    requested.as_slice(),
                )?;
                if change.after != amount {
                    return Err(format!("payment outside resource limits for {key:?}"));
                }
                change
            } else {
                ValueChange::assign(amount, amount, None, ChangeReason::Assign)
            };
            writes.push((key, change));
        }
        let mut adjusted = Vec::new();
        for &(key, change) in &writes {
            if let Some(field) = self.units[recipient].dynamic_values.field(key) {
                adjusted.extend(self.dependent_changes(
                    recipient,
                    field,
                    change,
                    writes.as_slice(),
                )?);
            }
        }
        Ok(PaymentFields {
            actor,
            recipient,
            writes,
            adjusted,
        })
    }

    /// 分配计时条、结算金额和清空字段都先核对当前时钟的写入权。
    fn check_slot(&self, owner: UnitId, slot: ValueSlot, change: SlotChange) -> Result<(), String> {
        if !matches!(change, SlotChange::Timer) && self.timer_owns_slot(owner, slot) {
            return Err(format!("use SetTimer to change active timer {slot:?}"));
        }
        if self.form_owns_slot(owner, slot) {
            return match change {
                SlotChange::Write(ChangeReason::FormClock) => Ok(()),
                SlotChange::Write(_) => Err("cannot change active form countdown".into()),
                SlotChange::Clear => Err("cannot clear active form countdown".into()),
                SlotChange::Timer => {
                    Err("cannot use SetTimer to change active form countdown".into())
                }
            };
        }
        Ok(())
    }

    /// 只有普通变量可以交出槽位。空槽留给调用方决定是否分配。
    fn unbound_slot(
        &self,
        owner: UnitId,
        key: &ValueKey,
        change: SlotChange,
    ) -> Result<Option<ValueSlot>, String> {
        let unit = &self.units[owner];
        let slot = unit.dynamic_values.slot(key);
        if unit.dynamic_values.resolve(key).is_some()
            || self.is_resource_field(owner, key)
            || slot.is_some_and(|slot| unit.slot_balance(slot).is_some())
        {
            return Err(if matches!(change, SlotChange::Timer) {
                format!("timer conflicts with resource {key:?}")
            } else {
                format!("cannot clear bound resource {key:?}")
            });
        }
        if let Some(slot) = slot {
            self.check_slot(owner, slot, change)?;
        }
        Ok(slot)
    }

    fn form_owns_slot(&self, owner: UnitId, slot: ValueSlot) -> bool {
        self.form.as_ref().is_some_and(|form| {
            form.entity == owner
                && self.units[owner]
                    .dynamic_values
                    .slot(&form.rule.remaining_resource)
                    == Some(slot)
        })
    }

    pub(in crate::engine) fn write_dynamic_value(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        key: &ValueKey,
        amount: f64,
    ) -> Result<(), String> {
        self.write_values(|write| write.dynamic_value(actor, recipient, key, amount))
    }

    pub(in crate::engine) fn write_slot(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        slot: ValueSlot,
        amount: f64,
    ) -> Result<(), String> {
        self.write_values(|write| {
            write.assign_field(
                actor,
                recipient,
                ValueField::Slot(slot),
                amount,
                ChangeReason::Assign,
            )
        })
    }

    pub(in crate::engine) fn write_resource(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        id: ResourceId,
        amount: f64,
    ) -> Result<(), String> {
        self.write_values(|write| {
            write.assign_field(
                actor,
                recipient,
                ValueField::Counter(id),
                amount,
                ChangeReason::Assign,
            )
        })
    }

    fn field_assignment(
        &self,
        recipient: UnitId,
        field: ValueField,
        amount: f64,
        reason: ChangeReason,
        assignments: &[(&ValueKey, f64)],
    ) -> Result<ValueChange, String> {
        let unit = &self.units[recipient];
        // 空槽首次写入建立基线。专属余额和计数器在建场时已有初值。
        let before = unit.dynamic_values.read_field(field).unwrap_or(amount);
        self.field_range_after(recipient, field, assignments)?
            .settle(before, Request::Set(amount), reason)
    }

    /// 计时条只占普通槽。重设同一计时条时复用已有绑定。
    pub(in crate::engine) fn timer_slot(
        &mut self,
        owner: UnitId,
        key: &ValueKey,
    ) -> Result<TimerSlot, String> {
        let slot = match self.unbound_slot(owner, key, SlotChange::Timer)? {
            Some(slot) => slot,
            None => self.units[owner].balances.dynamic_values.reserve(key),
        };
        Ok(TimerSlot { owner, slot })
    }

    pub(in crate::engine::state) fn notify_field(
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
        let Some(slot) = self.unbound_slot(owner, key, SlotChange::Clear)? else {
            return Ok(());
        };
        self.write_values(|write| {
            write.state.units[owner]
                .balances
                .dynamic_values
                .clear_slot(slot);
            Ok(())
        })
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
    fn counter_flush_uses_the_new_ceiling_even_when_the_balance_is_registered_first() {
        let owner = UnitId(0);
        let mut scene = duel();
        scene
            .mechanics
            .dynamic_values
            .insert(owner, [("charge".into(), 3.), ("cap".into(), 3.)].into());
        scene
            .mechanics
            .resource_limits
            .entry(owner)
            .or_default()
            .insert(
                "charge".into(),
                ResourceLimit {
                    domain: ResourceDomain::Integer,
                    minimum: 0.,
                    maximum: ResourceMaximum::Variable("cap".into()),
                },
            );
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let mut counters = Counters::new(&["charge", "cap"]);
        state.units[owner]
            .balances
            .dynamic_values
            .bind(owner, counters.clone())
            .unwrap();
        for (desired, cap, actual) in [(9., 10., 9.), (9., 4., 4.)] {
            counters[ResourceId::new(0)] = desired;
            counters[ResourceId::new(1)] = cap;
            state
                .write_values(|writes| writes.performer_counters(owner, &counters))
                .unwrap();
            assert_eq!(state.value(owner, &"charge".into()), Some(actual));
            assert_eq!(state.value(owner, &"cap".into()), Some(cap));
        }
    }

    #[test]
    fn generic_access_to_registered_counters_preserves_rewards_and_timer_ownership() {
        use crate::expression::Expression;
        let mut scene = duel();
        let owner = UnitId(0);
        scene
            .mechanics
            .dynamic_values
            .entry(owner)
            .or_default()
            .insert("stock".into(), 1.);
        scene
            .mechanics
            .resource_limits
            .entry(owner)
            .or_default()
            .insert(
                "stock".into(),
                ResourceLimit {
                    minimum: 0.,
                    maximum: ResourceMaximum::Fixed(4.),
                    domain: ResourceDomain::Integer,
                },
            );
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let unit = &mut state.units[owner];
        unit.balances
            .dynamic_values
            .bind(owner, Counters::new(&["stock"]))
            .unwrap();
        static RULES: &[DynamicValueRule] = &[DynamicValueRule {
            id: ResourceId::new(0),
            ultimate_balance: false,
            damage_bonus: true,
            extend_buffs: None,
            on_gain: Some(|_, before, after| {
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: after - before,
                }]
            }),
        }];
        unit.value_rules = RULES;
        let revision = unit.modifiers.currency_wars_revision;
        let before = unit.energy;
        let add = |key: &str| Effect::ChangeResource {
            resource: Resource::Unit {
                unit: owner,
                kind: UnitResource::Variable { key: key.into() },
            },
            operation: ResourceOperation::Add,
            amount: Expression::Constant { value: 5. },
            on_result: vec![Effect::SetDynamicValue {
                target: Target::SelfUnit,
                key: "excess".into(),
                value: ResourceChangeField::Overflow.read(),
            }],
        };
        state.apply(owner, "reward", None, add("stock")).unwrap();
        assert_eq!(state.value(owner, &"stock".into()), Some(4.));
        assert_eq!(state.value(owner, &"excess".into()), Some(2.));
        assert_eq!(
            state.units[owner].modifiers.currency_wars_revision,
            revision + 1
        );
        assert_eq!(state.units[owner].energy, before + 3.);
        state
            .set_timer(owner, &"clock".into(), 100., 50., None)
            .unwrap();
        assert!(state
            .apply(owner, "clock", None, add("clock"))
            .unwrap_err()
            .contains("SetTimer"));
        assert_eq!(state.value(owner, &"clock".into()), Some(50.));
        assert!(state.dynamic_scopes.resource.is_none());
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
            .balances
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
            .balances
            .dynamic_values
            .bind(owner, Counters::new(&["counter"]))
            .unwrap();
        state.units[owner].value_rules = RULES;
        state
            .write_dynamic_value(owner, owner, &counter, 3.)
            .unwrap();
        state
            .write_values(|write| write.restore_dynamic_value(owner, owner, &marker, 4.))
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
                unit.balances
                    .dynamic_values
                    .bind(owner, Counters::new(&["balance"]))
                    .unwrap();
                unit.balances.ultimate_resource.as_mut().unwrap().storage =
                    state::BalanceStorage::Field(ValueField::Counter(ResourceId::new(0)));
                unit.value_rules = RULES;
            }
            let revision = unit.modifiers.currency_wars_revision;
            state
                .write_values(|write| write.restore_dynamic_value(owner, owner, &key, 20.))
                .unwrap();
            assert_eq!(state.value(owner, &key), Some(8.));
            state.write_dynamic_value(owner, owner, &key, 12.).unwrap();
            state
                .write_values(|write| write.restore_dynamic_value(owner, owner, &key, -5.))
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
        state
            .write_values(|write| write.restore_dynamic_value(owner, owner, &key, 4.))
            .unwrap();
        state.write_dynamic_value(owner, owner, &key, 8.).unwrap();
        assert_eq!(state.units[owner].energy, 4.);
        state.set_timer(owner, &key, 100., 5., None).unwrap();
        let error = state
            .write_values(|write| write.restore_dynamic_value(owner, owner, &key, 7.))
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
            .balances
            .dynamic_values
            .bind(UnitId(0), Counters::new(&["counter"]))
            .unwrap();
        state.units[0].value_rules = &RULES;
        let before = state.units[0].modifiers.currency_wars_revision;
        state
            .write_values(|write| write.restore_dynamic_value(UnitId(0), UnitId(0), &key, 2.))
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
