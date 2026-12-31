//! 千星商会的商店概率保护、自动刷新保底和高星货位。
use super::{CharacterId, RunState, Unit};
use crate::{TraitId, effect::Draw};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(super) struct Floor {
    pub trait_id: TraitId,
    pub peaks: [u8; 5],
}

impl RunState {
    pub(super) fn chamber_floor(&self, level: u8) -> Option<Floor> {
        let trait_id = self.chamber_trait()?;
        let mut peaks = [0; 5];
        for i in 1..=level {
            for (peak, &v) in peaks.iter_mut().zip(self.odds_at_level(i)) {
                *peak = (*peak).max(v);
            }
        }
        Some(Floor { trait_id, peaks })
    }

    // 4.8 GridFightRoleStar 仅有一、二费全员与白厄有四星。常规合成上限单独处理。
    pub(crate) fn special_star_cap(&self, id: CharacterId) -> u8 {
        let spec = self.catalog.get(id);
        if spec.max_stars == 3
            && self
                .catalog
                .s2_role(id)
                .is_some_and(|n| spec.base_cost <= 2 || n == 140802)
        {
            4
        } else {
            spec.max_stars
        }
    }

    pub(super) fn roll_chamber_stars(&mut self, draw: Draw<'_>) {
        if self.chamber_rank() < 6 {
            return;
        }
        let single = self.traits.single_star_aha();
        let size = self.offers().len();
        self.shop.offer_stars.resize(size, 1);
        for i in 0..size {
            let Some(unit) = self.shop_unit(i) else {
                continue;
            };
            let ch = unit.character;
            if Some(ch) == single {
                continue;
            }
            // 暂把三组参数解释成按费用递减的概率，先判罕见的高星，四星缺配置时降为三星。
            let step = usize::from(self.character_cost(ch).clamp(1, 5) - 1);
            let roll = draw(100);
            let stars = if roll < 5 - step {
                4
            } else if roll < 15 - 3 * step {
                3
            } else if roll < 45 - 8 * step {
                2
            } else {
                1
            };
            let stars = stars.min(self.special_star_cap(ch)).max(unit.stars);
            if stars > unit.stars {
                let upgraded = Unit {
                    character: ch,
                    stars,
                };
                // 高星的额外份数沿用神迹的签账方式，退回时按实际星级冲抵。
                self.pool
                    .as_mut()
                    .unwrap()
                    .claim_reward_copies(ch, upgraded.copies() - unit.copies());
                self.shop.offer_stars[i] = stars;
            }
            if stars > 1 {
                self.shop.discounted.push(i);
            }
        }
    }
}
