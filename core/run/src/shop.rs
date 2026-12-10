use crate::{CharacterId, Position, RunState, Unit, UnitId};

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
            level: 0,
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
        recipe: impl Fn(u32, u32) -> Option<u32>,
    ) -> Result<UnitId, PurchaseError> {
        let character = self.shop.offers[index].ok_or(PurchaseError::EmptyOffer)?;
        let mut balance = self
            .coins
            .checked_sub(price)
            .ok_or(PurchaseError::InsufficientCoins)?;
        let empty = self.bench().iter().position(Option::is_none);
        let mut matches = self
            .field()
            .iter()
            .enumerate()
            .map(|(i, id)| (Position::Field(i), id))
            .chain(
                self.bench()
                    .iter()
                    .enumerate()
                    .map(|(i, id)| (Position::Bench(i), id)),
            )
            .filter_map(|(pos, slot)| {
                let id = (*slot)?;
                let unit = self.unit(id);
                (unit.character == character && unit.stars == 1).then_some((pos, id))
            });
        let first = matches.next();
        let second = matches.next();
        if let Some(slot) = empty {
            let bought = self.insert_unit(Unit {
                character,
                stars: 1,
            });
            self.set_position(Position::Bench(slot), Some(bought));
            self.coins = balance;
            self.shop.offers[index] = None;
            let (Some(first), Some(second)) = (first, second) else {
                return Ok(bought);
            };
            // 新买的一星进入备战席后，三个位置共同决定保留实例。
            let mut copies = [first, second, (Position::Bench(slot), bought)];
            copies.sort_unstable_by_key(|(position, _)| *position);
            let [(_, keep), (pos_b, b), (pos_c, c)] = copies;
            self.merge_equipment(keep, &[b, c], &recipe);
            for (pos, id) in [(pos_b, b), (pos_c, c)] {
                self.set_position(pos, None);
                self.remove_unit(id);
            }
            self.unit_mut(keep).stars = 2;
            return Ok(keep);
        }

        // 满席的商店材料直接参与升星，没有临时站位或实例。
        let (_, keep) = first.ok_or(PurchaseError::BenchFull)?;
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
        Ok(keep)
    }

    pub fn shop_level(&self) -> u8 {
        self.shop.level
    }
    pub fn shop_experience(&self) -> u32 {
        self.shop.experience
    }
    pub fn set_shop_progress(&mut self, level: u8, experience: u32) {
        self.shop.level = level;
        self.shop.experience = experience;
    }
    pub fn offers(&self) -> &[Option<CharacterId>] {
        &self.shop.offers
    }
    pub fn set_offer(&mut self, index: usize, offer: Option<CharacterId>) {
        self.shop.offers[index] = offer;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinary_purchase_is_atomic() {
        let mut run = crate::tests::state();
        let held = Unit {
            character: CharacterId(2),
            stars: 1,
        };
        let first = run.insert_unit(held);
        run.set_position(Position::Bench(0), Some(first));
        let card = CharacterId(7);
        run.set_offer(0, Some(held.character));
        run.set_offer(1, Some(card));
        run.set_coins(2);

        assert_eq!(
            run.buy_shop_offer(1, 3, |_, _| None),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.coins(), 2);
        assert_eq!(run.offers(), &[Some(held.character), Some(card), None]);
        assert_eq!(run.bench(), &[Some(first), None]);
        assert_eq!(run.unit_slots(), &[Some(held)]);

        let bought = run.buy_shop_offer(1, 2, |_, _| None).unwrap();
        assert_eq!(
            run.unit(bought),
            &Unit {
                character: card,
                stars: 1
            }
        );
        assert_eq!(
            run.buy_shop_offer(1, 2, |_, _| None),
            Err(PurchaseError::EmptyOffer)
        );
        assert_eq!(
            run.buy_shop_offer(0, 0, |_, _| None),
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
                    stars: 1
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
        });
        run.set_position(Position::Field(0), Some(survivor));
        for slot in 0..2 {
            let filler = run.insert_unit(Unit {
                character: CharacterId(4),
                stars: 1,
            });
            run.set_position(Position::Bench(slot), Some(filler));
        }
        for index in 0..3 {
            run.set_offer(index, Some(target));
        }
        run.set_coins(3);
        assert_eq!(
            run.buy_shop_offer(2, 2, |_, _| None),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.coins(), 3);
        assert_eq!(run.offers(), &[Some(target); 3]);
        assert_eq!(run.unit(survivor).stars, 1);
        run.set_coins(4);
        let promoted = run.buy_shop_offer(2, 2, |_, _| None).unwrap();
        assert_eq!(
            run.unit(promoted),
            &Unit {
                character: target,
                stars: 2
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
        };
        let bench = run.insert_unit(copy);
        let field = run.insert_unit(copy);
        let filler = run.insert_unit(Unit {
            character,
            stars: 2,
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
            .buy_shop_offer(2, 3, |a, b| ((a, b) == (1, 2)).then_some(12))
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
                });
                run.set_position(Position::Bench(0), Some(other));
            }
            run.set_offer(0, Some(character));
            run.set_offer(1, Some(character));
            run.set_coins(1);
            let keep = run.buy_shop_offer(1, 1, |_, _| None).unwrap();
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
}
