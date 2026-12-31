use crate::{Position, PurchaseError, RunState, Unit, UnitId};
use PurchaseError::InsufficientCandidates;

type Material = (Position, UnitId);

impl RunState {
    fn reserve_of_cost(&self, cost: u8) -> impl Iterator<Item = Material> + '_ {
        self.board.reserve_positions().filter_map(move |pos| {
            let id = self.available_reserve(pos)?;
            (self.character_cost(self.unit(id).character) == cost).then_some((pos, id))
        })
    }

    fn ascended_aha(&self, stars: u8) -> Result<Unit, PurchaseError> {
        let character = self.traits.moon_lord_rules().aha;
        debug_assert_eq!(self.character_cost(character), 7);
        if stars > self.catalog.get(character).max_stars {
            return Err(InsufficientCandidates);
        }
        Ok(Unit { character, stars })
    }

    // 机械降神
    pub(super) fn convert_leftmost_five(&mut self) -> Result<(), PurchaseError> {
        let first = self
            .reserve_of_cost(5)
            .next()
            .ok_or(InsufficientCandidates)?;
        self.convert_material(first)
    }

    // 倍投加注
    pub(super) fn combine_mixed_costs(&mut self) -> Result<(), PurchaseError> {
        let first = |cost, stars| {
            self.reserve_of_cost(cost)
                .find(|&(_, id)| self.unit(id).stars == stars)
                .ok_or(InsufficientCandidates)
        };
        let mut materials = [first(3, 2)?, first(4, 1)?, first(5, 1)?];
        materials.sort_unstable_by_key(|&(pos, _)| pos);
        self.combine_into_aha(materials)
    }

    // 华丽变身。两套材料齐全时，优先使用首名材料更靠左的一套。
    pub(super) fn combine_fives(&mut self) -> Result<(), PurchaseError> {
        let two_star = self
            .reserve_of_cost(5)
            .find(|&(_, id)| self.unit(id).stars == 2);
        let trio = {
            let mut singles = self
                .reserve_of_cost(5)
                .filter(|&(_, id)| self.unit(id).stars == 1);
            [singles.next(), singles.next(), singles.next()]
        };
        if let [Some(a), Some(b), Some(c)] = trio
            && two_star.is_none_or(|two| a.0 < two.0)
        {
            return self.combine_into_aha([a, b, c]);
        }
        self.convert_material(two_star.ok_or(InsufficientCandidates)?)
    }

    // 直接毕业
    pub(super) fn graduate_aha(&mut self) -> Result<(), PurchaseError> {
        self.grant_reward_unit(self.ascended_aha(3)?);
        Ok(())
    }

    fn convert_material(&mut self, (pos, id): Material) -> Result<(), PurchaseError> {
        let aha = self.ascended_aha(self.unit(id).stars)?;
        self.replace_reserve(id, aha);
        self.finish_promotion((pos, id), aha.character);
        Ok(())
    }

    fn combine_into_aha(
        &mut self,
        [(pos, keep), b, c]: [Material; 3],
    ) -> Result<(), PurchaseError> {
        let aha = self.ascended_aha(2)?;
        for id in [keep, b.1, c.1] {
            self.return_incompatible_equipment(id, aha.character);
        }
        self.merge_equipment_as(keep, &[b.1, c.1], aha.character);
        for (slot, id) in [b, c] {
            self.write_position(slot, None);
            self.remove_unit(id);
        }
        self.replace_reserve(keep, aha);
        self.finish_promotion((pos, keep), aha.character);
        Ok(())
    }
}
