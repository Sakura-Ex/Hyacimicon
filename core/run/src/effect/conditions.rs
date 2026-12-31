//! 角色、装备和羁绊条件供各类来源共用。
use super::MemberTarget;
use crate::{CharacterId, Equipment, RunState, UnitId, session::MemberBonuses};

/// 百分之一百分点，1.5% 记为 150。
#[derive(Clone, Copy)]
pub(crate) struct BasisPoints(pub(crate) u16);

impl BasisPoints {
    pub(crate) fn power(self, stacks: u16) -> MemberBonuses {
        let value = u32::from(self.0) * u32::from(stacks);
        MemberBonuses {
            power: (value / 100).min(u32::from(u16::MAX)) as u16,
            power_basis_points: (value % 100) as u8,
            ..MemberBonuses::ZERO
        }
    }
}

impl RunState {
    pub(crate) fn field_holder(&self, target: MemberTarget) -> Option<UnitId> {
        self.field()
            .iter()
            .flatten()
            .copied()
            .find(|&id| target.matches(id, self))
    }
    pub(crate) fn field_character(&self, target: MemberTarget) -> Option<CharacterId> {
        self.field_holder(target).map(|id| self.unit(id).character)
    }

    pub(crate) fn triple_conditions(
        &self,
        character: CharacterId,
        stars: u8,
        gear: &[Equipment],
    ) -> u16 {
        u16::from(stars == 3)
            + u16::from(self.character_cost(character) == 3)
            + u16::from(gear.len() == 3)
    }

    // 共享装备保留原穿戴者，只在该角色身上统计一次。
    pub(crate) fn worn_material_count(
        &self,
        unit: UnitId,
        gear: &[Equipment],
        material: u32,
    ) -> u16 {
        gear.iter()
            .filter(|item| item.worn_by(unit))
            .map(|item| self.items.material_count(item.definition_id, material))
            .sum()
    }

    pub(crate) fn field_material_count(&self, material: u32, temporary: &[Equipment]) -> u16 {
        self.field()
            .iter()
            .flatten()
            .copied()
            .map(|unit| {
                let gear = self.battle_equipment_with(unit, temporary);
                self.worn_material_count(unit, &gear, material)
            })
            .sum()
    }
}
