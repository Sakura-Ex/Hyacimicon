use crate::{CharacterId, PurchaseError, RunState, Unit, UnitId};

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
    /// 按实际费用筛选。四、五费阿哈只有一星本体，重复获取无法保留原实例。
    fn transform_targets(
        &self,
        old: Unit,
        cost: u8,
    ) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        let aha = self.traits.moon_lord_rules().aha;
        let range = self.catalog.tier_range(usize::from(cost - 1));
        range
            .map(|i| self.catalog.id_at(i))
            .chain((cost == 5).then_some(aha))
            .filter(move |&ch| {
                ch != old.character
                    && self.catalog.get(ch).max_stars >= old.stars
                    && (ch != aha
                        || (self.character_cost(aha) == cost
                            && old.stars == 1
                            && self.moon_lord_body(aha).is_none()))
            })
    }

    pub(super) fn replace_reserve(&mut self, id: UnitId, target: Unit) {
        let old = *self.unit(id);
        self.pool.as_mut().unwrap().exchange_owned(old, target);
        self.forget_moon_lord(id);
        *self.unit_mut(id) = target;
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
