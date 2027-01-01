pub use crate::reward::{ResolvedReward as CrystalReward, RewardReceipt as GrantedCrystalReward};
use crate::{RunState, board::CharacterCatalog, items::EquipmentCatalog};
use std::collections::VecDeque;

/// 晶矿的可见品质，开启前策略据此选择目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum CrystalQuality {
    /// 白色晶矿。
    White,
    /// 蓝色晶矿。
    Blue,
    /// 金色晶矿。
    Gold,
    /// 彩虹晶矿，投资指定时可附带配置编号。
    Rainbow,
}

/// 晶矿入库时由本局签发的编号，开启后失效。子矿入库时另发编号。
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
    /// 本次掉落的晶矿品质。
    pub quality: CrystalQuality,
    /// 开启时依次发放的奖励。嵌套晶矿先入库，内容留待下次开启。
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
    /// 已由投资决定的品质，补交掉落时须匹配。
    pub quality: CrystalQuality,
    /// 投资指定的晶矿配置编号。`None` 表示按品质生成。
    pub orb_id: Option<u32>,
}
/// 记录等待生成的掉落、已签发的未开晶矿和挖矿请求。公开查询保留未开奖励的隐藏状态。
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
mod tests;
