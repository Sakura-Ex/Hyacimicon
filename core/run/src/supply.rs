use crate::{CharacterId, route::WrongRouteStage};

/// 候选装备由调用方分配实例 ID，领取时放入部品栏。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyEquipment {
    pub instance_id: u32,
    pub definition_id: u32,
}

/// 一组可见的角色与装备。调用方持有整组候选，策略返回所选下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyOption<'a> {
    pub character: CharacterId,
    pub equipment: &'a [SupplyEquipment],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeSupplyError {
    WrongStage(WrongRouteStage),
    InvalidChoice,
}

impl SupplyOption<'_> {
    pub(crate) fn grant(
        self,
        run: &mut crate::RunState,
        recipe: &impl Fn(u32, u32) -> Option<u32>,
    ) {
        if let Some(pool) = &mut run.pool {
            pool.claim_supply_copy(self.character);
        }
        let pos = run.board.reward_position();
        let id = run.insert_reserved_unit(crate::Unit {
            character: self.character,
            stars: 1,
        });
        run.write_position(pos, Some(id));
        run.finish_promotion((pos, id), self.character, recipe);
        for item in self.equipment {
            run.add_equipment(crate::Equipment {
                definition_id: item.definition_id,
                instance_id: item.instance_id,
                location: crate::EquipmentLocation::Bag,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        EquipmentLocation, Health, NodeResult,
        route::{NodeOutcome, ROUTE, RouteChange, RouteProgress, RouteStage},
    };

    #[test]
    fn exhausted_reward_can_wait_in_overflow_and_sell_back() {
        use crate::{CardPool, Layout, Position, RunState, Unit};
        let pool = CardPool::new(crate::tests::catalog([1, 0, 0, 0, 1], 3));
        let character = pool.character_id(5, 0);
        let mut run = RunState::with_card_pool(
            Layout {
                field: 1,
                bench: 1,
                offers: 1,
                crystal_kinds: 0,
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
        offer.grant(&mut run, &|_, _| None);
        let extra = run.overflow()[0].unwrap();
        assert_eq!(run.bench(), &[Some(owned)]);
        assert_eq!(run.card_pool().unwrap().remaining(character), 0);
        let mut route = RouteProgress::default();
        assert_eq!(
            route.finish_node(&mut run, 0, NodeOutcome::RewardClaimed, |_| 0),
            Err(crate::route::FinishNodeError::OverflowOccupied)
        );
        run.sell_unit(owned);
        assert_eq!(run.card_pool().unwrap().remaining(character), 8);
        run.swap_positions(Position::Overflow(0), Position::Bench(0))
            .unwrap();
        assert!(!run.has_overflow_units());
        assert_eq!(run.bench(), &[Some(extra)]);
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
                crystal_kinds: 0,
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
        .grant(&mut run, &|_, _| None);
        assert_eq!(run.field(), &[Some(field)]);
        assert_eq!(run.unit(field).stars, 2);
        assert_eq!(run.units().count(), 1);
        assert!(!run.has_overflow_units());
    }

    #[test]
    fn first_supply_grants_the_selected_bundle_and_enters_one_six() {
        let mut run = crate::tests::state();
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let mut route = RouteProgress::default();
        for _ in 0..2 {
            route
                .finish_node(&mut run, 0, NodeOutcome::RewardClaimed, |_| 0)
                .unwrap();
        }
        route.complete_investment(&mut run, |_| 0).unwrap();
        for _ in 0..2 {
            let opening = run.coins();
            route
                .finish_node(
                    &mut run,
                    opening,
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
            run.coins(),
            run.win_streak(),
            run.shop_level(),
            run.shop_experience(),
            run.health(),
        );
        let items = [
            SupplyEquipment {
                instance_id: 7,
                definition_id: 20,
            },
            SupplyEquipment {
                instance_id: 8,
                definition_id: 30,
            },
        ];
        let offers = [0, 1, 2].map(|i| SupplyOption {
            character: run.catalog().character_id(1, i),
            equipment: if i == 1 { &items[1..] } else { &items[..1] },
        });
        assert_eq!(
            route.take_supply(&mut run, &offers, 3, |_, _| None, |_| 0),
            Err(TakeSupplyError::InvalidChoice)
        );
        let next = route
            .take_supply(&mut run, &offers, 1, |_, _| None, |_| 0)
            .unwrap();
        assert_eq!(next, RouteChange::Entered(ROUTE[5]));
        assert_eq!(route.entered_nodes(), 5);
        assert_eq!(run.units().count(), 1);
        assert_eq!(
            run.unit(run.bench()[0].unwrap()).character,
            offers[1].character
        );
        assert_eq!(
            run.equipment(),
            &[crate::Equipment {
                instance_id: 8,
                definition_id: 30,
                location: EquipmentLocation::Bag
            }]
        );
        assert_eq!(
            (
                run.coins(),
                run.win_streak(),
                run.shop_level(),
                run.shop_experience(),
                run.health()
            ),
            before
        );
    }
}
