//! 数值域与限幅。声明只引用已有余额，读、写和付款校验都从当前持有者解析上限。
use super::*;
use crate::engine::state::ValueField;

/// 增减保留有符号的请求量。设值保留目标值，底层直接写端点。
#[derive(Clone, Copy)]
pub(in crate::engine) enum Request {
    Delta(f64),
    Set(f64),
}

impl Request {
    pub(in crate::engine) fn value(self) -> f64 {
        match self {
            Self::Delta(n) | Self::Set(n) => n,
        }
    }
}

/// 无界字段以无穷表示缺省端点，所有写入量、实际余额与报告值仍须有限。
#[derive(Clone, Copy)]
pub(in crate::engine) struct Range {
    pub(super) minimum: f64,
    pub(in crate::engine) maximum: f64,
    domain: ResourceDomain,
}

impl Range {
    pub(in crate::engine) fn capped(maximum: f64) -> Self {
        Self {
            minimum: 0.,
            maximum,
            domain: ResourceDomain::Real,
        }
    }

    pub(super) fn points(maximum: u8) -> Self {
        Self {
            domain: ResourceDomain::Integer,
            ..Self::capped(f64::from(maximum))
        }
    }

    fn field(
        limit: Option<&ResourceLimit>,
        ceiling: Option<f64>,
        ultimate: Option<f64>,
    ) -> Result<Self, String> {
        let mut range = if let Some(limit) = limit {
            let maximum = match limit.maximum {
                ResourceMaximum::Fixed(n) => n,
                ResourceMaximum::Variable(_) => ceiling.ok_or("missing resource maximum field")?,
            };
            let range = Self {
                minimum: limit.minimum,
                maximum,
                domain: limit.domain,
            };
            range.balance(range.minimum)?;
            range.balance(range.maximum)?;
            range
        } else {
            Self {
                minimum: f64::NEG_INFINITY,
                maximum: f64::INFINITY,
                domain: ResourceDomain::Real,
            }
        };
        if let Some(maximum) = ultimate {
            range.minimum = range.minimum.max(0.);
            let maximum = if range.domain == ResourceDomain::Integer {
                maximum.floor()
            } else {
                maximum
            };
            range.maximum = range.maximum.min(maximum);
        }
        if range.minimum > range.maximum {
            return Err("resource maximum below minimum".into());
        }
        Ok(range)
    }

    fn balance(self, value: f64) -> Result<(), String> {
        finite(value, "resource balance or limit")?;
        if self.domain == ResourceDomain::Integer
            && (value.fract() != 0. || value.abs() > 9_007_199_254_740_991.)
        {
            return Err("resource balance and limits must be safe integers".into());
        }
        Ok(())
    }

    pub(in crate::engine) fn settle(
        self,
        before: f64,
        request: Request,
        reason: ChangeReason,
    ) -> Result<ValueChange, String> {
        self.balance(before)?;
        let amount = finite(request.value(), "resource request")?;
        if self.domain == ResourceDomain::Integer && amount.fract() != 0. {
            return Err("resource change must be an integer".into());
        }
        let settle = match self.domain {
            ResourceDomain::Integer => ValueChange::bounded_integer,
            ResourceDomain::Real => ValueChange::bounded,
        };
        let change = settle(before, request, self.minimum, self.maximum, reason);
        self.balance(change.after)?;
        for value in [change.actual, change.overflow, change.underflow] {
            finite(value, "resource change")?;
        }
        Ok(change)
    }
}

impl Mechanics {
    /// 一项余额至多有一个上限来源。来源在批量归还时先写入，环在建场时拒绝。
    pub(in crate::engine) fn resource_depth(&self, owner: UnitId, key: &ValueKey) -> Option<usize> {
        let Some(limits) = self.resource_limits.get(&owner) else {
            return Some(0);
        };
        let mut depth = 0;
        let mut current = key;
        while let Some(limit) = limits.get(current) {
            let ResourceMaximum::Variable(parent) = &limit.maximum else {
                break;
            };
            depth += 1;
            if depth > limits.len() || parent == key {
                return None;
            }
            current = parent;
        }
        Some(depth)
    }

