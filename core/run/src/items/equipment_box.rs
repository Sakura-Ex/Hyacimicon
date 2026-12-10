use crate::{BenchOccupant, EquipmentKind, Position, RunState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentBoxKind {
    Basic,
    Advanced,
    Privilege,
    StarEmblem,
}

impl EquipmentBoxKind {
    fn equipment_kind(self) -> EquipmentKind {
        match self {
            Self::Basic => EquipmentKind::Basic,
            Self::Advanced => EquipmentKind::Advanced,
            Self::Privilege => EquipmentKind::Privilege,
            Self::StarEmblem => EquipmentKind::StarEmblem,
        }
    }
}

impl RunState {
    /// 按格位开启箱典。成功后腾出格位，在部品栏创建所选装备并返回实例 ID。
    pub fn open_equipment_box(
        &mut self,
        pos: Position,
        offers: &[u32; 4],
        choice: usize,
    ) -> Option<u32> {
        let &selected = offers.get(choice)?;
        let slot = match pos {
            Position::Bench(i) => self.bench().get(i),
            Position::Overflow(i) => self.overflow().get(i),
            Position::Field(_) => None,
        };
        let Some(Some(BenchOccupant::Box(kind))) = slot else {
            return None;
        };
        let expected = Some(kind.equipment_kind());
        if !offers
            .iter()
            .all(|&id| self.items.catalog.kind(id) == expected)
        {
            return None;
        }
        let id = self.add_equipment(selected);
        self.board.put(pos, None);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CrystalQuality, CrystalReward, EquipmentCatalog, EquipmentLocation, PositionError,
        PurchaseError, ReforgePool,
    };

    fn state() -> RunState {
        let catalog = EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![1, 2, 3, 4],
                vec![5, 6, 7, 8],
                vec![9, 10, 11, 12],
                vec![13, 14, 15, 16],
                [17, 18],
            ),
            Default::default(),
        );
        crate::tests::state().with_equipment_catalog(catalog.into())
    }

    #[test]
    fn each_box_grants_one_matching_choice_and_frees_its_bench_slot() {
        let mut run = state();
        for (kind, offers) in [
            (EquipmentBoxKind::Basic, [1, 2, 3, 4]),
            (EquipmentBoxKind::Advanced, [5, 6, 7, 8]),
            (EquipmentBoxKind::Privilege, [9, 10, 11, 12]),
            (EquipmentBoxKind::StarEmblem, [13, 14, 15, 16]),
        ] {
            let drop = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Box(kind)]);
            run.open_crystal(drop).unwrap();
            let pos = Position::Bench(0);
            let mut invalid = offers;
            invalid[3] = 17;
            let count = run.equipment().len();
            assert_eq!(run.open_equipment_box(pos, &invalid, 0), None);
            assert_eq!(run.open_equipment_box(pos, &offers, 4), None);
            assert_eq!(run.bench()[0], Some(BenchOccupant::Box(kind)));
            assert_eq!(run.equipment().len(), count);
            let id = run.open_equipment_box(pos, &offers, 2).unwrap();
            let item = run.equipment().last().unwrap();
            assert_eq!(
                (item.instance_id, item.definition_id, item.location),
                (id, offers[2], EquipmentLocation::Bag)
            );
            assert_eq!(run.bench()[0], None);
            assert_eq!(run.open_equipment_box(pos, &offers, 0), None);
        }
    }

    #[test]
    fn boxes_share_capacity_with_units_and_can_be_opened_from_overflow() {
        let mut run = state();
        let character = crate::tests::character(0);
        let first = run.add_crystal(
            CrystalQuality::Gold,
            [
                CrystalReward::Character(character),
                CrystalReward::Box(EquipmentBoxKind::Advanced),
                CrystalReward::Box(EquipmentBoxKind::Basic),
            ],
        );
        run.open_crystal(first).unwrap();
        let unopened = run.add_crystal(CrystalQuality::White, []);
        assert!(run.open_crystal(unopened).is_none());
        run.set_coins(1);
        run.set_offer(0, Some(crate::tests::character(1)));
        assert_eq!(run.buy_shop_offer(0), Err(PurchaseError::BenchFull));
        assert_eq!(
            run.swap_positions(Position::Bench(1), Position::Field(0)),
            Err(PositionError::BoxOnField)
        );
        assert_eq!(
            run.set_position(Position::Bench(1), None),
            Err(PositionError::BoxOccupied)
        );
        run.swap_positions(Position::Overflow(0), Position::Bench(1))
            .unwrap();
        assert!(run.has_overflow_occupants());
        assert!(
            run.open_equipment_box(Position::Overflow(0), &[5, 6, 7, 8], 3)
                .is_some()
        );
        assert!(!run.has_overflow_occupants());
        assert!(
            run.open_equipment_box(Position::Bench(1), &[1, 2, 3, 4], 1)
                .is_some()
        );
        assert!(run.open_crystal(unopened).is_some());
        let bought = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.bench()[1], Some(BenchOccupant::Unit(bought)));
    }
}
