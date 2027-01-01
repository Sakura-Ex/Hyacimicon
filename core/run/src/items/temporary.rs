//! 开战时签发临时装备。实例留在本次战斗，重开沿用，结算后撤销。
use super::{EQUIPMENT_SLOTS, Equipment, EquipmentLocation, wear::conflict};
use crate::{
    RunState, UnitId, catalog::S2RoleId, generated_run_catalog::recommended_equipment, sampling,
};

impl RunState {
    pub(crate) fn prepare_battle_gear(
        &mut self,
        below: crate::effect::Draw<'_>,
        temporary: &mut Vec<Equipment>,
    ) {
        temporary.clear();
        // 本节点内新合成或获得的骰子尚未掷过。
        self.items
            .roll_new_dice(self.effects.modifiers().recommended_dice, &mut *below);
        if let Some((worn, limit)) = self.effects.modifiers().welcome_package {
            self.issue_welcome_gear(worn, limit, below, temporary);
        }
        self.refit_fleet(below, temporary);
        if let Some(worn) = self.effects.modifiers().temporary_privilege {
            self.upgrade_worn_gear(Some(usize::from(worn)), below, temporary);
        }
    }

    pub(crate) fn prepare_nano_gear(
        &self,
        below: crate::effect::Draw<'_>,
        temporary: &mut Vec<Equipment>,
    ) {
        self.upgrade_worn_gear(None, below, temporary);
    }

    // 全舰队共用转换名额。只抽穿戴中的真实简易装备，重开、卸装和回收均沿用原实例。
    fn refit_fleet(&self, below: crate::effect::Draw<'_>, temporary: &mut Vec<Equipment>) {
        use super::EquipmentKind::{Advanced, Basic};
        let Some(fleet) = self.catalog.s2_trait(100102) else {
            return;
        };
        let tier = self.traits.status(fleet).active_threshold;
        let limit = crate::generated_run_catalog::fleet_upgrades(tier);
        if limit == 0 {
            return;
        }
        let mut candidates = Vec::new();
        for (index, &unit) in self.board.field().iter().enumerate() {
            let Some(unit) = unit else {
                continue;
            };
            if self.is_summoned(unit)
                || self.suit_instances(unit).is_some()
                || !self.belongs_to(self.unit(unit).character, fleet)
            {
                continue;
            }
            let back = index >= self.board.front().len();
            candidates.extend(
                self.items
                    .equipment()
                    .iter()
                    .filter(|piece| {
                        piece.worn_by(unit)
                            && self.items.catalog.kind(piece.definition_id) == Some(Basic)
                    })
                    .map(|piece| (*piece, unit, back)),
            );
        }
        let chance = self.effects.modifiers().fleet_privilege;
        let pool = self.items.catalog.reforge_pool.definitions(Advanced);
        for _ in 0..limit.min(candidates.len()) {
            let (piece, unit, back) = candidates.swap_remove(below(candidates.len()));
            let list = if tier >= 4 {
                self.recommendations(unit, back)
                    .map_or(pool, |r| r.as_slice())
            } else {
                pool
            };
            let privilege = tier >= 9 || (chance > 0 && below(100) < usize::from(chance));
            let held = self.battle_equipment_with(unit, temporary);
            let eligible = list.iter().filter_map(|&id| {
                if crate::generated_run_catalog::occupies_all_slots(id) {
                    return None;
                }
                let product = if privilege {
                    self.items.privilege_upgrade(id)?
                } else {
                    id
                };
                let product = self.convert_equipment(product);
                (!held.iter().any(|other| {
                    other.instance_id != piece.instance_id
                        && other.worn_by(unit)
                        && conflict(product, other.definition_id)
                }))
                .then_some(product)
            });
            if let Some(definition_id) = sampling::pick(eligible, below) {
                temporary.push(Equipment {
                    definition_id,
                    ..piece
                });
            }
        }
    }

    fn issue_welcome_gear(
        &mut self,
        worn: u8,
        limit: u8,
        below: crate::effect::Draw<'_>,
        temporary: &mut Vec<Equipment>,
    ) {
        let mut eligible = Vec::new();
        for (index, &unit) in self.board.field().iter().enumerate() {
            let Some(unit) = unit else { continue };
            if self.is_summoned(unit) || self.suit_instances(unit).is_some() {
                continue;
            }
            let Some(list) = self.recommendations(unit, index >= self.board.front().len()) else {
                continue;
            };
            if let Some((slot, held)) = self.items.welcome_slot(unit, usize::from(worn)) {
                eligible.push((unit, slot, held, list));
            }
        }
        while !eligible.is_empty() && temporary.len() < usize::from(limit) {
            let index = below(eligible.len());
            let (unit, slot, held, list) = eligible.swap_remove(index);
            let candidates = list
                .iter()
                .copied()
                .filter(|&item| !held.iter().flatten().any(|&other| conflict(item, other)));
            if let Some(definition_id) = sampling::pick(candidates, below) {
                temporary.push(Equipment {
                    instance_id: self.items.next_equipment_id(),
                    definition_id: self.convert_equipment(definition_id),
                    location: EquipmentLocation::Equipped { unit, slot },
                });
            }
        }
    }

    // 用同一实例编号覆盖本场的装备定义，入职礼包本场补的装备也参与抽取。
    fn upgrade_worn_gear(
        &self,
        required: Option<usize>,
        below: crate::effect::Draw<'_>,
        temporary: &mut Vec<Equipment>,
    ) {
        for unit in self.board.fielded_units() {
            if self.is_summoned(unit) || (required.is_none() && !self.has_nano_gear(unit)) {
                continue;
            }
            let mut slots = [None; EQUIPMENT_SLOTS];
            for piece in self.battle_equipment_with(unit, temporary) {
                if let EquipmentLocation::Equipped { unit: owner, slot } = piece.location
                    && owner == unit
                    && self
                        .items
                        .equipment()
                        .iter()
                        .chain(temporary.iter())
                        .any(|held| held.instance_id == piece.instance_id)
                {
                    slots[slot] = Some(piece);
                }
            }
            if required.is_some_and(|worn| slots.iter().flatten().count() != worn) {
                continue;
            }
            let candidates = slots.iter().flatten().filter_map(|piece| {
                let upgrade = self.items.privilege_upgrade(piece.definition_id)?;
                if slots.iter().flatten().any(|other| {
                    other.instance_id != piece.instance_id && conflict(upgrade, other.definition_id)
                }) {
                    return None;
                }
                Some(Equipment {
                    definition_id: upgrade,
                    ..*piece
                })
            });
            if let Some(upgrade) = sampling::pick(candidates, below) {
                if let Some(item) = temporary
                    .iter_mut()
                    .find(|item| item.instance_id == upgrade.instance_id)
                {
                    *item = upgrade;
                } else {
                    temporary.push(upgrade);
                }
            }
        }
    }

    pub(crate) fn recommendations(&self, unit: UnitId, back: bool) -> Option<&'static [u32; 6]> {
        let role = self.catalog.s2_role(self.unit(unit).character)?;
        recommended_equipment(S2RoleId(role), back)
    }
}

impl super::Items {
    fn welcome_slot(
        &self,
        unit: UnitId,
        worn: usize,
    ) -> Option<(usize, [Option<u32>; EQUIPMENT_SLOTS])> {
        let slots = self
            .worn_slots(unit)
            .map(|piece| piece.map(|index| self.equipment[index].definition_id));
        if slots.iter().flatten().count() != worn {
            return None;
        }
        Some((slots.iter().position(Option::is_none)?, slots))
    }
}