    pub(in crate::engine) fn validate_resource_limits(&self) -> Result<(), String> {
        for (&owner, limits) in &self.resource_limits {
            for (key, limit) in limits {
                let validate = || {
                    let amount = |key: &ValueKey| {
                        self.dynamic_values
                            .get(&owner)
                            .and_then(|values| values.get(key))
                            .copied()
                            .filter(|_| !key.is_empty())
                            .ok_or_else(|| format!("missing resource field {key:?}"))
                    };
                    if self
                        .transformations
                        .values()
                        .any(|form| form.entity_id == owner && form.remaining_resource == *key)
                    {
                        return Err("form countdown cannot be a bounded resource".into());
                    }
                    let initial = amount(key)?;
                    let ceiling = match &limit.maximum {
                        ResourceMaximum::Fixed(_) => None,
                        ResourceMaximum::Variable(cap) => {
                            self.resource_depth(owner, key)
                                .ok_or("cyclic resource maximum")?;
                            Some(amount(cap)?)
                        }
                    };
                    let ultimate = self
                        .resources
                        .get(&owner)
                        .filter(|r| r.dynamic_key.as_ref() == Some(key))
                        .map(|r| r.maximum);
                    let range = Range::field(Some(limit), ceiling, ultimate)?;
                    range.balance(initial)?;
                    if !(range.minimum..=range.maximum).contains(&initial) {
                        return Err("initial value outside resource limits".into());
                    }
                    Ok(())
                };
                validate().map_err(|e: String| format!("resource {owner}/{key:?}: {e}"))?;
            }
        }
        Ok(())
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 限域字段和提供上限的字段必须始终有值，计时条也不能取得它们的写入权。
    pub(in crate::engine) fn is_resource_field(&self, owner: UnitId, key: &ValueKey) -> bool {
        self.rules()
            .resource_limits
            .get(&self.rule_id(owner))
            .is_some_and(|limits| {
                limits.contains_key(key)
                    || limits.values().any(|rule| {
                        matches!(&rule.maximum, ResourceMaximum::Variable(cap) if cap == key)
                    })
            })
    }

    /// 广度优先检查上限收缩。每个字段只有一个上限来源，循环已在装配时排除。
    pub(in crate::engine) fn dependent_changes(
        &self,
        owner: UnitId,
        mut field: ValueField,
        mut change: ValueChange,
        payments: &[(&ValueKey, ValueChange)],
    ) -> Result<Vec<(ValueField, ValueChange)>, String> {
        let mut pending = Vec::new();
        let Some(limits) = self.rules().resource_limits.get(&self.rule_id(owner)) else {
            return Ok(pending);
        };
        let unit = &self.units[owner];
        let values = &unit.dynamic_values;
        let mut next = 0;
        loop {
            let source = values.field_key(field);
            for (key, limit) in limits {
                if !matches!(&limit.maximum, ResourceMaximum::Variable(cap) if cap == source) {
                    continue;
                }
                let target = values.field(key).ok_or("missing bounded resource field")?;
                let before = values
                    .read_field(target)
                    .ok_or("missing bounded resource value")?;
                let ultimate = unit
                    .field_balance(target)
                    .map(|balance| balance.current_maximum(unit, || self.elation_promoted(owner)));
                let range = Range::field(Some(limit), Some(change.after), ultimate)?;
                if let Some((_, payment)) = payments.iter().find(|(name, _)| *name == key) {
                    if !(range.minimum..=range.maximum).contains(&payment.after) {
                        return Err(format!("payment outside resource limits for {key:?}"));
                    }
                    continue;
                }
                let adjusted = range.settle(before, Request::Set(before), change.reason)?;
                if adjusted.actual != 0. {
                    pending.push((target, adjusted));
                }
            }
            let Some(&entry) = pending.get(next) else {
                break;
            };
            (field, change) = entry;
            next += 1;
        }
        Ok(pending)
    }

    pub(in crate::engine) fn field_range(
        &self,
        owner: UnitId,
        field: ValueField,
    ) -> Result<Range, String> {
        self.field_range_after(owner, field, &[])
    }

    /// 明确指定了新上限时，整笔付款都按新值试算。其余字段从当前余额取上限。
    pub(in crate::engine) fn field_range_after(
        &self,
        owner: UnitId,
        field: ValueField,
        assignments: &[(&ValueKey, f64)],
    ) -> Result<Range, String> {
        let unit = &self.units[owner];
        let ultimate = unit
            .field_balance(field)
            .map(|balance| balance.current_maximum(unit, || self.elation_promoted(owner)));
        let limit = self
            .rules()
            .resource_limits
            .get(&self.rule_id(owner))
            .and_then(|limits| limits.get(unit.dynamic_values.field_key(field)));
        let ceiling = limit.and_then(|limit| match &limit.maximum {
            ResourceMaximum::Fixed(_) => None,
            ResourceMaximum::Variable(key) => assignments
                .iter()
                .find_map(|&(name, amount)| (name == key).then_some(amount))
                .or_else(|| unit.dynamic_values.get(key).copied()),
        });
        Range::field(limit, ceiling, ultimate)
    }

    /// 选招、守护和储备补点共用扣款资格。最低余额及上限之外的点数不能用于付款。
    /// 回执按舍入前的目标余额计算缺口。即使余额舍入到下限，仍拒绝越界请求。
    /// 返回足额支付后的值，最终提交仍由整批付款校验字段关系和独占槽。
    pub(in crate::engine) fn field_debit(
        &self,
        owner: UnitId,
        key: &ValueKey,
        cost: f64,
    ) -> Result<Option<f64>, String> {
        if finite(cost, "payment cost")? < 0. {
            return Err("payment cost must be nonnegative".into());
        }
        let values = &self.units[owner].dynamic_values;
        let Some(field) = values.field(key) else {
            return Ok(None);
        };
        let Some(before) = values.read_field(field) else {
            return Ok(None);
        };
        // 先校验请求的数值域，防止大整数减去小数后舍入成另一笔合法费用。
        let debit = self.field_range(owner, field)?.settle(
            before,
            Request::Delta(-cost),
            ChangeReason::Payment,
        )?;
        if before < cost
            || (cost > 0. && debit.actual == 0.)
            || debit.underflow > 0.
            || debit.overflow > 0.
        {
            return Ok(None);
        }
        Ok(Some(debit.after))
    }

    pub(in crate::engine) fn ultimate_range(
        &self,
        owner: UnitId,
        balance: UltimateBalance<'_>,
    ) -> Result<Range, String> {
        match balance.storage {
            state::BalanceStorage::Field(field) => self.field_range(owner, field),
            state::BalanceStorage::Direct(_) => Ok(Range::capped(
                balance.current_maximum(&self.units[owner], || self.elation_promoted(owner)),
            )),
        }
    }
}
