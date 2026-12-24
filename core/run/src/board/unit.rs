use crate::{CharacterId, RunState};

/// 仅在分配它的局面及其副本中使用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitId(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub character: CharacterId,
    pub stars: u8,
}

impl Unit {
    pub fn copies(&self) -> u32 {
        3u32.pow(u32::from(self.stars - 1))
    }

    pub(crate) fn purchase_price(&self, cost: u8) -> u32 {
        u32::from(cost) * self.copies()
    }

    /// base_cost 是角色定义中的一星费用。高星的非一费角色整次出售扣一金币。
    pub(crate) fn sale_price(&self, base_cost: u8) -> u32 {
        debug_assert!(base_cost > 0 && self.stars > 0);
        self.purchase_price(base_cost) - u32::from(base_cost > 1 && self.stars > 1)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Units(Vec<Option<Unit>>);

impl RunState {
    pub(crate) fn grant_reward_character(&mut self, character: CharacterId) {
        if self.moon_lord_body(character).is_some() {
            self.absorb_moon_lord();
            return;
        }
        self.grant_reward_unit(Unit {
            character,
            stars: 1,
        });
    }

    pub(crate) fn grant_reward_unit(&mut self, unit: Unit) -> UnitId {
        debug_assert!((1..=self.catalog.get(unit.character).max_stars).contains(&unit.stars));
        if let Some(pool) = &mut self.pool {
            pool.claim_reward_copies(unit.character, unit.copies());
        }
        let pos = self.board.reward_position();
        let id = self.insert_reserved_unit(unit);
        self.write_position(pos, Some(id));
        self.finish_promotion((pos, id), unit.character)
    }

    pub fn insert_unit(&mut self, unit: Unit) -> UnitId {
        debug_assert!((1..=self.catalog.get(unit.character).max_stars).contains(&unit.stars));
        if let Some(pool) = &mut self.pool {
            let copies = unit.copies();
            if copies > pool.capacity(unit.character) {
                // 恢复由特殊来源合成的实例（如四星白厄），沿用奖励的超领记账。
                pool.claim_reward_copies(unit.character, copies);
            } else {
                pool.reserve(unit.character, copies);
            }
        }
        self.insert_reserved_unit(unit)
    }

    pub(crate) fn insert_reserved_unit(&mut self, unit: Unit) -> UnitId {
        if let Some(pool) = &mut self.pool {
            pool.acquire_reserved(unit.character, unit.copies());
        }
        let id = self.allocate_unit(unit);
        self.track_moon_lord(unit.character, id);
        self.record_console_acquisition(unit.character, 1);
        id
    }

    pub(super) fn allocate_unit(&mut self, unit: Unit) -> UnitId {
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
    /// id 必须指向本局仍在场或备战的实例，也可以是尚未放置的存活实例。
    pub fn unit(&self, id: UnitId) -> &Unit {
        self.units.0[id.0].as_ref().expect("live unit ID")
    }
    /// 使用与 unit 相同的存活 ID 约定。
    pub(crate) fn unit_mut(&mut self, id: UnitId) -> &mut Unit {
        self.units.0[id.0].as_mut().expect("live unit ID")
    }

    pub(crate) fn has_unit(&self, id: UnitId) -> bool {
        self.units.0.get(id.0).is_some_and(Option::is_some)
    }

    pub fn sale_price(&self, id: UnitId) -> u32 {
        if !self.has_unit(id) || self.is_summoned(id) {
            return 0;
        }
        let unit = self.unit(id);
        unit.sale_price(self.character_cost(unit.character))
    }

    /// 出售本局存活实例，按装备槽顺序收回装备并返回入账金币。
    pub fn sell_unit(&mut self, id: UnitId) -> u32 {
        if !self.has_unit(id) || self.is_summoned(id) {
            return 0;
        }
        let price = self.sale_price(id);
        let balance = self.coins + price;
        self.withdraw_owned_unit(id);
        self.coins = balance;
        price
    }

    pub(crate) fn withdraw_owned_unit(&mut self, id: UnitId) {
        if let Some(pos) = self.board.position_of(id) {
            self.write_position(pos, None);
        }
        self.items.return_to_bag(id);
        self.remove_unit(id);
    }

    /// 调用方先清空站位，并收回该角色的装备。
    pub fn remove_unit(&mut self, id: UnitId) -> Unit {
        assert!(!self.is_summoned(id), "remove the summoner first");
        let unit = self.remove_reserved_unit(id);
        if let Some(pool) = &mut self.pool {
            pool.return_owned(unit.character, unit.copies());
        }
        unit
    }

    pub(crate) fn remove_reserved_unit(&mut self, id: UnitId) -> Unit {
        debug_assert!(
            !self.field().contains(&Some(id))
                && !self.bench().contains(&Some(crate::BenchOccupant::Unit(id)))
                && !self
                    .overflow()
                    .contains(&Some(crate::BenchOccupant::Unit(id)))
        );
        debug_assert!(!self.equipment().iter().any(
            |e| matches!(e.location, crate::EquipmentLocation::Equipped { unit, .. } if unit == id)
        ));
        self.forget_moon_lord(id);
        self.units.0[id.0].take().expect("live unit ID")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removal_leaves_stable_ids() {
        let mut run = crate::tests::state();
        let unit = Unit {
            character: crate::tests::character(5),
            stars: 1,
        };
        let first = run.insert_unit(unit);
        let second = run.insert_unit(unit);
        assert_eq!(run.remove_unit(first), unit);
        let third = run.insert_unit(unit);
        assert_ne!(first, third);
        assert_eq!(run.unit(second), &unit);
        assert_eq!(run.unit_slots(), &[None, Some(unit), Some(unit)]);
        run.unit_mut(second).stars = 2;
        assert_eq!(run.unit(second).stars, 2);
        let ids: Vec<_> = run.units().map(|(id, _)| id).collect();
        assert_eq!(ids, [second, third]);
        run.set_position(crate::Position::Field(0), Some(ids[0]))
            .unwrap();
        assert_eq!(run.field(), &[Some(second)]);
    }
}
