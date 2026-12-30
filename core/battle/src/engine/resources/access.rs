//! 模型中的定位在求值时绑定。余额只从实际持有者读取，不缓存场景初值。
use super::*;
use crate::engine::{
    operations::{TargetPlan, TargetValidity, Targets, ValueContext},
    outcome::OutcomeAmounts,
    state::ValueField,
};
use crate::expression::Expression;
use crate::model::{EffectStatus, OutcomeKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Account {
    Energy(UnitId),
    Ultimate(UnitId),
    Points(usize),
    Field(UnitId, ValueField),
    Punchlines,
    Banger(UnitId),
}

impl Resource {
    /// 校验无需战斗状态即可确定的引用。动态目标和按顺序创建的字段在访问时解析。
    pub(in crate::engine) fn validate_binding(
        &self,
        rules: &Mechanics,
        declared: usize,
    ) -> Result<(), String> {
        let kind = match self {
            Self::Target { kind, .. } => kind,
            Self::Unit { unit, kind } => {
                if unit.index() >= declared {
                    return Err(format!("undeclared resource owner {unit}"));
                }
                if let UnitResource::Local { id } = kind {
                    id.registered_key(rules.variable_keys.get(unit))?;
                }
                if matches!(kind, UnitResource::Ultimate) && !rules.resources.contains_key(unit) {
                    return Err(format!("missing ultimate resource for {unit}"));
                }
                kind
            }
            Self::SkillPoints { .. } | Self::Punchlines => return Ok(()),
        };
        if matches!(kind, UnitResource::Variable { key } if key.is_empty()) {
            return Err("empty resource key".into());
        }
        Ok(())
    }

    pub(in crate::engine) fn validate_query(
        &self,
        rules: &Mechanics,
        declared: usize,
    ) -> Result<(), String> {
        self.validate_binding(rules, declared)?;
        if let Some(target) = self.target() {
            if !matches!(
                TargetPlan::effect(target, TargetValidity::Living)?,
                TargetPlan::Reference(..)
            ) {
                return Err(format!(
                    "resource query needs a single binding, got {target:?}"
                ));
            }
        }
        Ok(())
    }
}

impl ResourceOperation {
    fn request(self, amount: f64) -> Result<Request, String> {
        let n = finite(amount, "resource request")?;
        if self != Self::Set && n < 0. {
            return Err("resource addition and subtraction require a nonnegative amount".into());
        }
        Ok(match self {
            Self::Add => Request::Delta(n),
            Self::Subtract => Request::Delta(-n),
            Self::Set => Request::Set(n),
        })
    }
}

impl Resource {
    pub(in crate::engine) fn validate_update(
        &self,
        rules: &Mechanics,
        declared: usize,
        operation: ResourceOperation,
        amount: &Expression,
    ) -> Result<(), String> {
        self.validate_binding(rules, declared)?;
        if let Some(target) = self.target() {
            TargetPlan::effect(target, TargetValidity::Living)?;
        }
        let Expression::Constant { value } = amount else {
            return Ok(());
        };
        operation.request(*value)?;
        let integer = match self {
            Self::SkillPoints { .. }
            | Self::Target {
                kind: UnitResource::SkillPoints,
                ..
            }
            | Self::Unit {
                kind: UnitResource::SkillPoints,
                ..
            } => true,
            Self::Unit { unit, kind } => {
                let key = match kind {
                    UnitResource::Variable { key } => Some(key),
                    UnitResource::Local { id } => {
                        Some(id.registered_key(rules.variable_keys.get(unit))?)
                    }
                    UnitResource::Ultimate => rules
                        .resources
                        .get(unit)
                        .and_then(|r| r.dynamic_key.as_ref()),
                    _ => None,
                };
                key.and_then(|key| rules.resource_limits.get(unit)?.get(key))
                    .is_some_and(|limit| limit.domain == ResourceDomain::Integer)
            }
            _ => false,
        };
        if integer && value.fract() != 0. {
            return Err("resource change must be an integer".into());
        }
        Ok(())
    }
}

impl<F: DamageFormula> ValueContext<'_, '_, F> {
    pub(in crate::engine) fn query_resource(
        &mut self,
        owner: UnitId,
        resource: &Resource,
        field: ResourceField,
    ) -> Result<f64, String> {
        let target = resource
            .target()
            .map(|target| self.expression_target(owner, target))
            .transpose()?;
        let account = self.resolve_resource(owner, resource, target)?;
        let (value, range) = self.resource_snapshot(account)?;
        match field {
            ResourceField::Amount => finite(value, "resource balance"),
            ResourceField::Minimum => finite(range.minimum, "resource minimum"),
            ResourceField::Maximum => finite(range.maximum, "resource maximum"),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn team_account(&self, owner: UnitId, side: TargetSide) -> Account {
        Account::Points(self.side(owner) ^ usize::from(side == TargetSide::Opposing))
    }

    fn require_resource_owner(&self, unit: UnitId) -> Result<(), String> {
        if self
            .units
            .get(unit.index())
            .is_none_or(|u| u.entry.is_none())
            || self.is_opening_event(unit)
        {
            return Err(format!("resource owner {unit} has not entered"));
        }
        Ok(())
    }

    fn resolve_resource(
        &self,
        owner: UnitId,
        resource: &Resource,
        target: Option<UnitId>,
    ) -> Result<Account, String> {
        let (id, kind) = match resource {
            Resource::Target { kind, .. } => (target.ok_or("missing resource target")?, kind),
            Resource::Unit { unit, kind } => {
                self.require_resource_owner(*unit)?;
                (*unit, kind)
            }
            Resource::SkillPoints { side } => return Ok(self.team_account(owner, *side)),
            Resource::Punchlines => return Ok(Account::Punchlines),
        };
        let values = &self.units[id].dynamic_values;
        Ok(match kind {
            UnitResource::Energy => Account::Energy(id),
            UnitResource::Ultimate => Account::Ultimate(id),
            UnitResource::SkillPoints => Account::Points(self.side(id)),
            UnitResource::Banger => Account::Banger(id),
            UnitResource::Variable { key } => Account::Field(
                id,
                values
                    .field(key)
                    .ok_or_else(|| format!("missing resource field {id}/{key:?}"))?,
            ),
            UnitResource::Local { id: slot } => {
                Account::Field(id, ValueField::Slot(values.local_slot(*slot)?))
            }
        })
    }

    fn resource_snapshot(&self, account: Account) -> Result<(f64, Range), String> {
        Ok(match account {
            Account::Energy(id) => {
                let unit = &self.units[id];
                (unit.energy, Range::capped(unit.spec.max_energy))
            }
            Account::Ultimate(id) => {
                let unit = &self.units[id];
                let balance = unit
                    .ultimate_resource
                    .ok_or("target has no ultimate resource")?;
                (balance.amount(unit), self.ultimate_range(id, balance)?)
            }
            Account::Points(side) => (
                f64::from(self.skill_points()[side]),
                Range::points(self.sp_max(side)),
            ),
            Account::Field(id, field) => {
                let values = &self.units[id].dynamic_values;
                let value = values.read_field(field).ok_or_else(|| {
                    format!("missing resource field {id}/{:?}", values.field_key(field))
                })?;
                (value, self.field_range(id, field)?)
            }
            Account::Punchlines => (self.punchlines(), Range::capped(f64::INFINITY)),
            Account::Banger(id) => (self.banger(id), self.banger_range(id)),
        })
    }
}

impl Request {
    /// 旧通知使用有符号意图。设值结果本身仍保存目标余额。
    pub(in crate::engine) fn signed(self, before: f64) -> f64 {
        match self {
            Request::Delta(n) => n,
            Request::Set(n) => n - before,
        }
    }
}

impl<T: Into<f64>> From<ValueChange<T>> for ResourceReceipt {
    fn from(change: ValueChange<T>) -> Self {
        Self {
            before: change.before.into(),
            after: change.after.into(),
            requested: change.requested,
            actual: change.actual,
            overflow: change.overflow,
            underflow: change.underflow,
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 一次只结算一个已定位的余额。写入、通知和后续表达式持有同一份变更。
    pub(super) fn apply_resource(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        account: Account,
        request: Request,
        origin: ResourceOrigin,
    ) -> Result<ResourceReceipt, String> {
        let change = match account {
            Account::Energy(id) => {
                let (before, range) = self.resource_snapshot(account)?;
                let change = if self.units[id].spec.max_energy == 0.
                    && self.units[id].ultimate_resource.is_some()
                {
                    ValueChange::conversion_only(before, request.value(), origin)
                } else {
                    range.settle(before, request, ChangeReason::Energy(origin))?
                };
                let requested_delta = finite(request.signed(before), "energy change")?;
                self.commit_energy(actor, id, action, change, requested_delta)?;
                change
            }
            Account::Points(side) => {
                let change = ValueChange::point_request(
                    self.skill_points()[side],
                    request,
                    self.sp_max(side),
                    ChangeReason::SkillPoints(origin),
                )?;
                self.commit_points(
                    actor,
                    action,
                    side,
                    change,
                    request.signed(f64::from(change.before)),
                )?;
                return Ok(change.into());
            }
            Account::Ultimate(id) => {
                let (before, range) = self.resource_snapshot(account)?;
                let change = range.settle(before, request, ChangeReason::Ultimate)?;
                let balance = self.units[id]
                    .ultimate_resource
                    .ok_or("target has no ultimate resource")?;
                self.write_ultimate_resource(actor, id, action, balance, change)?;
                change
            }
            Account::Field(id, field) => {
                let (before, range) = self.resource_snapshot(account)?;
                let change = range.settle(before, request, ChangeReason::Assign)?;
                self.write_values(|writes| writes.field(actor, id, field, change))?;
                change
            }
            Account::Punchlines => self.change_punchlines(Some(actor), action, request, None)?,
            Account::Banger(id) => self.change_banger(id, request, None)?,
        };
        Ok(change.into())
    }

    /// 一次效果内每个阵营的共享余额只处理一次，资格沿用原目标遍历。
    pub(in crate::engine) fn change_resource(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        resource: &Resource,
        operation: ResourceOperation,
        amount: &Expression,
        on_result: &[Effect],
    ) -> Result<(), String> {
        let mut teams = [false; 2];
        let mut execute = |state: &mut Self, target| {
            let account = state.resolve_resource(actor, resource, target)?;
            if let Account::Points(side) = account {
                if std::mem::replace(&mut teams[side], true) {
                    return Ok(());
                }
            }
            let request = operation.request(state.effect_value(actor, action, amount)?)?;
            // 入账通知可能让接收者换命。本笔沿用入账前的生命和结算层保存的数值。
            let recipient = target.map(|id| {
                let mut frame = state
                    .target_context()
                    .frame
                    .unwrap_or_else(|| state.target_scope(state.bound_target(), 1));
                if resource.target() == Some(Target::AbilityTarget) {
                    frame.impact = crate::engine::state::ContextImpact::Primary;
                }
                frame
                    .selection_count
                    .get_or_insert(std::num::NonZeroUsize::MIN);
                (state.unit_life(id), frame)
            });
            let receipt = state.apply_resource(actor, action, account, request, FixedEffect)?;
            state.record_outcome(
                OutcomeKind::Resource,
                recipient,
                EffectStatus::Applied,
                OutcomeAmounts {
                    requested: receipt.requested,
                    actual: receipt.actual,
                    overflow: receipt.overflow,
                    underflow: receipt.underflow,
                    ..Default::default()
                },
            );
            if on_result.is_empty() {
                return Ok(());
            }
            let previous = state.dynamic_scopes.resource.replace(receipt);
            let result = state.apply_effects(actor, action, on_result);
            state.dynamic_scopes.resource = previous;
            result
        };
        // 直接沿用当前接收者时，金额和结果列表共享外层的序号、中心和人数。
        let (targets, mut frame) = match resource {
            Resource::Unit { unit, .. } => {
                self.require_resource_owner(*unit)?;
                (
                    Targets::one(*unit),
                    self.target_scope(self.bound_target(), 1),
                )
            }
            Resource::Target {
                target: Target::ContextTarget,
                ..
            } => {
                return self.for_each_effect_target(
                    actor,
                    action,
                    Target::ContextTarget,
                    |state, id| execute(state, Some(id)),
                );
            }
            Resource::Target {
                target: Target::SelfUnit,
                kind: UnitResource::Energy,
            } if self.away_during_form(actor) => {
                // 暂离的原主仍可直接给自己回能。
                let frame = self.target_scope(self.bound_target(), 1);
                return self.with_target_scope(actor, frame, |state| execute(state, Some(actor)));
            }
            Resource::Target { target, .. } => {
                TargetPlan::effect(*target, TargetValidity::Living)?.select(self, actor, action)?
            }
            Resource::SkillPoints { .. } | Resource::Punchlines => return execute(self, None),
        };
        frame.from_primary |= resource.target() == Some(Target::AbilityTarget);
        // 入选位置和人数固定在首笔写入前。上一人的回调可能令搭档或下一名接收者失效。
        self.for_each_active(actor, targets.occurrences(frame), |state, occurrence| {
            let target = occurrence.target;
            if TargetValidity::Living.accepts(state, target) {
                occurrence.apply(state, |state| execute(state, Some(target)))?;
            }
            Ok(())
        })
    }
}
