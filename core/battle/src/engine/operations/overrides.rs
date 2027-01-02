//! 技能槽以动作表下标绑定。状态簿决定当前形态和各项标价，付款和查询共用同一读法。
use super::*;
use crate::engine::modifier_index::ModifierIndex;

pub(in crate::engine) struct BoundOverride {
    slot: ActionId,
    modifier: ModifierId,
    replacement: Option<ActionId>,
    points: Option<u8>,
    energy: Option<f64>,
}

impl ActionTable<'_> {
    pub(in crate::engine) fn bind_overrides(
        &self,
        owner: UnitId,
        rules: &Mechanics,
        modifiers: &ModifierIndex<'_>,
    ) -> Result<Vec<BoundOverride>, String> {
        let mut bound = Vec::<BoundOverride>::new();
        let unique = |name: &str| match *self.named(name) {
            [id] if !name.trim().is_empty() && self.get(id).kind.is_active() => Ok(id),
            _ => Err(format!(
                "skill override needs a unique active action {owner:?}/{name:?}"
            )),
        };
        for rule in rules.skill_overrides.get(&owner).into_iter().flatten() {
            let slot = unique(&rule.slot)?;
            let modifier = modifiers.required(&rule.modifier)?;
            let replacement = rule.replacement.as_deref().map(unique).transpose()?;
            let kind = self.get(slot).kind;
            if replacement.is_some_and(|other| other == slot || self.get(other).kind != kind)
                || (replacement.is_none() && rule.sp_cost.is_none() && rule.energy_cost.is_none())
                || rule.energy_cost.is_some_and(|cost| {
                    !cost.is_finite()
                        || cost < 0.
                        || (kind == ActionKind::Ultimate
                            && rules.resources.contains_key(&owner)
                            && cost != 0.)
                })
                || bound.iter().any(|r| {
                    (r.slot == slot && r.modifier == modifier)
                        || r.replacement == Some(slot)
                        || replacement == Some(r.slot)
                        || (replacement.is_some() && replacement == r.replacement && slot != r.slot)
                })
            {
                return Err(format!(
                    "invalid skill override {owner:?}/{:?} for {:?}",
                    rule.slot, rule.modifier
                ));
            }
            bound.push(BoundOverride {
                slot,
                modifier,
                replacement,
                points: rule.sp_cost,
                energy: rule.energy_cost,
            });
        }
        Ok(bound)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Price {
    pub(super) points: u8,
    pub(super) energy: f64,
}

impl state::CombatUnit<'_> {
    /// 读取一个字段时只比较提供该字段的有效状态，叠层沿用原安装顺序。
    fn override_value<T>(
        &self,
        slot: ActionId,
        value: impl Fn(&BoundOverride) -> Option<T>,
    ) -> Option<T> {
        self.spec
            .actions
            .choices
            .overrides
            .iter()
            .filter(|r| r.slot == slot)
            .filter_map(|r| {
                let v = value(r)?;
                let serial = self
                    .modifiers
                    .instances_from(None)
                    .filter(|m| m.state.id == r.modifier)
                    .map(|m| m.serial)
                    .max()?;
                Some((serial, v))
            })
            .max_by_key(|(serial, _)| *serial)
            .map(|(_, v)| v)
    }

    fn base_slot(&self, id: ActionId) -> ActionId {
        self.spec
            .actions
            .choices
            .overrides
            .iter()
            .find(|r| r.replacement == Some(id))
            .map_or(id, |r| r.slot)
    }

    pub(in crate::engine) fn mapped_slot(&self, id: ActionId) -> ActionId {
        self.override_value(id, |r| r.replacement).unwrap_or(id)
    }

    pub(in crate::engine) fn active_slot(&self, id: ActionId) -> bool {
        self.mapped_slot(self.base_slot(id)) == id
    }

    /// 先排除替代定义，再从原槽顺序取出当前生效的动作。
    pub(super) fn menu_slot(&self, id: ActionId) -> Option<ActionId> {
        (self.base_slot(id) == id).then(|| self.mapped_slot(id))
    }

    fn override_slot(&self, action: &Action) -> Option<ActionId> {
        let table = &self.spec.actions;
        if table.choices.overrides.is_empty() {
            return None;
        }
        match *table.named(&action.id) {
            [id] if table.still_binds(id, action) => Some(self.base_slot(id)),
            _ => None,
        }
    }

    pub(super) fn price(&self, action: &Action) -> Price {
        let base = self.override_slot(action);
        Price {
            points: base
                .and_then(|s| self.override_value(s, |r| r.points))
                .unwrap_or(action.sp_cost),
            energy: base
                .and_then(|s| self.override_value(s, |r| r.energy))
                .unwrap_or(action.energy_cost),
        }
    }

    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) fn energy_cost(&self, action: &Action) -> f64 {
        self.price(action).energy
    }
}
