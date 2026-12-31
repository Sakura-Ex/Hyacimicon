//! 千星城宝库 1001。四格在打开和重抽时确定，领取时按原顺序结算。
use crate::{
    EquipmentBoxKind, ResolvedReward, RunState, companion::TreasuryId, effect::Draw,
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
    fn grant(self, run: &mut RunState) {
        match self {
            Self::Coins(n) => run.credit(n),
            Self::Refreshes(n) => run.grant_free_refreshes(n),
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

impl RunState {
    pub(crate) fn claim_chamber(&mut self) -> bool {
        let Some(vault) = self.traits.chamber.vault.take() else {
            return false;
        };
        for reward in vault.offers {
            reward.grant(self);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{ChamberVault, VaultReward::*};
    use crate::EquipmentBoxKind::*;

    #[test]
    fn sampled_screen_before_and_after_one_refresh() {
        // BV1B1Wy6XECy 00:48 与 00:54 的实机截图。
        let draw = |rolls: &[usize]| {
            let mut it = rolls.iter().copied();
            let v = ChamberVault::draw(&mut |n| {
                let k = it.next().unwrap();
                assert!(k < n);
                k
            });
            assert_eq!(it.next(), None);
            v.offers
        };
        assert_eq!(
            draw(&[19, 0, 0, 0]),
            [Boxes(StarEmblem, 2), Coins(8), Coins(8), Refreshes(4)]
        );
        assert_eq!(
            draw(&[0, 0, 2, 2, 2]),
            [Coins(30), Coins(8), Refreshes(4), Equipment(350203)]
        );
        assert_eq!(
            draw(&[6, 2, 2, 2, 0, 0]),
            [
                Refreshes(15),
                Refreshes(4),
                Equipment(350201),
                Equipment(350201)
            ]
        );
    }

    #[test]
    fn first_slot_and_side_limits_hold_for_every_draw_path() {
        let mut histogram = [0; 5];
        for i in 0..21 {
            let mut first = Some(i);
            let v = ChamberVault::draw(&mut |_| first.take().unwrap_or(0));
            let idx = match v.offers[0] {
                Coins(30) => 0,
                Refreshes(15) => 1,
                Boxes(Privilege, 1) => 2,
                Equipment(350701) => 3,
                Boxes(StarEmblem, 2) => 4,
                _ => panic!(),
            };
            histogram[idx] += 1;
        }
        assert_eq!(histogram, [6, 6, 4, 3, 2]);
        for i in 0..512 {
            let mut code = i * 8;
            let v = ChamberVault::draw(&mut |n| {
                let v = (code % 8) % n;
                code /= 8;
                v
            });
            let side = &v.offers[1..];
            assert!(side.iter().filter(|&&x| x == Coins(8)).count() <= 2);
            assert!(side.iter().filter(|&&x| x == Refreshes(4)).count() <= 1);
            assert!(side.iter().all(
                |&x| matches!(x, Coins(8)|Refreshes(4)|Equipment(350201..=350203|350205..=350208))
            ));
        }
    }
}
