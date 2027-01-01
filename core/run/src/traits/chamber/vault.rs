//! 千星城宝库 1001。四格在打开和重抽时确定，领取时按原顺序结算。
use crate::{
    RunState, companion::TreasuryId, effect::Draw, items::EquipmentBoxKind, reward::ResolvedReward,
    sampling::weighted_index,
};

/// 一格可见的完整奖励。重复格逐件发放。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum VaultReward {
    Coins(u32),
    Refreshes(u32),
    Equipment(u32),
    Boxes(EquipmentBoxKind, u8),
}

impl VaultReward {
    pub(super) fn grant(self, run: &mut RunState) {
        match self {
            Self::Coins(n) => run.economy.credit(n),
            Self::Refreshes(n) => run.economy.grant_free_refreshes(n),
            Self::Equipment(id) => run.grant_equipment(id),
            Self::Boxes(kind, n) => run.grant_copies(ResolvedReward::Box(kind), n),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct ChamberVault {
    pub id: TreasuryId,
    pub offers: [VaultReward; 4],
}

impl ChamberVault {
    pub(super) fn draw(draw: Draw<'_>) -> Self {
        use VaultReward::*;
        // 15 条录像、21 屏的第 1 格计数。其余三格沿用本地图鉴的权重假设。
        const FIRST: [VaultReward; 5] = [
            Coins(30),
            Refreshes(15),
            Boxes(EquipmentBoxKind::Privilege, 1),
            Equipment(350701),
            Boxes(EquipmentBoxKind::StarEmblem, 2),
        ];
        const WEIGHTS: [usize; 5] = [6, 6, 4, 3, 2];
        const BASIC: [u32; 7] = [350201, 350202, 350203, 350205, 350206, 350207, 350208];
        let main = FIRST[weighted_index(&WEIGHTS, draw(WEIGHTS.iter().sum()))];
        let mut counts = [0; 3];
        for _ in 0..3 {
            let weights = [
                if counts[0] < 2 { 2usize } else { 0 },
                if counts[1] == 0 { 3 } else { 0 },
                3,
            ];
            let i = weighted_index(&weights, draw(weights.iter().sum()));
            counts[i] += 1;
        }
        // 录像中相同资源紧邻，按金币、刷新、装备显示。允许两格同种装备。
        let offers = std::array::from_fn(|i| {
            if i == 0 {
                main
            } else if i <= counts[0] {
                Coins(8)
            } else if i <= counts[0] + counts[1] {
                Refreshes(4)
            } else {
                Equipment(BASIC[draw(BASIC.len())])
            }
        });
        Self {
            id: TreasuryId(1001),
            offers,
        }
    }
}

#[cfg(test)]
mod tests;
