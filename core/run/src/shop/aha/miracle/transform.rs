use crate::sampling::pick;
use crate::{CharacterId, Consumable, Position, PurchaseError, RunState, Unit, UnitId};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Random,
    Upgrade,
}

impl RunState {
    /// 四、五费阿哈只有一星本体，重复获取无法保留原实例。
    fn transform_targets(
        &self,
        old: Unit,
        cost: u8,
    ) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        self.recruitable(cost, old.stars)
            .filter(move |&ch| ch != old.character && self.moon_lord_body(ch).is_none())
    }

    /// 同类相吸先预留同一角色两张，再按普通规则刷新余下货位。
    pub(super) fn refresh_matching_pair(
        &mut self,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let pool = self.pool.as_ref().unwrap();
        let candidates = self.board.reserve_positions().filter_map(|pos| {
            let unit = self.unit(self.available_reserve(pos)?);
            let ch = unit.character;
            (unit.stars < self.catalog.get(ch).max_stars
                && self.moon_lord_body(ch).is_none()
                && pool.can_offer_pair(ch, &self.shop))
            .then_some(ch)
        });
        let ch = pick(candidates, &mut below).ok_or(PurchaseError::InsufficientCandidates)?;
        // 本次购买已经成功，先关闭神迹再重发第五格。
        self.shop.miracle_ready = false;
        self.refresh_with_guaranteed(self.shop_level(), &[ch; 2], false, below);
        Ok(())
    }

    fn retire_reserve(&mut self, pos: Position, id: UnitId) {
        self.write_position(pos, None);
        self.items.return_to_bag(id);
        self.remove_unit(id);
    }

    pub(super) fn split_same_cost(
        &mut self,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let (pos, id) = self
            .board
            .reserve_positions()
            .find_map(|pos| self.available_reserve(pos).map(|id| (pos, id)))
            .ok_or(PurchaseError::InsufficientCandidates)?;
        let cost = self.character_cost(self.unit(id).character);
        if cost > 5 {
            return Err(PurchaseError::InsufficientCandidates);
        }
        // 发放可能令阿哈升费，因此先从同一份名单独立抽完三次。
        let selected: [_; 3] = {
            let candidates = self.characters_at_cost(cost);
            let n = candidates.clone().count();
            debug_assert!(n > 0);
            std::array::from_fn(|_| {
                candidates
                    .clone()
                    .nth(if n == 1 { 0 } else { below(n) })
                    .unwrap()
            })
        };
        self.retire_reserve(pos, id);
        for ch in selected {
            self.grant_reward_character(ch);
        }
        Ok(())
    }

    pub(super) fn exchange_projectors(&mut self) -> Result<(), PurchaseError> {
        let mut exchanged = false;
        for pos in self.board.reserve_positions() {
            let Some(id) = self.available_reserve(pos) else {
                continue;
            };
            let item = match self.character_cost(self.unit(id).character) {
                1 => Consumable::InternProjector,
                2 | 3 => Consumable::EmployeeProjector,
                4 | 5 => Consumable::PerfectProjector,
                _ => continue,
            };
            self.retire_reserve(pos, id);
            self.grant_consumable(item);
            exchanged = true;
        }
        if !exchanged {
            return Err(PurchaseError::InsufficientCandidates);
        }
        self.spend_health(self.health.current.saturating_sub(1));
        Ok(())
    }

    pub(super) fn replace_reserve(&mut self, id: UnitId, target: Unit) {
        let old = *self.unit(id);
        if let Some(pool) = &mut self.pool {
            pool.exchange_owned(old, target);
        }
        self.forget_moon_lord(id);
        *self.unit_mut(id) = target;
        self.return_incompatible_equipment(id, target.character);
        self.track_moon_lord(target.character, id);
        self.ownership_changed(target.character);
        if old.character != target.character {
            self.record_spotlight_acquisition(target.character, 1);
        }
    }

    /// 先处理高费用，腾出下一档候选。保留星级、实例和场格，跳过召唤分身。
    pub(crate) fn promote_field_costs(&mut self, mut below: impl FnMut(usize) -> usize) {
        let mut members: Vec<_> = self
            .board
            .fielded_units()
            .filter(|&id| !self.is_summoned(id))
            .map(|id| (self.character_cost(self.unit(id).character), id))
            .collect();
        members.sort_by_key(|&(cost, _)| std::cmp::Reverse(cost));
        for (cost, id) in members {
            if cost >= 5 {
                continue;
            }
            let Some(Position::Field(slot)) = self.board.position_of(id) else {
                continue;
            };
            let Some(character) = pick(self.field_upgrade_targets(id, slot, None), &mut below)
            else {
                continue;
            };
            self.upgrade_field_unit(id, slot, character);
        }
    }

    /// 意志传承和全员升费共用同星级候选，保留原格的前后台和同名约束。
    pub(crate) fn field_upgrade_targets(
        &self,
        id: UnitId,
        slot: usize,
        spotlight: Option<crate::spotlight::SpotlightMode>,
    ) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        let retiring = spotlight.and_then(crate::spotlight::SpotlightMode::replacing);
        let room = self.field_upgrade_room(id, slot, retiring);
        let old = *self.unit(id);
        let cost = self.character_cost(old.character);
        self.recruitable(cost.saturating_add(1).min(5), old.stars)
            .filter(move |&ch| {
                // 意志传承会覆盖新角色的原光环。普通全员升费仍须为高傲巨人多留一人口。
                cost < 5
                    && room > 0
                    && (room > 1 || spotlight.is_some() || !self.has_giant_spotlight(ch))
                    && self.moon_lord_body(ch).is_none()
                    && !self.retreat_blocks_after(ch, retiring)
                    && !(slot < crate::FRONT_SLOTS
                        && self
                            .catalog
                            .s2_role(ch)
                            .is_some_and(currency_wars_rules::requires_back_row))
                    && !self
                        .board
                        .fielded_units()
                        .any(|other| other != id && self.unit(other).character == ch)
                    && self.can_transform_twin(id, ch)
            })
    }

    pub(crate) fn upgrade_field_unit(&mut self, id: UnitId, slot: usize, character: CharacterId) {
        let old = *self.unit(id);
        self.write_position(Position::Field(slot), None);
        self.replace_reserve(id, Unit { character, ..old });
        let pos = if self.set_position(Position::Field(slot), Some(id)).is_ok() {
            Position::Field(slot)
        } else {
            let p = self.board.reward_position();
            self.write_position(p, Some(id));
            p
        };
        self.finish_promotion((pos, id), character);
    }

    /// 空位和箱子保留原格号。全部同费替换后再升星。
    pub(crate) fn reroll_bench(
        &mut self,
        slots: std::ops::Range<usize>,
        mut below: impl FnMut(usize) -> usize,
    ) {
        for index in slots.clone() {
            let Some(id) = self.available_reserve(Position::Bench(index)) else {
                continue;
            };
            let old = *self.unit(id);
            let cost = self.character_cost(old.character);
            let target = pick(self.transform_targets(old, cost), &mut below);
            if let Some(character) = target {
                self.replace_reserve(id, Unit { character, ..old })
            }
        }
        for index in slots {
            let pos = Position::Bench(index);
            if let Some(id) = self.available_reserve(pos) {
                self.finish_promotion((pos, id), self.unit(id).character);
            }
        }
    }

    pub(super) fn transform_one(
        &mut self,
        cost: u8,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let sources = self.board.reserve_positions().filter_map(|pos| {
            let id = self.available_reserve(pos)?;
            let old = *self.unit(id);
            (self.character_cost(old.character) == cost
                && self.transform_targets(old, cost + 1).next().is_some())
            .then_some((pos, id))
        });
        let (pos, id) = pick(sources, &mut below).ok_or(PurchaseError::InsufficientCandidates)?;
        let target = pick(self.transform_targets(*self.unit(id), cost + 1), &mut below).unwrap();
        self.replace_reserve(
            id,
            Unit {
                character: target,
                stars: self.unit(id).stars,
            },
        );
        self.finish_promotion((pos, id), target);
        Ok(())
    }

    pub(super) fn transform_bench(
        &mut self,
        mode: Mode,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let mut changed = false;
        for pos in self.board.reserve_positions() {
            let Some(id) = self.available_reserve(pos) else {
                continue;
            };
            let old = *self.unit(id);
            let cost = match mode {
                Mode::Upgrade => {
                    let cost = self.character_cost(old.character);
                    if cost >= 5 {
                        continue;
                    }
                    cost + 1
                }
                Mode::Random => {
                    let tiers =
                        (1..=5).filter(|&cost| self.transform_targets(old, cost).next().is_some());
                    let Some(cost) = pick(tiers, &mut below) else {
                        continue;
                    };
                    cost
                }
            };
            let Some(target) = pick(self.transform_targets(old, cost), &mut below) else {
                continue;
            };
            self.replace_reserve(
                id,
                Unit {
                    character: target,
                    ..old
                },
            );
            changed = true;
        }
        if !changed {
            return Err(PurchaseError::InsufficientCandidates);
        }

        // 全部换完再升星，避免提前消耗尚未变换的角色。合成腾出的格子直接跳过。
        for pos in self.board.reserve_positions() {
            if let Some(id) = self.available_reserve(pos) {
                self.finish_promotion((pos, id), self.unit(id).character);
            }
        }
        Ok(())
    }
}
