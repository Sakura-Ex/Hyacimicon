use crate::{CharacterId, Position, RunState, Unit, UnitId};

/// 按商店等级排列，每行从一费到五费，单位为百分比。
const COST_ODDS: [[u8; 5]; 11] = [
    [100, 0, 0, 0, 0],
    [100, 0, 0, 0, 0],
    [100, 0, 0, 0, 0],
    [65, 25, 10, 0, 0],
    [45, 33, 20, 2, 0],
    [30, 40, 25, 5, 0],
    [19, 30, 40, 10, 1],
    [18, 25, 32, 22, 3],
    [15, 20, 25, 30, 10],
    [5, 10, 20, 40, 25],
    [3, 7, 15, 45, 30],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PurchaseError {
    EmptyOffer,
    InsufficientCoins,
    BenchFull,
}

#[derive(Clone, Debug)]
pub(crate) struct Shop {
    level: u8,
    experience: u32,
    offers: Box<[Option<CharacterId>]>,
}

impl Shop {
    pub(crate) fn empty(size: usize) -> Self {
        Self {
            level: 1,
            experience: 0,
            offers: vec![None; size].into(),
        }
    }
}

impl RunState {
    /// 购买指定货位的一星角色。price 是每张价格，recipe 按两个装备定义查询合成产物。
    /// field 按前台从左到右、后台从左到右排列。
    pub fn buy_shop_offer(
        &mut self,
        index: usize,
        price: u32,
        max_stars_for: impl FnOnce(CharacterId) -> u8,
        recipe: impl Fn(u32, u32) -> Option<u32>,
    ) -> Result<UnitId, PurchaseError> {
        let character = self.shop.offers[index].ok_or(PurchaseError::EmptyOffer)?;
        let mut balance = self
            .coins
            .checked_sub(price)
            .ok_or(PurchaseError::InsufficientCoins)?;
        let max_stars = max_stars_for(character);
        debug_assert!(max_stars >= 1);
        let empty = self.bench().iter().position(Option::is_none);
        let (first, second) = if max_stars == 1 {
            (None, None)
        } else {
            let mut copies = self.positioned_copies(character, 1);
            (copies.next(), copies.next())
        };
        if let Some(slot) = empty {
            let bought = self.insert_unit(Unit {
                character,
                stars: 1,
                max_stars,
            });
            self.set_position(Position::Bench(slot), Some(bought));
            self.coins = balance;
            self.shop.offers[index] = None;
            let (Some(first), Some(second)) = (first, second) else {
                return Ok(bought);
            };
            // 新买的一星进入备战席后，三个位置共同决定保留实例。
            let promoted =
                self.merge_three([first, second, (Position::Bench(slot), bought)], &recipe);
            return Ok(self.finish_promotion(promoted, character, &recipe));
        }

        // 满席的商店材料直接参与升星，没有临时站位或实例。
        let promoted = first.ok_or(PurchaseError::BenchFull)?;
        let (_, keep) = promoted;
        if let Some((position, consumed)) = second {
            self.merge_equipment(keep, &[consumed], &recipe);
            self.set_position(position, None);
            self.remove_unit(consumed);
        } else {
            let other = self
                .offers()
                .iter()
                .enumerate()
                .find(|(i, offer)| *i != index && **offer == Some(character))
                .map(|(i, _)| i)
                .ok_or(PurchaseError::BenchFull)?;
            balance = balance
                .checked_sub(price)
                .ok_or(PurchaseError::InsufficientCoins)?;
            self.shop.offers[other] = None;
        }
        self.coins = balance;
        self.shop.offers[index] = None;
        self.unit_mut(keep).stars = 2;
        Ok(self.finish_promotion(promoted, character, &recipe))
    }

    fn positioned_copies(
        &self,
        character: CharacterId,
        stars: u8,
    ) -> impl Iterator<Item = (Position, UnitId)> + '_ {
        self.field()
            .iter()
            .enumerate()
            .map(|(i, id)| (Position::Field(i), id))
            .chain(
                self.bench()
                    .iter()
                    .enumerate()
                    .map(|(i, id)| (Position::Bench(i), id)),
            )
            .filter_map(move |(pos, slot)| {
                let id = (*slot)?;
                let unit = self.unit(id);
                (unit.character == character && unit.stars == stars).then_some((pos, id))
            })
    }

    fn merge_three(
        &mut self,
        mut copies: [(Position, UnitId); 3],
        recipe: &impl Fn(u32, u32) -> Option<u32>,
    ) -> (Position, UnitId) {
        copies.sort_unstable_by_key(|(position, _)| *position);
        let [survivor, (pos_b, b), (pos_c, c)] = copies;
        let (_, keep) = survivor;
        self.merge_equipment(keep, &[b, c], recipe);
        for (position, id) in [(pos_b, b), (pos_c, c)] {
            self.set_position(position, None);
            self.remove_unit(id);
        }
        self.unit_mut(keep).stars += 1;
        survivor
    }

    fn finish_promotion(
        &mut self,
        mut promoted: (Position, UnitId),
        character: CharacterId,
        recipe: &impl Fn(u32, u32) -> Option<u32>,
    ) -> UnitId {
        loop {
            let unit = self.unit(promoted.1);
            if unit.stars >= unit.max_stars {
                break;
            }
            let pair = {
                let mut others = self
                    .positioned_copies(character, unit.stars)
                    .filter(|&(_, id)| id != promoted.1);
                others.next().zip(others.next())
            };
            let Some((a, b)) = pair else { break };
            promoted = self.merge_three([promoted, a, b], recipe);
        }
        promoted.1
    }

    pub fn shop_level(&self) -> u8 {
        self.shop.level
    }
    pub fn shop_experience(&self) -> u32 {
        self.shop.experience
    }
    pub fn set_shop_progress(&mut self, level: u8, experience: u32) {
        assert!((1..=11).contains(&level), "shop level must be in 1..=11");
        self.shop.level = level;
        self.shop.experience = experience;
    }
    /// 当前等级的一至五费百分比。
    pub fn shop_cost_odds(&self) -> &[u8; 5] {
        &COST_ODDS[usize::from(self.shop.level - 1)]
    }

    /// 根据 0..100 的均匀抽样返回费用 1..=5，可独立用于仅模拟费用的场景。
    pub fn roll_shop_cost(&self, roll: u8) -> u8 {
        debug_assert!(roll < 100);
        weighted_tier(self.shop_cost_odds(), roll) as u8 + 1
    }

    /// available 是本次刷新开始时可抽的一至五费牌，列表中的每个元素代表一张。
    /// below(n) 提供 0..n 的均匀随机数。已抽出的牌从输入列表移除。
    pub fn refresh_shop(
        &mut self,
        available: &mut [Vec<CharacterId>; 5],
        mut below: impl FnMut(usize) -> usize,
    ) {
        let mut weights = *self.shop_cost_odds();
        for (weight, cards) in weights.iter_mut().zip(available.iter()) {
            if cards.is_empty() {
                *weight = 0;
            }
        }
        let mut total: u8 = weights.iter().sum();
        for slot in &mut self.shop.offers {
            if total == 0 {
                *slot = None;
                continue;
            }
            let tier = weighted_tier(&weights, below(usize::from(total)) as u8);
            let cards = &mut available[tier];
            *slot = Some(cards.swap_remove(below(cards.len())));
            if cards.is_empty() {
                total -= weights[tier];
                weights[tier] = 0;
            }
        }
    }

    pub fn offers(&self) -> &[Option<CharacterId>] {
        &self.shop.offers
    }
    pub fn set_offer(&mut self, index: usize, offer: Option<CharacterId>) {
        self.shop.offers[index] = offer;
    }
}

