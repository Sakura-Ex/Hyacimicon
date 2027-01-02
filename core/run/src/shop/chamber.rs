//! 千星商会的商店概率保护、自动刷新保底和高星货位。
use super::{RunState, Unit};
use crate::{effect::Draw, traits::TraitId};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(super) struct Floor {
    pub trait_id: TraitId,
    pub peaks: [u8; 5],
}

impl Floor {
    pub(super) fn at(run: &RunState, level: u8) -> Option<Floor> {
        let trait_id = run.chamber_trait()?;
        let mut peaks = [0; 5];
        for i in 1..=level {
            for (peak, &v) in peaks.iter_mut().zip(run.odds_at_level(i)) {
                *peak = (*peak).max(v);
            }
        }
        Some(Floor { trait_id, peaks })
    }
}

impl super::Shop {
    pub(super) fn roll_chamber_stars(
        &mut self,
        pool: &mut super::CardPool,
        traits: &crate::traits::Traits,
        draw: Draw<'_>,
    ) {
        let single = traits.single_star_aha();
        let size = self.offers().len();
        self.offer_stars.resize(size, 1);
        for i in 0..size {
            let Some(unit) = self.unit(i) else {
                continue;
            };
            let ch = unit.character;
            if Some(ch) == single {
                continue;
            }
            // 暂把三组参数解释成按费用递减的概率，先判罕见的高星，四星缺配置时降为三星。
            let step = usize::from(traits.cost(pool.catalog(), ch).number().clamp(1, 5) - 1);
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
            let stars = stars
                .min(pool.catalog().special_star_cap(ch))
                .max(unit.stars);
            if stars > unit.stars {
                let upgraded = Unit {
                    character: ch,
                    stars,
                };
                // 高星的额外份数沿用神迹的签账方式，退回时按实际星级冲抵。
                pool.claim_reward_copies(ch, upgraded.copies() - unit.copies());
                self.offer_stars[i] = stars;
            }
            if stars > 1 {
                self.discounted.push(i);
            }
        }
    }
}
