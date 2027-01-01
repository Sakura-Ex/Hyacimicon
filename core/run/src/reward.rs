//! 具体奖励在入账之前确定。数量、随机抽取次数和遭遇倍率分别在各自的来源计算。
//! 入账接口没有随机源，重复发放保留原内容，每份物品和子矿独立签发实例号。
use crate::{
    CharacterId, RunState, Unit,
    items::{Consumable, CrystalDrop, CrystalId},
    route::NodeKind,
};

/// 已确定的一项奖励。晶矿和补给可以共用同一组资源与替换规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ResolvedReward<C = CrystalDrop, R = CharacterId> {
    Crystal(C),
    Coins(u32),
    /// 开矿后增加的普通商店免费手刷次数。
    ShopRefreshes(u32),
    /// 开矿后入账的光环重选与免费刷新次数。
    SpotlightCredits {
        changes: u8,
        refreshes: u8,
    },
    Character(R),
    Equipment(u32),
    Item(Consumable),
    Box(crate::items::EquipmentBoxKind),
}

/// 实际到账内容，包含替换后的装备、道具或金币。子矿只返回本局编号。
pub type RewardReceipt = ResolvedReward<CrystalId>;

/// 独立乘区的累计值。无修正时保留原件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RewardMultiplier(u8);
impl Default for RewardMultiplier {
    fn default() -> Self {
        Self(1)
    }
}
impl RewardMultiplier {
    pub(crate) fn times(self, factor: u8) -> Self {
        Self(self.0.saturating_mul(factor.max(1)))
    }
}

impl RunState {
    /// 以本次结算前的持有和上场情况确定倍数，后续出售不改变本次奖励。
    pub(crate) fn battle_drop_multiplier(&self, kind: NodeKind) -> RewardMultiplier {
        if kind == NodeKind::Encounter {
            self.effects
                .node()
                .encounter_rewards
                .times(self.spotlight_encounter_multiplier())
        } else {
            RewardMultiplier::default()
        }
    }

    pub(crate) fn grant_battle_drops(
        &mut self,
        drops: &mut Vec<CrystalDrop>,
        multiplier: RewardMultiplier,
    ) {
        for drop in drops.drain(..) {
            self.grant_copies(ResolvedReward::Crystal(drop), multiplier.0);
        }
    }

    /// 按输入顺序逐件发放，角色合成和装备替换会影响后面的奖励。
    pub(crate) fn grant_bundle(&mut self, contents: Box<[ResolvedReward]>) -> Box<[RewardReceipt]> {
        contents
            .into_vec()
            .into_iter()
            .map(|reward| self.grant_resolved(reward))
            .collect()
    }

    /// 每份走相同的入账流程。只有多份时复制已有内容。
    pub(crate) fn grant_copies(&mut self, reward: ResolvedReward, count: u8) {
        if count == 0 {
            return;
        }
        for _ in 1..count {
            self.grant_resolved(reward.clone());
        }
        self.grant_resolved(reward);
    }

    pub(crate) fn grant_resolved(&mut self, reward: ResolvedReward) -> RewardReceipt {
        match reward {
            ResolvedReward::Crystal(drop) => {
                RewardReceipt::Crystal(self.add_crystal(drop.quality, drop.contents))
            }
            ResolvedReward::Coins(amount) => {
                self.economy.credit(amount);
                RewardReceipt::Coins(amount)
            }
            ResolvedReward::ShopRefreshes(count) => {
                self.economy.grant_free_refreshes(count);
                RewardReceipt::ShopRefreshes(count)
            }
            ResolvedReward::SpotlightCredits { changes, refreshes } => {
                self.spotlights.grant_credits(changes, refreshes);
                RewardReceipt::SpotlightCredits { changes, refreshes }
            }
            ResolvedReward::Character(character) => {
                self.grant_reward_unit(Unit {
                    character,
                    stars: 1,
                });
                RewardReceipt::Character(character)
            }
            ResolvedReward::Equipment(id) => self.receive_equipment(id),
            ResolvedReward::Box(kind) => {
                self.grant_reward_box(kind);
                RewardReceipt::Box(kind)
            }
            ResolvedReward::Item(item) => self.receive_consumable(item),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        effect::Reward,
        items::{EquipmentCatalog, EquipmentKind, ReforgePool},
    };

    #[test]
    fn draw_once_for_copies_and_once_per_random_item() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new(
                [],
                ReforgePool::new(vec![1, 2, 3], vec![], vec![], vec![], [10, 11]),
                Default::default(),
            )
            .into(),
        );
        let copies = |count| Reward::EquipmentCopies {
            pool: &[1, 2, 3],
            count,
        };
        run.grant_effect_reward(copies(0), &mut |_| panic!("no draw for zero copies"));
        let mut choices = [2, 0, 1, 2].into_iter();
        let mut draw = |n| {
            assert_eq!(n, 3);
            choices.next().unwrap()
        };
        run.grant_effect_reward(copies(3), &mut draw);
        run.grant_effect_reward(Reward::Random(EquipmentKind::Basic, 3), &mut draw);
        assert!(choices.next().is_none());
        assert!(
            run.items
                .equipment()
                .iter()
                .map(|item| item.definition_id)
                .eq([3, 3, 3, 1, 2, 3])
        );
        for (i, item) in run.items.equipment().iter().enumerate() {
            assert!(
                run.items.equipment()[..i]
                    .iter()
                    .all(|other| other.instance_id != item.instance_id)
            );
        }
    }

    #[test]
    fn receipts_reflect_replacement_by_earlier_items_in_the_same_bundle() {
        let mut run = crate::tests::state();
        let coins = run.economy.coins();
        let precise = Consumable::PrecisionWrench;
        let ordinary = Consumable::RemovalWrench;
        let actual = run.grant_bundle(Box::new([
            ResolvedReward::Item(ordinary),
            ResolvedReward::Item(precise),
            ResolvedReward::Item(ordinary),
        ]));
        assert_eq!(
            &*actual,
            &[
                RewardReceipt::Item(ordinary),
                RewardReceipt::Item(precise),
                RewardReceipt::Coins(1)
            ]
        );
        run.grant_copies(ResolvedReward::Item(ordinary), 3);
        assert_eq!(run.economy.coins(), coins + 4);
        assert_eq!(run.items.removal_wrench_uses(), 1);
    }
}
