use crate::{CharacterId, Consumable, RunState};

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
pub enum CrystalReward<C = CrystalDrop> {
    Crystal(C),
    Coins(u32),
    Character(CharacterId),
    Equipment(u32),
    Item(Consumable),
    Box(crate::EquipmentBoxKind),
}

/// 已发放的奖励。新获得的子矿以本局编号表示，内容留到开启时揭晓。
pub type GrantedCrystalReward = CrystalReward<CrystalId>;

/// 节点或母矿掉落的一枚晶矿，发放时取得本局编号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrystalDrop {
    pub quality: CrystalQuality,
    pub contents: Box<[CrystalReward]>,
}

#[derive(Clone)]
struct Crystal {
    id: CrystalId,
    quality: CrystalQuality,
    contents: Box<[CrystalReward]>,
}

// 晶矿发放时只公开编号和品质，开启后才揭晓内容。
impl std::fmt::Debug for Crystal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Crystal")
            .field("id", &self.id)
            .field("quality", &self.quality)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Crystals {
    last_id: u32,
    pending: Vec<Crystal>,
}

impl Crystals {
    pub(crate) fn grant(
        &mut self,
        quality: CrystalQuality,
        contents: Box<[CrystalReward]>,
    ) -> CrystalId {
        self.last_id = self.last_id.checked_add(1).expect("crystal IDs exhausted");
        let id = CrystalId(self.last_id);
        self.pending.push(Crystal {
            id,
            quality,
            contents,
        });
        id
    }
}

impl RunState {
    /// 保存一枚已提供内容的晶矿，奖励在成功开启时入账。
    pub fn add_crystal(
        &mut self,
        quality: CrystalQuality,
        contents: impl Into<Box<[CrystalReward]>>,
    ) -> CrystalId {
        self.crystals.grant(quality, contents.into())
    }

    /// 按获得顺序列出尚未开启的晶矿。
    pub fn pending_crystals(
        &self,
    ) -> impl ExactSizeIterator<Item = (CrystalId, CrystalQuality)> + '_ {
        self.crystals.pending.iter().map(|c| (c.id, c.quality))
    }

    /// 备战席有空位时发放整枚矿，返回已发奖励。满席、编号无效或金币溢出时返回 None。
    pub fn open_crystal(&mut self, id: CrystalId) -> Option<Box<[GrantedCrystalReward]>> {
        if !self.bench().contains(&None) {
            return None;
        }
        let pending = &self.crystals.pending;
        let index = pending.iter().position(|crystal| crystal.id == id)?;
        let balance = self.checked_reward_balance(self.coins, &pending[index].contents, &[])?;
        let contents = self.crystals.pending.remove(index).contents;
        Some(self.grant_checked_rewards(contents, balance))
    }

    /// 按奖励和同次入场的发放顺序核对角色折现，仅返回直接金币入账后的余额。子矿在开启时核对。
    pub(crate) fn checked_reward_balance(
        &self,
        coins: u32,
        rewards: &[CrystalReward],
        entry_recruits: &[CharacterId],
    ) -> Option<u32> {
        let balance = reward_balance(coins, rewards)?;
        let characters = rewards.iter().filter_map(|reward| match reward {
            CrystalReward::Character(ch) => Some(*ch),
            _ => None,
        });
        self.character_rewards_fit(balance, characters.chain(entry_recruits.iter().copied()))
            .then_some(balance)
    }

    /// 先记直接金币，角色折现随实际发放入账。
    pub(crate) fn grant_checked_rewards(
        &mut self,
        contents: Box<[CrystalReward]>,
        balance: u32,
    ) -> Box<[GrantedCrystalReward]> {
        self.coins = balance;
        contents
            .into_vec()
            .into_iter()
            .map(|reward| match reward {
                CrystalReward::Crystal(drop) => {
                    GrantedCrystalReward::Crystal(self.add_crystal(drop.quality, drop.contents))
                }
                CrystalReward::Coins(amount) => GrantedCrystalReward::Coins(amount),
                CrystalReward::Character(character) => {
                    self.grant_reward_character(character);
                    GrantedCrystalReward::Character(character)
                }
                CrystalReward::Equipment(definition) => {
                    self.add_equipment(definition);
                    GrantedCrystalReward::Equipment(definition)
                }
                CrystalReward::Box(kind) => {
                    self.grant_reward_box(kind);
                    GrantedCrystalReward::Box(kind)
                }
                CrystalReward::Item(item) => {
                    self.grant_consumable(item);
                    GrantedCrystalReward::Item(item)
                }
            })
            .collect()
    }
}

