use crate::{CharacterId, route::WrongRouteStage};

/// 一组可见的角色与装备。调用方持有整组候选，策略返回所选下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyOption<'a> {
    pub character: CharacterId,
    pub equipment: &'a [u32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeSupplyError {
    WrongStage(WrongRouteStage),
    InvalidChoice,
    UnknownCharacter(CharacterId),
    UnknownEquipment(u32),
    InvalidEquipmentCount {
        index: usize,
        expected: usize,
        actual: usize,
    },
}

impl SupplyOption<'_> {
    pub(crate) fn primary(&self, run: &crate::RunState) -> crate::companion::SupplyReward {
        use crate::companion::SupplyReward::*;
        match run.companion.effect() {
            110003 => Box(crate::items::EquipmentBoxKind::Basic),
            110004 => Box(crate::items::EquipmentBoxKind::Advanced),
            effect => {
                let stars = if Some(self.character) == run.traits.single_star_aha() {
                    1
                } else if effect == 109004 {
                    2
                } else if run.companion.supply_cost() == Some(1) {
                    3
                } else {
                    1
                };
                Character(crate::Unit {
                    character: self.character,
                    stars,
                })
            }
        }
    }
    pub(crate) fn grant(self, run: &mut crate::RunState) {
        use crate::companion::SupplyReward::*;
        match self.primary(run) {
            Box(kind) => run.grant_reward_box(kind),
            Character(unit) if unit.stars > 1 => {
                run.grant_reward_unit(unit);
            }
            Character(unit) => run.grant_reward_character(unit.character),
        }
        for &definition in self.equipment {
            run.grant_resolved(crate::reward::ResolvedReward::Equipment(definition));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Health,
        items::EquipmentLocation,
        route::{NodeOutcome, NodeResult, ROUTE, RouteChange, RouteProgress, RouteStage},
    };

    #[test]
    fn exhausted_reward_can_wait_in_overflow_and_sell_back() {
        use crate::{Layout, Position, RunState, Unit, shop::CardPool};
        let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 1], 3));
        let character = pool.character_id(5, 0);
        let mut run = RunState::with_card_pool(
            Layout {
                field: 1,
                bench: 1,
                offers: 1,
            },
            pool,
        );
        let owned = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        run.set_position(Position::Bench(0), Some(owned)).unwrap();
        let offer = SupplyOption {
            character,
            equipment: &[],
        };
        offer.grant(&mut run);
        let extra = run.board.overflow()[0].unwrap().unit().unwrap();
        assert_eq!(
            run.board.bench(),
            &[Some(crate::board::BenchOccupant::Unit(owned))]
        );
        assert_eq!(run.card_pool().unwrap().remaining(character), 0);
        let mut route = RouteProgress::default();
        assert_eq!(
            route.finish_node(
                &mut run,
                NodeOutcome::RewardClaimed { opening_coins: 0 },
                |_| 0
            ),
            Err(crate::route::FinishNodeError::OverflowOccupied)
        );
        run.sell_unit(owned);
        assert_eq!(run.card_pool().unwrap().remaining(character), 8);
        run.swap_positions(Position::Overflow(0), Position::Bench(0))
            .unwrap();
        assert!(!run.has_overflow_occupants());
        assert_eq!(
            run.board.bench(),
            &[Some(crate::board::BenchOccupant::Unit(extra))]
        );
        run.sell_unit(extra);
        assert_eq!(run.card_pool().unwrap().remaining(character), 9);
    }

    #[test]
    fn overflow_reward_completes_a_promotion_on_the_field() {
        use crate::{Layout, Position, RunState, Unit};
        let mut run = RunState::empty(
            Layout {
                field: 1,
                bench: 1,
                offers: 0,
            },
            crate::tests::fixtures(),
        );
        let character = run.catalog().character_id(1, 0);
        let copy = Unit {
            character,
            stars: 1,
        };
        let field = run.insert_unit(copy);
        let bench = run.insert_unit(copy);
        run.set_position(Position::Field(0), Some(field)).unwrap();
        run.set_position(Position::Bench(0), Some(bench)).unwrap();
        SupplyOption {
            character,
            equipment: &[],
        }
        .grant(&mut run);
        assert_eq!(run.board.field(), &[Some(field)]);
        assert_eq!(run.unit(field).stars, 2);
        assert_eq!(run.units().count(), 1);
        assert!(!run.has_overflow_occupants());
    }

    #[test]
    fn first_supply_grants_the_selected_bundle_and_enters_one_six() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let mut route = RouteProgress::default();
        for _ in 0..2 {
            route
                .finish_node(
                    &mut run,
                    NodeOutcome::RewardClaimed { opening_coins: 0 },
                    |_| 0,
                )
                .unwrap();
        }
        route.complete_investment(&mut run, |_| 0).unwrap();
        for _ in 0..2 {
            route.start_battle(&run).unwrap();
            route
                .finish_node(
                    &mut run,
                    NodeOutcome::Combat {
                        result: NodeResult::Win,
                        progress_percent: 100.0,
                    },
                    |_| 0,
                )
                .unwrap();
        }
        assert_eq!(
            (route.current().id, route.stage(), route.entered_nodes()),
            ("1-5", RouteStage::SupplyChoice, 4)
        );
        let before = (
            run.economy.coins(),
            run.win_streak(),
            run.economy.level(),
            run.economy.experience(),
            run.health(),
        );
        let items = [20, 30, 30];
        let offers = [0, 1, 2].map(|i| SupplyOption {
            character: run.catalog().character_id(1, i),
            equipment: if i == 1 { &items[1..] } else { &items[..1] },
        });
        assert_eq!(
            route.take_supply(&mut run, &offers, 3, |_| 0),
            Err(TakeSupplyError::InvalidChoice)
        );
        let next = route.take_supply(&mut run, &offers, 1, |_| 0).unwrap();
        assert_eq!(next, RouteChange::Entered(ROUTE[5]));
        assert_eq!(route.entered_nodes(), 5);
        assert_eq!(run.units().count(), 2);
        assert_eq!(
            run.unit(run.board.bench()[0].unwrap().unit().unwrap())
                .character,
            offers[1].character
        );
        assert_eq!(
            run.items.equipment(),
            &[
                crate::items::Equipment {
                    instance_id: 1,
                    definition_id: 30,
                    location: EquipmentLocation::Bag
                },
                crate::items::Equipment {
                    instance_id: 2,
                    definition_id: 30,
                    location: EquipmentLocation::Bag
                }
            ]
        );
        assert_eq!(
            (
                run.economy.coins(),
                run.win_streak(),
                run.economy.level(),
                run.economy.experience(),
                run.health()
            ),
            before
        );
    }
}
