use super::{Equipment, EquipmentKind, EquipmentLocation};
use crate::RunState;

// 4.8 GridFightEquipment.DressRuleRoleOnly
pub(crate) const PAM: u32 = 604202;
const POWER: u32 = 353201;
const PRIVILEGE: u32 = 353202;

pub(super) fn implant(id: u32) -> bool {
    matches!(id, POWER | PRIVILEGE)
}

impl RunState {
    pub(crate) fn pam_trailblaze_power(&self) -> u32 {
        self.equipment()
            .iter()
            .filter(|piece| piece.definition_id == POWER)
            .filter_map(|piece| {
                let EquipmentLocation::Implant { unit } = piece.location else {
                    return None;
                };
                if !self.field().contains(&Some(unit))
                    || !self.implant_compatible(self.unit(unit).character, POWER)
                {
                    return None;
                }
                crate::generated_run_catalog::PAM_POWER
                    .get(usize::from(self.unit(unit).stars - 1))
                    .copied()
            })
            .fold(0u32, u32::saturating_add)
    }

    pub(super) fn privilege_upgrade(&self, id: u32) -> Option<u32> {
        if id == crate::generated_run_catalog::TRASH
            || implant(id)
            || self
                .items
                .catalog
                .kind(id)
                .is_some_and(|kind| kind != EquipmentKind::Advanced)
        {
            return None;
        }
        self.items.catalog.privilege(id)
    }
    pub(crate) fn apply_pam_privilege(
        &self,
        installed: Option<Equipment>,
        pieces: &mut [Equipment],
    ) {
        if installed.is_none_or(|piece| piece.definition_id != PRIVILEGE) {
            return;
        }
        let catalog = &self.items.catalog;
        for piece in pieces {
            let id = piece.definition_id;
            if id == crate::generated_run_catalog::TRASH || implant(id) {
                continue;
            }
            let kind = catalog.kind(id);
            if kind.is_some_and(|kind| kind != EquipmentKind::Advanced) {
                continue;
            }
            if let Some(upgrade) = self.privilege_upgrade(id) {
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
