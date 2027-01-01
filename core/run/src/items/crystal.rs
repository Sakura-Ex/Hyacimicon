#[cfg(test)]
use crate::items::Consumable;
pub use crate::reward::{ResolvedReward as CrystalReward, RewardReceipt as GrantedCrystalReward};
use crate::{RunState, board::CharacterCatalog, items::EquipmentCatalog};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum CrystalQuality {
    White,
    Blue,
    Gold,
    Rainbow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrystalId(u32);

#[cfg(feature = "diagnostics")]
impl CrystalId {
    pub(crate) fn number(self) -> u32 {
        self.0
    }
}

impl CrystalReward {
    // 外部提供的整包奖励在入账前校验，子矿复用同一份角色和装备目录。
    pub(crate) fn valid_contents(
        contents: &[CrystalReward],
        characters: &CharacterCatalog,
        equipment: &EquipmentCatalog,
    ) -> bool {
        !contents.is_empty()
            && contents.iter().all(|reward| match reward {
                CrystalReward::Character(id) => id.index() < characters.tier_range(4).end,
                // 财富宝钻独立于重铸池，命运礼物可以直接发放。
                CrystalReward::Equipment(id) => {
                    *id == super::WEALTH_DIAMOND || equipment.kind(*id).is_some()
                }
                CrystalReward::Box(crate::items::EquipmentBoxKind::Hiring(cost)) => {
                    (1..=5).contains(cost)
                        && characters.tier_range(usize::from(*cost - 1)).len() >= 4
                }
                CrystalReward::Box(kind) => equipment.can_offer_box(*kind),
                CrystalReward::Coins(amount) | CrystalReward::ShopRefreshes(amount) => *amount > 0,
                CrystalReward::SpotlightCredits { changes, refreshes } => {
                    *changes > 0 || *refreshes > 0
                }
                CrystalReward::Item(_) => true,
                CrystalReward::Crystal(drop) => {
                    Self::valid_contents(&drop.contents, characters, equipment)
                }
            })
    }
}
impl CrystalDrop {
    pub(crate) fn valid_for(&self, run: &RunState) -> bool {
        CrystalReward::valid_contents(&self.contents, &run.catalog, &run.items.catalog)
    }
}

/// 节点或母矿掉落的一枚晶矿，发放时取得本局编号。
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct CrystalDrop<R = crate::CharacterId> {
    pub quality: CrystalQuality,
    pub contents: Box<[CrystalReward<Self, R>]>,
}

#[derive(Clone, Debug)]
struct Crystal {
    id: CrystalId,
    quality: CrystalQuality,
    contents: Box<[CrystalReward]>,
}

/// 策略指定的掉落。彩虹矿另带配置表中的晶矿编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvestmentCrystal {
    pub quality: CrystalQuality,
    pub orb_id: Option<u32>,
}
#[derive(Clone, Debug, Default)]
pub struct Crystals {
    requests: VecDeque<InvestmentCrystal>,
    mining: VecDeque<CrystalQuality>,
    pub(crate) pending_loot: u32,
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

    pub(crate) fn request(&mut self, quality: CrystalQuality, orb_id: Option<u32>) {
        self.requests
            .push_back(InvestmentCrystal { quality, orb_id });
    }

    /// 查看下一枚已确定品质、等待补充内容的投资晶矿。
    pub fn next_investment(&self) -> Option<InvestmentCrystal> {
        self.requests.front().copied()
    }

    /// 已开启、尚待判定黄晶矿工额外产出的母矿品质。
    pub fn pending_mining(&self) -> impl ExactSizeIterator<Item = CrystalQuality> + '_ {
        self.mining.iter().copied()
    }

    /// 已命中投资策略掉落、等待提供品质和内容的晶矿数。
    pub fn pending_loot(&self) -> u32 {
        self.pending_loot
    }

    /// 按获得顺序列出尚未开启的晶矿。
    pub fn pending(&self) -> impl ExactSizeIterator<Item = (CrystalId, CrystalQuality)> + '_ {
        self.pending.iter().map(|c| (c.id, c.quality))
    }
}

impl RunState {
    /// 按获得顺序补充掉落内容。品质不符、内容为空或目录校验失败时保留原请求。
    pub fn resolve_investment_crystal(&mut self, drop: CrystalDrop) -> Option<CrystalId> {
        if self.crystals.next_investment()?.quality != drop.quality || !drop.valid_for(self) {
            return None;
        }
        self.crystals.requests.pop_front();
        Some(self.add_crystal(drop.quality, drop.contents))
    }

    /// 结算最早一次开矿。由调用方提供稀有棱彩命中结果，其余按配置抽取低一档晶矿。
    /// 命中时将结果追加到 [crate::items::Crystals::next_investment] 对应的队列。
    pub fn resolve_mining(
        &mut self,
        rare: bool,
        mut below: impl FnMut(usize) -> usize,
    ) -> Option<CrystalQuality> {
        use CrystalQuality::*;
        let source = self.crystals.mining.pop_front()?;
        let quality = if rare {
            Rainbow
        } else {
            let lower = match source {
                Rainbow => Gold,
                Gold => Blue,
                Blue => White,
                White => return None,
            };
            if below(100) >= usize::from(self.effects.node().mining) {
                return None;
            }
            lower
        };
        self.crystals.request(quality, None);
        Some(quality)
    }

