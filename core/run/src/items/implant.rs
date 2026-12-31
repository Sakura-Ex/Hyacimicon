//! 4.8 GridFightEquipment 的普通改件。锁定改件由光环提供，银狼控制台单独结算。
use super::{Equipment, EquipmentLocation, pam};
use crate::{CharacterId, RunState, UnitId};

pub(super) fn is_implant(id: u32) -> bool {
    matches!(id,352601..=352608 | 352701..=352706 | 352801..=352804 | 353001..=353004 | 353101..=353106 | 353201..=353206)
}

impl RunState {
    /// 场上角色的普通改件。锁定改件见 [Self::spotlight_implant]。
    pub fn equipped_implant(&self, unit: UnitId) -> Option<Equipment> {
        self.equipment()
            .iter()
            .find(|item| item.location == EquipmentLocation::Implant { unit })
            .copied()
    }

    pub(super) fn implant_compatible(&self, character: CharacterId, id: u32) -> bool {
        match id {
            352601..=352608 | 352701..=352706 | 352801..=352804 => true,
            353101..=353106 => self.battle_trait_ids(character).contains(&101202),
            353203..=353206 => self.battle_trait_ids(character).contains(&100502),
            353201 | 353202 => self.catalog.s2_role(character) == Some(pam::PAM),
            _ => false,
        }
    }

    pub(super) fn can_install_implant(&self, unit: UnitId, id: u32) -> bool {
        self.field().contains(&Some(unit))
            && !self.is_summoned(unit)
            && self.spotlight_implant(unit).is_none()
            && self.implant_compatible(self.unit(unit).character, id)
    }

    // 卸星徽、撤销额外羁绊时角色仍可能在场。用与安装时相同的成员条件检查原改件。
    pub(crate) fn return_incompatible_implant(&mut self, unit: UnitId) {
        if let Some(piece) = self.equipped_implant(unit)
            && !self.implant_compatible(self.unit(unit).character, piece.definition_id)
        {
            self.return_implant(unit);
        }
    }

    pub(crate) fn return_implant(&mut self, unit: UnitId) {
        if let Some(item) = self
            .items
            .equipment
            .iter_mut()
            .find(|item| item.location == EquipmentLocation::Implant { unit })
        {
            item.location = EquipmentLocation::Bag;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{CharacterCatalog, CharacterSpec, Layout, Position, RunState, Unit};

    #[test]
    fn train_implant_tracks_the_last_source_of_membership() {
        use crate::{Consumable, EquipmentLocation};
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
        assert_eq!(other.equipped_implant(unit).unwrap().instance_id, implant);
        other.remove_extra_trait(character, id);
        assert!(other.equipped_implant(unit).is_none());

        run.grant_consumable(Consumable::PrecisionWrench);
        assert!(run.use_wrench(unit));
        assert!(run.equipped_implant(unit).is_none());
        assert!(
            run.equipment()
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
            .equipment()
            .iter()
            .position(|p| p.instance_id == other_piece)
            .unwrap();
        run.set_equipment_location(slot, EquipmentLocation::Bag);
        assert_eq!(run.equipped_implant(unit).unwrap().instance_id, implant);
    }

    #[test]
    fn pam_upgrades_the_die_after_the_node_has_rolled_its_extra_items() {
        use crate::{
            EquipmentCatalog, ReforgePool,
            generated_run_catalog::{DICE, PRIVILEGE_DICE},
            route::RouteProgress,
            session::MatchSession,
        };
        let catalog = EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![],
                vec![DICE, 35030104],
                vec![PRIVILEGE_DICE, 35040104],
                vec![],
                [10, 11],
            ),
            [(DICE, PRIVILEGE_DICE)].into(),
        );
        let mut run = crate::simulation::s2_fixture().with_equipment_catalog(catalog.into());
        for (slot, role) in [(0, 100402), (4, 604202)] {
            let id = run.insert_unit(Unit {
                character: run.catalog().s2_character(role).unwrap(),
                stars: 1,
            });
            run.set_position(Position::Field(slot), Some(id)).unwrap();
        }
        let pam = run.field()[4].unwrap();
        let die = run.add_equipment(DICE);
        assert!(run.equip_from_bag(die, pam));
        run.roll_dice_gear(|_| 0);
        let rolled = run.battle_equipment(pam);
        assert_eq!(
            rolled.iter().map(|e| e.definition_id).collect::<Vec<_>>(),
            [DICE, 35030104, 35030104]
        );
        let implant = run.add_equipment(353202);
        assert!(run.equip_from_bag(implant, pam));
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let first = game.start_battle(|| 13).unwrap();
        let issued = |game: &MatchSession, id| {
            game.battle_roster(id)
                .unwrap()
                .members
                .into_iter()
                .find(|member| member.unit == pam)
                .unwrap()
                .equipment
        };
        let gear = issued(&game, first.id);
        assert_eq!(gear[0].instance_id, die);
        assert_eq!(gear[0].definition_id, PRIVILEGE_DICE);
        assert_eq!(gear[1..], rolled[1..]);
        let again = game.restart_battle().unwrap();
        assert_eq!(issued(&game, again.id), gear);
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
        assert!(run.equipped_implant(id).is_none());
    }
}
