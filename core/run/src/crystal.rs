use crate::{CharacterId, RunState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrystalQuality {
    White,
    Blue,
    Gold,
    Rainbow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrystalId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrystalReward {
    Coins(u32),
    Character(CharacterId),
    Equipment(u32),
    Item(u32),
}

#[derive(Clone, Debug)]
struct Crystal {
    id: CrystalId,
    quality: CrystalQuality,
    contents: Box<[CrystalReward]>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Crystals {
    last_id: u32,
    pending: Vec<Crystal>,
}

impl RunState {
    /// 保存一枚已提供内容的晶矿，奖励在开启时移交给调用方。
    pub fn add_crystal(
        &mut self,
        quality: CrystalQuality,
        contents: impl Into<Box<[CrystalReward]>>,
    ) -> CrystalId {
        let crystals = &mut self.crystals;
        crystals.last_id = crystals
            .last_id
            .checked_add(1)
            .expect("crystal IDs exhausted");
        let id = CrystalId(crystals.last_id);
        crystals.pending.push(Crystal {
            id,
            quality,
            contents: contents.into(),
        });
        id
    }

    /// 按获得顺序列出尚未开启的晶矿。
    pub fn pending_crystals(
        &self,
    ) -> impl ExactSizeIterator<Item = (CrystalId, CrystalQuality)> + '_ {
        self.crystals.pending.iter().map(|c| (c.id, c.quality))
    }

    /// 移出指定晶矿并返回其中的全部奖励。已开启的编号返回 None。
    pub fn open_crystal(&mut self, id: CrystalId) -> Option<Box<[CrystalReward]>> {
        let pending = &mut self.crystals.pending;
        let index = pending.iter().position(|crystal| crystal.id == id)?;
        Some(pending.remove(index).contents)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crystals_can_wait_and_be_opened_individually() {
        let mut run = crate::tests::state();
        let first = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Coins(3)]);
        let rewards = [
            CrystalReward::Equipment(9),
            CrystalReward::Equipment(9),
            CrystalReward::Character(crate::tests::character(0)),
            CrystalReward::Item(4),
        ];
        let second = run.add_crystal(CrystalQuality::Blue, rewards);
        run.set_coins(10);
        let mut branch = run.clone();
        assert_eq!(
            run.open_crystal(second).as_deref(),
            Some(rewards.as_slice())
        );
        let third = run.add_crystal(CrystalQuality::Gold, []);
        assert_eq!(run.open_crystal(second), None);
        assert_eq!(
            run.pending_crystals().collect::<Vec<_>>(),
            [(first, CrystalQuality::Blue), (third, CrystalQuality::Gold)]
        );
        assert_eq!(run.coins(), 10);
        assert_eq!(
            run.open_crystal(first).as_deref(),
            Some([CrystalReward::Coins(3)].as_slice())
        );
        assert_eq!(
            branch.open_crystal(second).as_deref(),
            Some(rewards.as_slice())
        );
    }
}
