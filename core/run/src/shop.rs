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
    /// 以调用方已确定的价格买入一星角色，放到下标最小的备战空格。
    /// 用于无需升星的普通购买，index 必须是当前货架的有效下标。
    pub fn buy_to_bench(&mut self, index: usize, price: u32) -> Result<UnitId, PurchaseError> {
        let character = self.shop.offers[index].ok_or(PurchaseError::EmptyOffer)?;
        let balance = self
            .coins
            .checked_sub(price)
            .ok_or(PurchaseError::InsufficientCoins)?;
        let slot = self
            .bench()
            .iter()
            .position(Option::is_none)
            .ok_or(PurchaseError::BenchFull)?;

        let id = self.insert_unit(Unit {
            character,
            stars: 1,
        });
        self.set_position(Position::Bench(slot), Some(id));
        self.shop.offers[index] = None;
        self.coins = balance;
        Ok(id)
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
            run.buy_to_bench(1, 3),
            Err(PurchaseError::InsufficientCoins)
        );
        assert_eq!(run.coins(), 2);
        assert_eq!(run.offers(), &[Some(held.character), Some(card), None]);
        assert_eq!(run.bench(), &[Some(first), None]);
        assert_eq!(run.unit_slots(), &[Some(held)]);

        let bought = run.buy_to_bench(1, 2).unwrap();
        assert_eq!(
            run.unit(bought),
            &Unit {
                character: card,
                stars: 1
            }
        );
        assert_eq!(run.buy_to_bench(1, 2), Err(PurchaseError::EmptyOffer));
        assert_eq!(run.buy_to_bench(0, 0), Err(PurchaseError::BenchFull));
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
}
