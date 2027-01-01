use crate::{CharacterId, RunState, event::RunEvent};

/// 仅在分配它的局面及其副本中使用。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnitId(usize);

#[cfg(feature = "diagnostics")]
impl UnitId {
    pub(crate) fn number(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub character: CharacterId,
    pub stars: u8,
}

impl Unit {
    pub fn copies(&self) -> u32 {
        3u32.saturating_pow(u32::from(self.stars.saturating_sub(1)))
    }

    pub(crate) fn purchase_price(&self, cost: crate::board::CharacterCost) -> u32 {
        let cost = cost.number();
        crate::generated_run_catalog::economy::shop_prices(cost, self.stars)
            .map_or_else(|| u32::from(cost).saturating_mul(self.copies()), |p| p.0)
    }

    /// 按当前费用与星级查询售价。配置外的自定义形态沿用原有估价。
    pub(crate) fn sale_price(&self, cost: crate::board::CharacterCost) -> u32 {
        let base_cost = cost.number();
        debug_assert!(base_cost > 0 && self.stars > 0);
        crate::generated_run_catalog::economy::shop_prices(base_cost, self.stars).map_or_else(
            || {
                u32::from(base_cost)
                    .saturating_mul(self.copies())
                    .saturating_sub(u32::from(base_cost > 1 && self.stars > 1))
            },
            |p| p.1,
        )
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Units(Vec<Option<Unit>>);

impl RunState {
    pub(crate) fn grant_reward_character(&mut self, character: CharacterId) {
        self.grant_resolved(crate::reward::ResolvedReward::Character(character));
    }

    /// 复制奖励走普通库存和合成流程，跳过会再次抽取副本的监听。
    pub(crate) fn place_reward_character(&mut self, character: CharacterId) {
        self.place_reward_unit(Unit {
            character,
            stars: 1,
        });
    }

    pub(crate) fn grant_reward_unit(&mut self, unit: Unit) -> UnitId {
        self.dispatch(RunEvent::CardAcquired {
            character: unit.character,
            count: 1,
        });
        self.place_reward_unit(unit)
    }

    fn place_reward_unit(&mut self, unit: Unit) -> UnitId {
        debug_assert!((1..=self.catalog.special_star_cap(unit.character)).contains(&unit.stars));
        if let Some(body) = self.traits.moon_lord_body(unit.character) {
            debug_assert_eq!(unit.stars, 1);
            self.absorb_moon_lord();
            return body;
        }
        if let Some(pool) = &mut self.pool {
            pool.claim_reward_copies(unit.character, unit.copies());
        }
        let pos = self.board.reward_position();
        let id = self.allocate_reserved_unit(unit);
        self.write_position(pos, Some(id));
        self.finish_promotion((pos, id), unit.character)
    }

    pub fn insert_unit(&mut self, unit: Unit) -> UnitId {
        debug_assert!((1..=self.catalog.special_star_cap(unit.character)).contains(&unit.stars));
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
        self.dispatch(RunEvent::CardAcquired {
            character: unit.character,
            count: 1,
        });
        self.allocate_reserved_unit(unit)
    }

    fn allocate_reserved_unit(&mut self, unit: Unit) -> UnitId {
        if let Some(pool) = &mut self.pool {
            pool.acquire_reserved(unit.character, unit.copies());
        }
        let id = self.units.allocate(unit);
        self.traits.track_moon_lord(unit.character, id);
        self.ownership_changed(unit.character);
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
        self.units.get(id)
    }

    pub fn sale_price(&self, id: UnitId) -> u32 {
        if !self.units.contains(id) || self.is_summoned(id) {
            return 0;
        }
        let unit = self.unit(id);
        unit.sale_price(self.actual_cost(unit.character))
    }

    /// 当前实例可由玩家出售。闭关、终身雇佣和召唤物限制均在这里检查。
    pub fn can_sell_unit(&self, id: UnitId) -> bool {
        self.units.contains(id)
            && !self.is_summoned(id)
            && !self.effects.is_retained(id)
            && self.retreat_remaining(id).is_none()
    }

    /// 出售本局存活实例，按装备槽顺序收回装备并返回售价。余额在金币上限封顶。
    pub fn sell_unit(&mut self, id: UnitId) -> u32 {
        if !self.can_sell_unit(id) {
            return 0;
        }
        let price = self.sale_price(id);
        self.withdraw_sale(id);
        self.economy.credit(price);
        price
    }

    pub(crate) fn withdraw_sale(&mut self, id: UnitId) {
        self.withdraw_owned_unit(id, true);
    }
    pub(crate) fn withdraw_owned_unit(&mut self, id: UnitId, sale: bool) {
        if let Some(pos) = self.board.position_of(id) {
            self.write_position(pos, None);
        }
        if sale {
            self.dispatch(RunEvent::CharacterSold(id));
        } else {
            self.items.return_to_bag(id);
        }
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
        debug_assert!(self.board.position_of(id).is_none());
        debug_assert!(!self.items.equipment().iter().any(
            |e| matches!(e.location, crate::items::EquipmentLocation::Equipped { unit, .. } if unit == id)
        ));
        self.effects.forget_participant(id);
        self.traits.forget_moon_lord(id);
        self.units.0[id.0].take().expect("live unit ID")
    }
}

impl Units {
    pub(crate) fn get(&self, id: UnitId) -> &Unit {
        self.0[id.0].as_ref().expect("live unit ID")
    }

    pub(super) fn allocate(&mut self, unit: Unit) -> UnitId {
        let id = UnitId(self.0.len());
        self.0.push(Some(unit));
        id
    }

    /// 使用与 unit 相同的存活 ID 约定。
    pub(crate) fn get_mut(&mut self, id: UnitId) -> &mut Unit {
        self.0[id.0].as_mut().expect("live unit ID")
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn live_id(&self, number: usize) -> Option<UnitId> {
        let id = UnitId(number);
        self.contains(id).then_some(id)
    }

    pub(crate) fn contains(&self, id: UnitId) -> bool {
        self.0.get(id.0).is_some_and(Option::is_some)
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
        run.units.get_mut(second).stars = 2;
        assert_eq!(run.unit(second).stars, 2);
        let ids: Vec<_> = run.units().map(|(id, _)| id).collect();
        assert_eq!(ids, [second, third]);
        run.set_position(crate::Position::Field(0), Some(ids[0]))
            .unwrap();
        assert_eq!(run.board.field(), &[Some(second)]);
    }
}
