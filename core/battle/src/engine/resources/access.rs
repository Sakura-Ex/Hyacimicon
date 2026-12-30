//! 模型中的定位在求值时绑定。余额只从实际持有者读取，不缓存场景初值。
use super::*;
use crate::engine::{operations::ValueContext, state::ValueField};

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
                target,
                Target::SelfUnit
                    | Target::OwnedMemosprite
                    | Target::MemospriteOwner
                    | Target::EnemySummoner
                    | Target::ActionCaster
                    | Target::AbilityTarget
                    | Target::AbilityTargetMemosprite
                    | Target::ContextTarget
                    | Target::EventSource
                    | Target::EventTarget
            ) {
                return Err(format!(
                    "resource query needs a single binding, got {target:?}"
                ));
            }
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
        let account = match resource {
            Resource::Target { target, kind } => {
                let id = self.expression_target(owner, *target)?;
                self.unit_account(id, kind)?
            }
            Resource::Unit { unit, kind } => {
                self.require_resource_owner(*unit)?;
                self.unit_account(*unit, kind)?
            }
            Resource::SkillPoints { side } => self.team_account(owner, *side),
            Resource::Punchlines => Account::Punchlines,
        };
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

    fn unit_account(&self, id: UnitId, kind: &UnitResource) -> Result<Account, String> {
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
            Account::Banger(id) => {
                let cap = self
                    .rules()
                    .banger_guards
                    .get(&id)
                    .map_or(f64::INFINITY, |guard| self.banger_cap(id, guard));
                (self.banger(id), Range::capped(cap))
            }
        })
    }
}
