//! 4.8 GridFightEquipment 的普通改件。锁定改件由光环提供，银狼控制台单独结算。
use super::{Equipment, EquipmentKind, EquipmentLocation};
use crate::{CharacterId, RunState, UnitId};

// 4.8 GridFightEquipment.DressRuleRoleOnly
pub(crate) const PAM: u32 = 604202;
const POWER: u32 = 353201;
const PRIVILEGE: u32 = 353202;

fn is_pam_implant(id: u32) -> bool {
    matches!(id, POWER | PRIVILEGE)
}

pub(super) fn is_implant(id: u32) -> bool {
    matches!(id,352601..=352608 | 352701..=352706 | 352801..=352804 | 353001..=353004 | 353101..=353106 | 353201..=353206)
}

impl super::Items {
    pub(crate) fn return_implant(&mut self, unit: UnitId) {
        if let Some(item) = self
            .equipment
            .iter_mut()
            .find(|item| item.location == EquipmentLocation::Implant { unit })
        {
            item.location = EquipmentLocation::Bag;
        }
    }

    pub(crate) fn apply_pam_privilege(
        &self,
        installed: Option<Equipment>,
        pieces: &mut [Equipment],
    ) {
        if installed.is_none_or(|piece| piece.definition_id != PRIVILEGE) {
            return;
        }
        let catalog = &self.catalog;
        for piece in pieces {
            let id = piece.definition_id;
            if id == crate::generated_run_catalog::TRASH || is_pam_implant(id) {
                continue;
            }
            let kind = catalog.kind(id);
            if kind.is_some_and(|kind| kind != EquipmentKind::Advanced) {
                continue;
            }
            if let Some(upgrade) = catalog.privilege(id) {
                piece.definition_id = upgrade;
                break;
            }
            // 目录缺少首件的映射时，不能将效果转移给第二件。
            if kind == Some(EquipmentKind::Advanced) {
                break;
            }
        }
    }
    pub(super) fn privilege_upgrade(&self, id: u32) -> Option<u32> {
        if id == crate::generated_run_catalog::TRASH
            || is_pam_implant(id)
            || self
                .catalog
                .kind(id)
                .is_some_and(|kind| kind != EquipmentKind::Advanced)
        {
            return None;
        }
        self.catalog.privilege(id)
    }
    /// 场上角色的普通改件。锁定改件见 [RunState::spotlight_implant]。
    pub fn equipped_implant(&self, unit: UnitId) -> Option<Equipment> {
        self.equipment()
            .iter()
            .find(|item| item.location == EquipmentLocation::Implant { unit })
            .copied()
    }
}

impl RunState {
    pub(super) fn implant_compatible(&self, character: CharacterId, id: u32) -> bool {
        match id {
            352601..=352608 | 352701..=352706 | 352801..=352804 => true,
            353101..=353106 => self.battle_trait_ids(character).contains(&101202),
            353203..=353206 => self.battle_trait_ids(character).contains(&100502),
            353201 | 353202 => self.catalog.s2_role(character) == Some(PAM),
            _ => false,
        }
    }

    pub(super) fn can_install_implant(&self, unit: UnitId, id: u32) -> bool {
        self.board.field().contains(&Some(unit))
            && !self.is_summoned(unit)
            && self.spotlight_implant(unit).is_none()
            && self.implant_compatible(self.unit(unit).character, id)
    }

    // 卸星徽、撤销额外羁绊时角色仍可能在场。用与安装时相同的成员条件检查原改件。
    pub(crate) fn return_incompatible_implant(&mut self, unit: UnitId) {
        if let Some(piece) = self.items.equipped_implant(unit)
            && !self.implant_compatible(self.unit(unit).character, piece.definition_id)
        {
            self.items.return_implant(unit);
        }
    }

    pub(crate) fn pam_trailblaze_power(&self) -> u32 {
        self.items
            .equipment()
            .iter()
            .filter(|piece| piece.definition_id == POWER)
            .filter_map(|piece| {
                let EquipmentLocation::Implant { unit } = piece.location else {
                    return None;
                };
                if !self.board.field().contains(&Some(unit))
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
}

#[cfg(test)]
mod tests {
    use crate::{
        Layout, Position, RunState, Unit,
        board::{CharacterCatalog, CharacterSpec},
    };

    #[test]
    fn train_implant_tracks_the_last_source_of_membership() {
        use crate::items::{Consumable, EquipmentLocation};
        let mut run = crate::simulation::s2_fixture();
        let id = run.catalog().s2_trait(100502).unwrap();
        let character = run.catalog().s2_character(120302).unwrap();
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(unit)).unwrap();
        let badge = run.add_equipment(355100502);
        let implant = run.add_equipment(353206);
        assert!(!run.equip_from_bag(implant, unit));
        assert!(run.equip_from_bag(badge, unit));
        assert!(run.equip_from_bag(implant, unit));

        let mut other = run.clone();
        other.add_extra_trait(character, id);
        assert_eq!(
            other.items.equipped_implant(unit).unwrap().instance_id,
            implant
        );
        other.remove_extra_trait(character, id);
        assert!(other.items.equipped_implant(unit).is_none());

        run.grant_consumable(Consumable::PrecisionWrench);
        assert!(run.use_wrench(unit));
        assert!(run.items.equipped_implant(unit).is_none());
        assert!(
            run.items
                .equipment()
                .iter()
                .any(|piece| piece.instance_id == implant
                    && piece.location == EquipmentLocation::Bag)
        );
        assert!(!run.equip_from_bag(implant, unit));
        assert!(run.equip_from_bag(badge, unit));
        assert!(run.equip_from_bag(implant, unit));
        let other_piece = run.add_equipment(355200502);
        assert!(run.equip_from_bag(other_piece, unit));
        let slot = run
            .items
            .equipment()
            .iter()
            .position(|p| p.instance_id == other_piece)
            .unwrap();
        run.set_equipment_location(slot, EquipmentLocation::Bag);
        assert_eq!(
            run.items.equipped_implant(unit).unwrap().instance_id,
            implant
        );
    }

    #[test]
    fn pam_uses_one_implant_without_displacing_gear() {
        let mut catalog = CharacterCatalog::new([
            vec![],
            vec![],
            vec![],
            vec![],
            vec![CharacterSpec { max_stars: 3 }],
        ]);
        catalog.bind_s2_roles(&[604202]).unwrap();
        let character = catalog.character_id(5, 0);
        let mut run = RunState::empty(
            Layout {
                offers: 1,
                field: 5,
                bench: 1,
            },
            catalog.into(),
        );
        let id = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Field(4), Some(id)).unwrap();
        for gear in [35030104, 35030107, 35030203] {
            let g = run.add_equipment(gear);
            assert!(run.equip_from_bag(g, id));
        }
        let power = run.add_equipment(353201);
        let privilege = run.add_equipment(353202);
        assert!(run.equip_from_bag(power, id));
        assert_eq!(run.pam_trailblaze_power(), 10);
        assert!(run.equip_from_bag(privilege, id));
        assert_eq!(run.pam_trailblaze_power(), 0);
        let gear = run.battle_equipment(id);
        assert_eq!(
            gear.iter().map(|p| p.definition_id).collect::<Vec<_>>(),
            [35040104, 35030107, 35030203]
        );
        run.swap_positions(Position::Field(4), Position::Bench(0))
            .unwrap();
        assert_eq!(run.battle_equipment(id)[0].definition_id, 35030104);
        assert!(run.items.equipped_implant(id).is_none());
    }
}
