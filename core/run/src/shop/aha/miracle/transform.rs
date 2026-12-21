use crate::{CharacterId, Consumable, Position, PurchaseError, RunState, Unit, UnitId};

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Random,
    Upgrade,
}

fn pick<T>(
    mut choices: impl Iterator<Item = T> + Clone,
    below: &mut impl FnMut(usize) -> usize,
) -> Option<T> {
    match choices.clone().count() {
        0 => None,
        1 => choices.next(),
        n => choices.nth(below(n)),
    }
}

impl RunState {
    fn characters_at_cost(&self, cost: u8) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        let aha = self.traits.moon_lord_rules().aha;
        self.catalog
            .tier_range(usize::from(cost - 1))
            .map(|i| self.catalog.id_at(i))
            .chain((cost == 5).then_some(aha))
            .filter(move |&ch| ch != aha || self.character_cost(ch) == cost)
    }

    /// 四、五费阿哈只有一星本体，重复获取无法保留原实例。
    fn transform_targets(
        &self,
        old: Unit,
        cost: u8,
    ) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        let aha = self.traits.moon_lord_rules().aha;
        self.characters_at_cost(cost).filter(move |&ch| {
            ch != old.character
                && self.catalog.get(ch).max_stars >= old.stars
                && (ch != aha || (old.stars == 1 && self.moon_lord_body(aha).is_none()))
        })
    }

    /// 同类相吸先预留同一角色两张，再按普通规则刷新余下货位。
    pub(super) fn refresh_matching_pair(
        &mut self,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let pool = self.pool.as_ref().unwrap();
        let candidates = self.board.reserve_positions().filter_map(|pos| {
            let unit = self.unit(self.board.unit_at(pos)?);
            let ch = unit.character;
            (unit.stars < self.catalog.get(ch).max_stars
                && self.moon_lord_body(ch).is_none()
                && pool.can_offer_pair(ch, &self.shop))
            .then_some(ch)
        });
        let ch = pick(candidates, &mut below).ok_or(PurchaseError::InsufficientCandidates)?;
        // 本次购买已经成功，先关闭神迹再重发第五格。
        self.shop.miracle_ready = false;
        self.refresh_with_guaranteed([ch; 2], below);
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
            .find_map(|pos| self.board.unit_at(pos).map(|id| (pos, id)))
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
            let Some(id) = self.board.unit_at(pos) else {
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
        self.health.current = 1;
        Ok(())
    }

    pub(super) fn replace_reserve(&mut self, id: UnitId, target: Unit) {
        let old = *self.unit(id);
        self.pool.as_mut().unwrap().exchange_owned(old, target);
        self.forget_moon_lord(id);
        *self.unit_mut(id) = target;
        self.return_incompatible_equipment(id, target.character);
        self.track_moon_lord(target.character, id);
    }

    pub(super) fn transform_one(
        &mut self,
        cost: u8,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(), PurchaseError> {
        let sources = self.board.reserve_positions().filter_map(|pos| {
            let id = self.board.unit_at(pos)?;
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
            let Some(id) = self.board.unit_at(pos) else {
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
            if let Some(id) = self.board.unit_at(pos) {
                self.finish_promotion((pos, id), self.unit(id).character);
            }
        }
        Ok(())
    }
}