    /// 将一次已命中的掉落转为可开晶矿。表内白、蓝、金分别对应 21006、21007、21008。
    /// 品质或内容无效时保留待发数量。
    pub fn resolve_loot(&mut self, drop: CrystalDrop) -> Option<CrystalId> {
        if self.crystals.pending_loot == 0
            || drop.quality == CrystalQuality::Rainbow
            || !drop.valid_for(self)
        {
            return None;
        }
        self.crystals.pending_loot = self.crystals.pending_loot.saturating_sub(1);
        Some(self.add_crystal(drop.quality, drop.contents))
    }
    /// 保存一枚已提供内容的晶矿，奖励在成功开启时入账。
    pub fn add_crystal(
        &mut self,
        quality: CrystalQuality,
        contents: impl Into<Box<[CrystalReward]>>,
    ) -> CrystalId {
        self.crystals.grant(quality, contents.into())
    }

    pub(crate) fn openable_crystal_index(&self, id: CrystalId) -> Option<usize> {
        self.board.bench().contains(&None).then_some(())?;
        self.crystals
            .pending
            .iter()
            .position(|crystal| crystal.id == id)
    }

    /// 备战席有空位时发放整枚矿。满席或编号无效时返回 None。
    /// 持有黄晶矿工时，成功开启会登记一次 [crate::items::Crystals::pending_mining]，由 [Self::resolve_mining] 处理。
    pub fn open_crystal(&mut self, id: CrystalId) -> Option<Box<[GrantedCrystalReward]>> {
        let index = self.openable_crystal_index(id)?;
        let crystal = self.crystals.pending.remove(index);
        if self.effects.node().mining > 0 {
            self.crystals.mining.push_back(crystal.quality);
        }
        Some(self.grant_bundle(crystal.contents))
    }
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
            run.crystals.pending().collect::<Vec<_>>(),
            [(waiting, White), (first, Blue), (second, Blue)]
        );
        assert!(run.open_crystal(first).is_none());
        assert_eq!(run.economy.coins(), 0);
        let sale = run.sell_unit(filler);
        assert!(run.open_crystal(parent).is_none());
        run.open_crystal(second).unwrap();
        assert_eq!(run.economy.coins(), sale + 2);
        let receipt = run.open_crystal(first).unwrap();
        let [
            GrantedCrystalReward::Coins(7),
            GrantedCrystalReward::Crystal(grandchild),
        ] = *receipt
        else {
            panic!("expected grandchild")
        };
        assert_eq!(run.economy.coins(), sale + 9);
        assert_eq!(
            run.crystals.pending().collect::<Vec<_>>(),
            [(waiting, White), (grandchild, Gold)]
        );
        assert!(run.items.equipment().is_empty());
        run.open_crystal(grandchild).unwrap();
        assert_eq!(run.items.equipment()[0].definition_id, 42);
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
        assert_eq!(run.crystals.pending().len(), 1);
        assert_eq!(run.economy.coins(), 0);
        let price = run.sell_unit(units[0]);
        assert!(run.open_crystal(crystal).is_some());
        assert_eq!(run.economy.coins(), price + 3);
        assert!(run.open_crystal(crystal).is_none());
        assert_eq!(run.economy.coins(), price + 3);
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
            crate::shop::CardPool::new(catalog),
        );
        let crystal = run.add_crystal(
            CrystalQuality::Gold,
            [a, b, a, a].map(CrystalReward::Character),
        );
        let pool = run.card_pool().unwrap();
        let before = [a, b].map(|id| pool.remaining(id));
        assert!(run.open_crystal(crystal).is_some());
        let kept = run.unit(run.board.bench()[0].unwrap().unit().unwrap());
        assert_eq!((kept.character, kept.stars), (a, 2));
        let overflow: Vec<_> = run
            .board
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
            run.items
                .consumables()
                .iter()
                .map(|item| item.kind)
                .eq([Consumable::Other(4)])
        );
        assert_eq!(run.items.equipment().len(), 2);
        assert_ne!(
            run.items.equipment()[0].instance_id,
            run.items.equipment()[1].instance_id
        );
        let third = run.add_crystal(CrystalQuality::Gold, []);
        assert_eq!(run.open_crystal(second), None);
        assert_eq!(
            run.crystals.pending().collect::<Vec<_>>(),
            [(first, CrystalQuality::Blue), (third, CrystalQuality::Gold)]
        );
        assert_eq!(run.economy.coins(), 10);
        assert_eq!(
            run.open_crystal(first).as_deref(),
            Some([CrystalReward::Coins(3)].as_slice())
        );
        assert_eq!(run.economy.coins(), 13);
        assert!(
            run.items
                .consumables()
                .iter()
                .map(|item| item.kind)
                .eq([Consumable::Other(4)])
        );
        assert_eq!(
            branch.open_crystal(second).as_deref(),
            Some(rewards().as_slice())
        );
    }
}