pub(crate) fn reward_balance(coins: u32, rewards: &[CrystalReward]) -> Option<u32> {
    rewards.iter().try_fold(coins, |coins, item| match item {
        CrystalReward::Coins(amount) => coins.checked_add(*amount),
        _ => Some(coins),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_drops_wait_for_separate_clicks_and_obey_bench_capacity() {
        use crate::{Position, Unit};
        use CrystalQuality::{Blue, Gold, White};
        let mut run = crate::tests::state();
        let character = crate::tests::character(0);
        let filler = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Bench(0), Some(filler)).unwrap();
        let waiting = run.add_crystal(White, []);
        let parent = run.add_crystal(
            Gold,
            [
                CrystalReward::Character(character),
                CrystalReward::Crystal(CrystalDrop {
                    quality: Blue,
                    contents: [
                        CrystalReward::Coins(7),
                        CrystalReward::Crystal(CrystalDrop {
                            quality: Gold,
                            contents: [CrystalReward::Equipment(42)].into(),
                        }),
                    ]
                    .into(),
                }),
                CrystalReward::Crystal(CrystalDrop {
                    quality: Blue,
                    contents: [CrystalReward::Coins(2)].into(),
                }),
            ],
        );
        let receipt = run.open_crystal(parent).unwrap();
        let [
            GrantedCrystalReward::Character(_),
            GrantedCrystalReward::Crystal(first),
            GrantedCrystalReward::Crystal(second),
        ] = *receipt
        else {
            panic!("expected two child crystals")
        };
        assert_ne!(first, second);
        assert_eq!(
            run.pending_crystals().collect::<Vec<_>>(),
            [(waiting, White), (first, Blue), (second, Blue)]
        );
        assert!(run.open_crystal(first).is_none());
        assert_eq!(run.coins(), 0);
        let sale = run.sell_unit(filler);
        assert!(run.open_crystal(parent).is_none());
        run.open_crystal(second).unwrap();
        assert_eq!(run.coins(), sale + 2);
        let receipt = run.open_crystal(first).unwrap();
        let [
            GrantedCrystalReward::Coins(7),
            GrantedCrystalReward::Crystal(grandchild),
        ] = *receipt
        else {
            panic!("expected grandchild")
        };
        assert_eq!(run.coins(), sale + 9);
        assert_eq!(
            run.pending_crystals().collect::<Vec<_>>(),
            [(waiting, White), (grandchild, Gold)]
        );
        assert!(run.equipment().is_empty());
        run.open_crystal(grandchild).unwrap();
        assert_eq!(run.equipment()[0].definition_id, 42);
        assert!(run.open_crystal(grandchild).is_none());
    }

    #[test]
    fn full_bench_blocks_even_a_coin_crystal_until_a_slot_is_free() {
        let mut run = crate::tests::state();
        let character = crate::tests::character(0);
        let units = [0, 1].map(|slot| {
            let id = run.insert_unit(crate::Unit {
                character,
                stars: 1,
            });
            run.set_position(crate::Position::Bench(slot), Some(id))
                .unwrap();
            id
        });
        let crystal = run.add_crystal(CrystalQuality::White, [CrystalReward::Coins(3)]);
        assert!(run.open_crystal(crystal).is_none());
        assert_eq!(run.pending_crystals().len(), 1);
        assert_eq!(run.coins(), 0);
        let price = run.sell_unit(units[0]);
        assert!(run.open_crystal(crystal).is_some());
        assert_eq!(run.coins(), price + 3);
        assert!(run.open_crystal(crystal).is_none());
        assert_eq!(run.coins(), price + 3);
    }

    #[test]
    fn one_free_slot_admits_all_rewards_and_promotes_between_grants() {
        let catalog = crate::tests::fixtures();
        let [a, b] = [0, 1].map(|i| catalog.character_id(1, i));
        let mut run = RunState::with_card_pool(
            crate::Layout {
                field: 0,
                bench: 1,
                offers: 0,
            },
            crate::CardPool::new(catalog),
        );
        let crystal = run.add_crystal(
            CrystalQuality::Gold,
            [a, b, a, a].map(CrystalReward::Character),
        );
        let pool = run.card_pool().unwrap();
        let before = [a, b].map(|id| pool.remaining(id));
        assert!(run.open_crystal(crystal).is_some());
        let kept = run.unit(run.bench()[0].unwrap().unit().unwrap());
        assert_eq!((kept.character, kept.stars), (a, 2));
        let overflow: Vec<_> = run
            .overflow()
            .iter()
            .flatten()
            .map(|entry| run.unit(entry.unit().unwrap()).character)
            .collect();
        assert_eq!(overflow, [b]);
        let pool = run.card_pool().unwrap();
        assert_eq!(
            [pool.remaining(a), pool.remaining(b)],
            [before[0] - 3, before[1] - 1]
        );
    }

    #[test]
    fn crystals_can_wait_and_be_opened_individually() {
        let mut run = crate::tests::state();
        let first = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Coins(3)]);
        fn rewards<C>() -> [CrystalReward<C>; 4] {
            [
                CrystalReward::Equipment(9),
                CrystalReward::Equipment(9),
                CrystalReward::Character(crate::tests::character(0)),
                CrystalReward::Item(Consumable::Other(4)),
            ]
        }
        let second = run.add_crystal(CrystalQuality::Blue, rewards());
        run.set_coins(10);
        let mut branch = run.clone();
        assert_eq!(
            run.open_crystal(second).as_deref(),
            Some(rewards().as_slice())
        );
        assert!(
            run.consumables()
                .iter()
                .map(|item| item.kind)
                .eq([Consumable::Other(4)])
        );
        assert_eq!(run.equipment().len(), 2);
        assert_ne!(
            run.equipment()[0].instance_id,
            run.equipment()[1].instance_id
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
        assert_eq!(run.coins(), 13);
        assert!(
            run.consumables()
                .iter()
                .map(|item| item.kind)
                .eq([Consumable::Other(4)])
        );
        assert_eq!(
            branch.open_crystal(second).as_deref(),
            Some(rewards().as_slice())
        );
    }

    #[test]
    fn coin_limit_is_checked_before_any_reward_and_only_for_the_current_crystal() {
        let mut run = crate::tests::state();
        run.set_coins(u32::MAX - 8);
        let mixed = run.add_crystal(
            CrystalQuality::Gold,
            [
                CrystalReward::Equipment(88),
                CrystalReward::Coins(4),
                CrystalReward::Crystal(CrystalDrop {
                    quality: CrystalQuality::Blue,
                    contents: [CrystalReward::Coins(1)].into(),
                }),
                CrystalReward::Coins(5),
            ],
        );
        assert!(run.open_crystal(mixed).is_none());
        assert_eq!(run.coins(), u32::MAX - 8);
        assert!(run.equipment().is_empty());
        assert_eq!(
            run.pending_crystals().collect::<Vec<_>>(),
            [(mixed, CrystalQuality::Gold)]
        );
        run.set_coins(u32::MAX - 9);
        let granted = run.open_crystal(mixed).unwrap();
        assert_eq!(run.coins(), u32::MAX);
        assert_eq!(run.equipment().len(), 1);
        let CrystalReward::Crystal(child) = granted[2] else {
            panic!("missing child crystal")
        };
        assert!(run.open_crystal(child).is_none());
        run.set_coins(0);
        run.open_crystal(child).unwrap();
        assert_eq!(run.coins(), 1);
    }
}
