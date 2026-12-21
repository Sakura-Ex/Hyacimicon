use super::{Equipment, EquipmentKind, EquipmentLocation};
use crate::{CharacterId, RunState, UnitId};

// 4.7 dfdfe3337 GridFightEquipment.DressRuleRoleOnly
const PAM: u32 = 604202;
const POWER: u32 = 353201;
const PRIVILEGE: u32 = 353202;

pub(super) fn implant(id: u32) -> bool {
    matches!(id, POWER | PRIVILEGE)
}

impl RunState {
    pub(super) fn can_wear(&self, unit: UnitId, definition: u32) -> bool {
        !implant(definition) || self.catalog.s2_role(self.unit(unit).character) == Some(PAM)
    }

    pub(crate) fn return_incompatible_equipment(&mut self, id: UnitId, target: CharacterId) {
        if self.catalog.s2_role(target) == Some(PAM) {
            return;
        }
        for item in &mut self.items.equipment {
            if implant(item.definition_id)
                && matches!(item.location, EquipmentLocation::Equipped { unit, .. } if unit == id)
            {
                item.location = EquipmentLocation::Bag;
            }
        }
    }

    pub(crate) fn pam_trailblaze_power(&self) -> u32 {
        self.equipment()
            .iter()
            .filter(|piece| piece.definition_id == POWER)
            .filter_map(|piece| {
                let EquipmentLocation::Equipped { unit, .. } = piece.location else {
                    return None;
                };
                if !self.field().contains(&Some(unit)) || !self.can_wear(unit, POWER) {
                    return None;
                }
                match self.unit(unit).stars {
                    1 => Some(10),
                    2 => Some(20),
                    3 => Some(100),
                    _ => None,
                }
            })
            .sum()
    }

    pub(crate) fn apply_pam_privilege(&self, pieces: &mut [Equipment]) {
        if !pieces.iter().any(|piece| piece.definition_id == PRIVILEGE) {
            return;
        }
        let catalog = &self.items.catalog;
        for piece in pieces {
            let id = piece.definition_id;
            if id == 352101 || implant(id) {
                continue;
            }
            let kind = catalog.kind(id);
            if kind.is_some_and(|kind| kind != EquipmentKind::Advanced) {
                continue;
            }
            if let Some(upgrade) = catalog
                .privilege_upgrades
                .get(&id)
                .copied()
                .or_else(|| s2_privilege(id))
            {
                piece.definition_id = upgrade;
                break;
            }
            // 目录缺少首件的映射时，不能将效果转移给第二件。
            if kind == Some(EquipmentKind::Advanced) {
                break;
            }
        }
    }
}

// 未注入装备表时，按 GridFightSeasonItem S2 与 GridFightEquipUpgrade 的交集。
// 仅 Craftable 有效，垃圾袋 352101 的升级产物是 GoldTrash。
fn s2_privilege(id: u32) -> Option<u32> {
    match id {
        35030104 | 35030107 | 35030203 | 35030204 | 35030206 | 35030304 | 35030305 | 35030308
        | 35030404 | 35030405 | 35030407 | 35030505 | 35030506 | 35030507 | 35030606 | 35030607
        | 35030608 | 35030707 | 35030708 | 35030808 | 47030101 | 47030102 | 47030103 | 47030105
        | 47030106 | 47030108 | 47030202 | 47030205 | 47030207 | 47030208 | 47030303 | 47030306
        | 47030307 | 47030406 | 47030408 | 47030508 => Some(id + 10000),
        _ => None,
    }
}
