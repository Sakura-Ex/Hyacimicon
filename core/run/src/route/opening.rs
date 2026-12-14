use std::sync::Arc;

use crate::{
    CardPool, CharacterCatalog, CharacterId, Health, Layout, Position, RunState, Unit,
    route::RouteProgress,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct OpeningBonuses {
    pub coin_blessing_unlocked: bool,
    pub cleared_first_plane_last_run: bool,
}

impl RunState {
    /// 创建已进入 1-1 的标准局面。四个一星角色使用调用方给定的空场格或备战格。
    pub fn start_standard(
        layout: Layout,
        catalog: Arc<CharacterCatalog>,
        starting_hp: u32,
        lineup: [(CharacterId, Position); 4],
        below: impl FnMut(usize) -> usize,
    ) -> (Self, RouteProgress) {
        Self::start_standard_with_bonuses(
            layout,
            catalog,
            starting_hp,
            lineup,
            OpeningBonuses::default(),
            below,
        )
    }

    pub fn start_standard_with_bonuses(
        layout: Layout,
        catalog: Arc<CharacterCatalog>,
        starting_hp: u32,
        lineup: [(CharacterId, Position); 4],
        bonuses: OpeningBonuses,
        below: impl FnMut(usize) -> usize,
    ) -> (Self, RouteProgress) {
        assert!(starting_hp > 0, "starting HP must be positive");
        let mut run = Self::with_card_pool(layout, CardPool::new(catalog));
        run.set_health(Health {
            current: starting_hp,
            maximum: starting_hp,
        });
        run.set_coins(3);
        run.set_shop_progress(3, 0);
        for (character, position) in lineup {
            let unit = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            run.set_position(position, Some(unit))
                .expect("starting field contains distinct characters");
        }
        let route = RouteProgress::opening(&mut run, bonuses, below);
        (run, route)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::RouteStage;

    #[test]
    #[should_panic(expected = "starting HP must be positive")]
    fn rejects_zero_health_before_dealing() {
        RunState::start_standard(
            Layout {
                offers: 5,
                field: 10,
                bench: 9,
            },
            crate::tests::fixtures(),
            0,
            std::array::from_fn(|i| (crate::tests::character(i), Position::Bench(i))),
            |_| unreachable!(),
        );
    }

    #[test]
    fn opening_reserves_lineup_before_a_single_free_deal() {
        let catalog = crate::tests::catalog([3, 2, 1, 0, 0], 3);
        let ones = [0, 1, 2].map(|i| catalog.character_id(1, i));
        let twos = [0, 1].map(|i| catalog.character_id(2, i));
        let lineup = [
            (ones[0], Position::Field(0)),
            (ones[1], Position::Field(1)),
            (twos[0], Position::Field(2)),
            (twos[1], Position::Bench(0)),
        ];
        let start = |mut seed: u32| {
            let mut bounds = Vec::new();
            let (run, route) = RunState::start_standard(
                Layout {
                    offers: 5,
                    field: 13,
                    bench: 9,
                },
                Arc::clone(&catalog),
                80,
                lineup,
                |bound| {
                    bounds.push(bound);
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    seed as usize % bound
                },
            );
            (run, route, bounds)
        };
        let (mut run, route, draws) = start(42);
        let (copy, copy_route, copy_draws) = start(42);
        assert_eq!(route, copy_route);
        assert_eq!(
            (route.current().id, route.stage(), route.entered_nodes()),
            ("1-1", RouteStage::NodeEntered, 1)
        );
        assert_eq!(draws, [100, 88, 100, 87, 100, 86, 100, 85, 100, 84]);
        assert_eq!(draws, copy_draws);
        assert_eq!(run.offers(), copy.offers());
        assert_eq!(
            (run.coins(), run.shop_level(), run.shop_experience()),
            (3, 3, 0)
        );
        assert_eq!(
            run.health(),
            Health {
                current: 80,
                maximum: 80
            }
        );
        for (id, pos) in lineup {
            let slot = match pos {
                Position::Field(i) => run.field()[i],
                Position::Bench(i) => run.bench()[i].and_then(crate::BenchOccupant::unit),
                Position::Overflow(_) => unreachable!(),
            };
            assert_eq!(
                *run.unit(slot.unwrap()),
                Unit {
                    character: id,
                    stars: 1
                }
            );
        }
        let pool = run.card_pool().unwrap();
        for id in ones
            .into_iter()
            .chain(twos)
            .chain([catalog.character_id(3, 0)])
        {
            let held = lineup.iter().filter(|(ch, _)| *ch == id).count() as u32;
            let offered = run.offers().iter().filter(|ch| **ch == Some(id)).count() as u32;
            assert_eq!(pool.remaining(id), pool.capacity(id) - held - offered);
            assert_eq!(pool.remaining(id), copy.card_pool().unwrap().remaining(id));
        }
        run.buy_shop_offer(0).unwrap();
        assert_eq!(run.coins(), 2);
        assert_eq!(copy.coins(), 3);
        assert!(copy.offers()[0].is_some());
    }
}