fn weighted_tier(weights: &[u8; 5], roll: u8) -> usize {
    let mut end = 0;
    for (i, &weight) in weights.iter().enumerate() {
        end += weight;
        if roll < end {
            return i;
        }
    }
    unreachable!("roll must be below the sum of weights")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_level_allocates_exactly_its_percentages() {
        let mut run = crate::tests::state();
        assert_eq!(run.shop_level(), 1);
        for level in 1..=11 {
            run.set_shop_progress(level, 0);
            let mut counts = [0; 5];
            for roll in 0..100 {
                counts[usize::from(run.roll_shop_cost(roll) - 1)] += 1;
            }
            assert_eq!(&counts, run.shop_cost_odds());
        }
        run.set_shop_progress(7, 0);
        assert_eq!(
            [0, 18, 19, 48, 49, 88, 89, 98, 99].map(|r| run.roll_shop_cost(r)),
            [1, 1, 2, 2, 3, 3, 4, 4, 5]
        );
    }

    #[test]
    fn partial_pool_preserves_relative_odds() {
        let mut run = RunState::empty(crate::Layout {
            offers: 1,
            field: 0,
            bench: 0,
            crystal_kinds: 0,
        });
        run.set_shop_progress(7, 0);
        let mut three_cost = 0;
        for roll in 0..50 {
            let mut cards = [
                vec![],
                vec![],
                vec![CharacterId(3)],
                vec![CharacterId(4)],
                vec![],
            ];
            run.refresh_shop(&mut cards, |bound| match bound {
                50 => roll,
                1 => 0,
                _ => panic!("unexpected draw range"),
            });
            if run.offers()[0] == Some(CharacterId(3)) {
                three_cost += 1;
            } else {
                assert_eq!(run.offers()[0], Some(CharacterId(4)));
            }
        }
        assert_eq!(three_cost, 40);
    }

    #[test]
    fn refresh_draws_cost_then_one_remaining_copy() {
        let mut run = RunState::empty(crate::Layout {
            offers: 7,
            field: 0,
            bench: 0,
            crystal_kinds: 0,
        });
        run.set_shop_progress(10, 0);
        let id = CharacterId;
        let mut cards = [
            vec![id(10), id(11), id(10)],
            vec![id(20)],
            vec![id(30)],
            vec![id(40)],
            vec![id(50)],
        ];
        let mut draws = [
            (100, 0),
            (3, 1),
            (100, 5),
            (1, 0),
            (90, 5),
            (1, 0),
            (70, 5),
            (1, 0),
            (30, 5),
            (1, 0),
            (5, 4),
            (2, 1),
            (5, 0),
            (1, 0),
        ]
        .into_iter();
        run.set_offer(5, Some(id(999)));
        run.refresh_shop(&mut cards, |bound| {
            let (expected, value) = draws.next().unwrap();
            assert_eq!(bound, expected);
            value
        });
        assert!(draws.next().is_none());
        assert_eq!(
            run.offers(),
            &[
                Some(id(11)),
                Some(id(20)),
                Some(id(30)),
                Some(id(40)),
                Some(id(50)),
                Some(id(10)),
                Some(id(10))
            ]
        );
        assert!(cards.iter().all(Vec::is_empty));
    }

    #[test]
    fn ordinary_purchase_is_atomic() {
        let mut run = crate::tests::state();
        let held = Unit {
            character: CharacterId(2),
            stars: 1,
            max_stars: 3,
        };
        let first = run.insert_unit(held);
        run.set_position(Position::Bench(0), Some(first));
        let card = CharacterId(7);
        run.set_offer(0, Some(held.character));
        run.set_offer(1, Some(card));
        run.set_coins(2);

        assert_eq!(
            run.buy_shop_offer(1, 3, |_| 3, |_, _| None),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.coins(), 2);
        assert_eq!(run.offers(), &[Some(held.character), Some(card), None]);
        assert_eq!(run.bench(), &[Some(first), None]);
        assert_eq!(run.unit_slots(), &[Some(held)]);

        let bought = run.buy_shop_offer(1, 2, |_| 3, |_, _| None).unwrap();
        assert_eq!(
            run.unit(bought),
            &Unit {
                character: card,
                stars: 1,
                max_stars: 3
            }
        );
        assert_eq!(
            run.buy_shop_offer(1, 2, |_| 3, |_, _| None),
            Err(PurchaseError::EmptyOffer)
        );
        assert_eq!(
            run.buy_shop_offer(0, 0, |_| 3, |_, _| None),
            Err(PurchaseError::BenchFull)
        );
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(held.character), None, None]);
        assert_eq!(run.bench(), &[Some(first), Some(bought)]);
        assert_eq!(
            run.unit_slots(),
            &[
                Some(held),
                Some(Unit {
                    character: card,
                    stars: 1,
                    max_stars: 3
                })
            ]
        );
    }

    #[test]
    fn clearing_offer_keeps_neighboring_positions() {
        let mut run = crate::tests::state();
        assert_eq!(run.offers(), &[None; 3]);
        for (index, id) in [4, 4, 8].into_iter().enumerate() {
            run.set_offer(index, Some(CharacterId(id)));
        }
        run.set_offer(1, None);
        assert_eq!(
            run.offers(),
            &[Some(CharacterId(4)), None, Some(CharacterId(8))]
        );
    }

    #[test]
    fn full_bench_can_buy_two_cards_in_one_click() {
        let mut run = crate::tests::state();
        let target = CharacterId(7);
        let survivor = run.insert_unit(Unit {
            character: target,
            stars: 1,
            max_stars: 3,
        });
        run.set_position(Position::Field(0), Some(survivor));
        for slot in 0..2 {
            let filler = run.insert_unit(Unit {
                character: CharacterId(4),
                stars: 1,
                max_stars: 3,
            });
            run.set_position(Position::Bench(slot), Some(filler));
        }
        for index in 0..3 {
            run.set_offer(index, Some(target));
        }
        run.set_coins(3);
        assert_eq!(
            run.buy_shop_offer(2, 2, |_| 3, |_, _| None),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.coins(), 3);
        assert_eq!(run.offers(), &[Some(target); 3]);
        assert_eq!(run.unit(survivor).stars, 1);
        run.set_coins(4);
        let promoted = run.buy_shop_offer(2, 2, |_| 3, |_, _| None).unwrap();
        assert_eq!(
            run.unit(promoted),
            &Unit {
                character: target,
                stars: 2,
                max_stars: 3
            }
        );
        assert_eq!(run.field(), &[Some(promoted)]);
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers()[2], None);
        assert_eq!(run.offers().iter().flatten().count(), 1);
    }

    #[test]
    fn full_bench_buys_one_and_merges_equipment_across_advanced_items() {
        use crate::{Equipment, EquipmentLocation};
        let mut run = crate::tests::state();
        let character = CharacterId(7);
        let copy = Unit {
            character,
            stars: 1,
            max_stars: 3,
        };
        let bench = run.insert_unit(copy);
        let field = run.insert_unit(copy);
        let filler = run.insert_unit(Unit {
            character,
            stars: 2,
            max_stars: 3,
        });
        run.set_position(Position::Field(0), Some(field));
        run.set_position(Position::Bench(0), Some(bench));
        run.set_position(Position::Bench(1), Some(filler));
        // 装备的插入顺序故意与位置顺序相反。
        for (instance_id, definition_id, unit, slot) in [
            (6, 60, bench, 2),
            (5, 50, bench, 1),
            (4, 2, bench, 0),
            (3, 30, field, 2),
            (2, 20, field, 1),
            (1, 1, field, 0),
        ] {
            run.add_equipment(Equipment {
                instance_id,
                definition_id,
                location: EquipmentLocation::Equipped { unit, slot },
            });
        }
        run.set_offer(0, Some(character));
        run.set_offer(2, Some(character));
        run.set_coins(3);
        let keep = run
            .buy_shop_offer(2, 3, |_| 3, |a, b| ((a, b) == (1, 2)).then_some(12))
            .unwrap();
        assert_eq!(keep, field);
        assert_eq!(run.unit(keep).stars, 2);
        assert_eq!(run.field(), &[Some(field)]);
        assert_eq!(run.bench(), &[None, Some(filler)]);
        assert_eq!(run.coins(), 0);
        assert_eq!(run.offers(), &[Some(character), None, None]);
        let gear = run.equipment();
        assert_eq!(gear.len(), 5);
        for (id, definition, location) in [
            (
                1,
                12,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 0,
                },
            ),
            (
                2,
                20,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 1,
                },
            ),
            (
                3,
                30,
                EquipmentLocation::Equipped {
                    unit: field,
                    slot: 2,
                },
            ),
            (5, 50, EquipmentLocation::Bag),
            (6, 60, EquipmentLocation::Bag),
        ] {
            let item = gear.iter().find(|e| e.instance_id == id).unwrap();
            assert_eq!((item.definition_id, item.location), (definition, location));
        }
    }

    #[test]
    fn bench_only_purchase_uses_leftmost_result_and_minimum_cards() {
        let character = CharacterId(3);
        let unit = Unit {
            character,
            stars: 1,
            max_stars: 3,
        };
        for full in [false, true] {
            let mut run = RunState::empty(crate::Layout {
                offers: 2,
                field: 0,
                bench: 3,
                crystal_kinds: 0,
            });
            let right = run.insert_unit(unit);
            let middle = run.insert_unit(unit);
            run.set_position(Position::Bench(2), Some(right));
            run.set_position(Position::Bench(1), Some(middle));
            if full {
                let other = run.insert_unit(Unit {
                    character: CharacterId(9),
                    stars: 1,
                    max_stars: 3,
                });
                run.set_position(Position::Bench(0), Some(other));
            }
            run.set_offer(0, Some(character));
            run.set_offer(1, Some(character));
            run.set_coins(1);
            let keep = run.buy_shop_offer(1, 1, |_| 3, |_, _| None).unwrap();
            assert_eq!(run.bench()[usize::from(full)], Some(keep));
            assert_eq!(run.unit(keep).stars, 2);
            assert_eq!(
                run.units()
                    .filter(|(_, u)| u.character == character)
                    .count(),
                1
            );
            assert_eq!(run.offers(), &[Some(character), None]);
        }
    }

    #[test]
    fn purchase_chains_to_three_stars_with_equipment_in_position_order() {
        use crate::{Equipment, EquipmentLocation, Layout};
        // 有空格买一张、满席买一张、满席补买两张均走同一段二星升三星逻辑。
        for (bench_size, singles, cost) in [(3, 2, 1), (2, 2, 1), (1, 1, 2)] {
            let mut run = RunState::empty(Layout {
                offers: 3,
                field: 2,
                bench: bench_size,
                crystal_kinds: 0,
            });
            let character = CharacterId(5);
            let double = Unit {
                character,
                stars: 2,
                max_stars: 3,
            };
            let front = run.insert_unit(double);
            let back = run.insert_unit(double);
            run.set_position(Position::Field(0), Some(front));
            run.set_position(Position::Field(1), Some(back));
            for (id, unit, definition) in [(1, front, 10), (2, back, 90)] {
                run.add_equipment(Equipment {
                    instance_id: id,
                    definition_id: definition,
                    location: EquipmentLocation::Equipped { unit, slot: 0 },
                });
            }
            for slot in 0..singles {
                let id = run.insert_unit(Unit {
                    character,
                    stars: 1,
                    max_stars: 3,
                });
                run.set_position(Position::Bench(slot), Some(id));
                if slot == singles - 1 {
                    run.add_equipment(Equipment {
                        instance_id: 3,
                        definition_id: 20,
                        location: EquipmentLocation::Equipped { unit: id, slot: 0 },
                    });
                }
            }
            for index in 0..3 {
                run.set_offer(index, Some(character));
            }
            run.set_coins(5);
            let result = run
                .buy_shop_offer(2, 1, |_| 3, |a, b| ((a, b) == (10, 20)).then_some(30))
                .unwrap();
            assert_eq!(result, front);
            assert_eq!(run.unit(result).stars, 3);
            assert_eq!(run.units().count(), 1);
            assert_eq!(run.field(), &[Some(front), None]);
            assert!(run.bench().iter().all(Option::is_none));
            assert_eq!(run.coins(), 5 - cost);
            assert_eq!(run.offers().iter().flatten().count(), 3 - cost as usize);
            assert_eq!(
                run.equipment(),
                &[
                    Equipment {
                        instance_id: 1,
                        definition_id: 30,
                        location: EquipmentLocation::Equipped {
                            unit: front,
                            slot: 0
                        }
                    },
                    Equipment {
                        instance_id: 2,
                        definition_id: 90,
                        location: EquipmentLocation::Equipped {
                            unit: front,
                            slot: 1
                        }
                    },
                ]
            );
        }
    }

    #[test]
    fn character_data_controls_the_last_promotion() {
        for cap in [3, 4] {
            let character = CharacterId(21);
            let mut run = RunState::empty(crate::Layout {
                offers: 1,
                field: 6,
                bench: 1,
                crystal_kinds: 0,
            });
            for (slot, stars) in [3, 3, 2, 2, 1, 1].into_iter().enumerate() {
                let id = run.insert_unit(Unit {
                    character,
                    stars,
                    max_stars: cap,
                });
                run.set_position(Position::Field(slot), Some(id));
            }
            run.set_offer(0, Some(character));
            let id = run
                .buy_shop_offer(
                    0,
                    0,
                    |offered| {
                        assert_eq!(offered, character);
                        cap
                    },
                    |_, _| None,
                )
                .unwrap();
            assert_eq!((run.unit(id).stars, run.unit(id).max_stars), (cap, cap));
            assert_eq!(run.units().count(), if cap == 4 { 1 } else { 3 });
        }
    }

    #[test]
    fn purchase_copies_the_provided_cap_into_a_new_instance() {
        let mut run = crate::tests::state();
        run.set_offer(1, Some(CharacterId(55)));
        let id = run.buy_shop_offer(1, 0, |_| 4, |_, _| None).unwrap();
        assert_eq!((run.unit(id).stars, run.unit(id).max_stars), (1, 4));
    }
}
