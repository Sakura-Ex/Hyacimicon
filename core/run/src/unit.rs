use crate::RunState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterId(pub u32);

/// 仅在分配它的局面及其副本中使用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitId(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub character: CharacterId,
    pub stars: u8,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Units(Vec<Option<Unit>>);

impl RunState {
    pub fn insert_unit(&mut self, unit: Unit) -> UnitId {
        let id = UnitId(self.units.0.len());
        self.units.0.push(Some(unit));
        id
    }

    /// 遍历当前角色及其稳定 ID，跳过已经离场的槽位。
    pub fn units(&self) -> impl Iterator<Item = (UnitId, &Unit)> {
        self.units
            .0
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| slot.as_ref().map(|unit| (UnitId(index), unit)))
    }

    pub fn unit_slots(&self) -> &[Option<Unit>] {
        &self.units.0
    }
    pub fn unit(&self, id: UnitId) -> Option<&Unit> {
        self.units.0.get(id.0)?.as_ref()
    }
    pub fn unit_mut(&mut self, id: UnitId) -> Option<&mut Unit> {
        self.units.0.get_mut(id.0)?.as_mut()
    }

    /// 调用方先清空站位，并收回该角色的装备。
    pub fn remove_unit(&mut self, id: UnitId) -> Option<Unit> {
        debug_assert!(!self.field().contains(&Some(id)) && !self.bench().contains(&Some(id)));
        debug_assert!(!self.equipment().iter().any(
            |e| matches!(e.location, crate::EquipmentLocation::Equipped { unit, .. } if unit == id)
        ));
        self.units.0.get_mut(id.0)?.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removal_leaves_stable_ids() {
        let mut run = crate::tests::state();
        let unit = Unit {
            character: CharacterId(5),
            stars: 1,
        };
        let first = run.insert_unit(unit);
        let second = run.insert_unit(unit);
        assert_eq!(run.remove_unit(first), Some(unit));
        let third = run.insert_unit(unit);
        assert_ne!(first, third);
        assert_eq!(run.unit(second), Some(&unit));
        assert_eq!(run.unit_slots(), &[None, Some(unit), Some(unit)]);
        assert!(run.unit_mut(first).is_none());
        let ids: Vec<_> = run.units().map(|(id, _)| id).collect();
        assert_eq!(ids, [second, third]);
        run.set_position(crate::Position::Field(0), Some(ids[0]));
        assert_eq!(run.field(), &[Some(second)]);
    }
}
