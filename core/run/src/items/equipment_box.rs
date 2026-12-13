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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquipmentBox {
    pub kind: EquipmentBoxKind,
    offers: Option<[u32; 4]>,
}

impl EquipmentBox {
    pub(crate) fn new(kind: EquipmentBoxKind) -> Self {
        Self { kind, offers: None }
    }
}

fn draw_offers(pool: &[u32], mut below: impl FnMut(usize) -> usize) -> Option<[u32; 4]> {
    let mut offers = [0; 4];
    if pool.len() < offers.len() {
        return None;
    }
    let mut used = [0; 4];
    for (i, offer) in offers.iter_mut().enumerate() {
        let remaining = pool.len() - i;
        let mut index = if remaining == 1 { 0 } else { below(remaining) };
        debug_assert!(index < remaining);
        // 将剩余候选中的下标映射回原表，跳过之前抽中的位置。
        for &skip in &used[..i] {
            if index < skip {
                break;
            }
            index += 1;
        }
        *offer = pool[index];
        used[i] = index;
        used[..=i].sort_unstable();
    }
    Some(offers)
}

impl crate::EquipmentCatalog {
    pub(crate) fn can_offer_box(&self, kind: EquipmentBoxKind) -> bool {
        self.reforge_pool.definitions(kind.equipment_kind()).len() >= 4
    }
}

impl RunState {
    pub(crate) fn grant_equipment_box(&mut self, kind: EquipmentBoxKind) {
        let pos = self.board.reward_position();
        self.board
            .put(pos, Some(BenchOccupant::Box(EquipmentBox::new(kind))));
    }

    fn equipment_box_at(&self, pos: Position) -> Option<EquipmentBox> {
        let slot = match pos {
            Position::Bench(i) => self.bench().get(i),
            Position::Overflow(i) => self.overflow().get(i),
            Position::Field(_) => None,
        };
        match slot {
            Some(Some(BenchOccupant::Box(b))) => Some(*b),
            _ => None,
        }
    }

    /// 首次查看时从该种类等概率抽取四件。再次查看返回同一组，关闭无需修改对局。
    pub fn view_equipment_box(
        &mut self,
        pos: Position,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[u32; 4]> {
        let mut equipment_box = self.equipment_box_at(pos)?;
        if let Some(offers) = equipment_box.offers {
            return Some(offers);
        }
        let pool = self
            .items
            .catalog
            .reforge_pool
            .definitions(equipment_box.kind.equipment_kind());
        let offers = draw_offers(pool, below)?;
        equipment_box.offers = Some(offers);
        self.board.put(pos, Some(BenchOccupant::Box(equipment_box)));
        Some(offers)
    }

    /// 从已查看的箱典中确认一项，创建装备并腾出格位。
    pub fn open_equipment_box(&mut self, pos: Position, choice: usize) -> Option<u32> {
        let offers = self.equipment_box_at(pos)?.offers?;
        let id = self.add_equipment(*offers.get(choice)?);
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
    fn five_definitions_produce_each_ordered_draw_exactly_once() {
        let pool = [10, 20, 30, 40, 50];
        let mut results = std::collections::HashSet::new();
        for a in 0..5 {
            for b in 0..4 {
                for c in 0..3 {
                    for d in 0..2 {
                        let mut draws = [(5, a), (4, b), (3, c), (2, d)].into_iter();
                        let offers = draw_offers(&pool, |bound| {
                            let (expected, draw) = draws.next().unwrap();
                            assert_eq!(bound, expected);
                            draw
                        })
                        .unwrap();
                        assert!(
                            offers
                                .iter()
                                .enumerate()
                                .all(|(i, id)| pool.contains(id) && !offers[..i].contains(id))
                        );
                        assert!(results.insert(offers));
                    }
                }
            }
        }
        assert_eq!(results.len(), 120);
        assert_eq!(draw_offers(&pool[..3], |_| unreachable!()), None);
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
            assert_eq!(run.open_equipment_box(pos, 0), None);
            assert_eq!(run.view_equipment_box(pos, |_| 0), Some(offers));
            let count = run.equipment().len();
            assert_eq!(run.open_equipment_box(pos, 4), None);
            assert_eq!(
                run.view_equipment_box(pos, |_| unreachable!()),
                Some(offers)
            );
            assert_eq!(run.equipment().len(), count);
            let id = run.open_equipment_box(pos, 2).unwrap();
            let item = run.equipment().last().unwrap();
            assert_eq!(
                (item.instance_id, item.definition_id, item.location),
                (id, offers[2], EquipmentLocation::Bag)
            );
            assert_eq!(run.bench()[0], None);
            assert_eq!(run.open_equipment_box(pos, 0), None);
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
        let advanced = run
            .view_equipment_box(Position::Bench(1), |n| n - 1)
            .unwrap();
        let basic = run
            .view_equipment_box(Position::Overflow(0), |_| 0)
            .unwrap();
        assert!(run.equipment().is_empty());
        let overflow = Position::Overflow(0);
        let unit_slot = Position::Bench(0);
        let box_slot = Position::Bench(1);
        for (a, b) in [(box_slot, overflow), (overflow, box_slot)] {
            assert_eq!(
                run.swap_positions(a, b),
                Err(PositionError::BoxIntoOverflow)
            );
        }
        assert_eq!(
            run.view_equipment_box(overflow, |_| unreachable!()),
            Some(basic)
        );
        assert_eq!(
            run.view_equipment_box(box_slot, |_| unreachable!()),
            Some(advanced)
        );

        // 溢出格属于备战席：箱子可以和普通格的角色交换，角色进入溢出格。
        let mut open_in_place = run.clone();
        assert!(open_in_place.open_equipment_box(overflow, 0).is_some());
        assert!(!open_in_place.has_overflow_occupants());
        let unit = run.bench()[0];
        run.swap_positions(overflow, unit_slot).unwrap();
        assert_eq!(run.overflow()[0], unit);
        for (a, b) in [(unit_slot, overflow), (overflow, unit_slot)] {
            assert_eq!(
                run.swap_positions(a, b),
                Err(PositionError::BoxIntoOverflow)
            );
        }
        run.swap_positions(unit_slot, box_slot).unwrap();
        assert_eq!(
            run.view_equipment_box(unit_slot, |_| unreachable!()),
            Some(advanced)
        );
        assert_eq!(
            run.view_equipment_box(box_slot, |_| unreachable!()),
            Some(basic)
        );
        assert!(run.open_equipment_box(unit_slot, 3).is_some());
        run.swap_positions(box_slot, unit_slot).unwrap();
        run.swap_positions(overflow, box_slot).unwrap();
        assert!(!run.has_overflow_occupants());
        assert_eq!(
            run.swap_positions(unit_slot, overflow),
            Err(PositionError::BoxIntoOverflow)
        );
        assert!(run.open_equipment_box(unit_slot, 1).is_some());
        assert!(run.open_crystal(unopened).is_some());
        let bought = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.bench()[0], Some(BenchOccupant::Unit(bought)));
    }
}
