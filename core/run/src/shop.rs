use crate::{CharacterId, RunState};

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
