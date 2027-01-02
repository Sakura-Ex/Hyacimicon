//! 具体奖励在入账之前确定。数量、随机抽取次数和遭遇倍率分别在各自的来源计算。
//! 入账接口没有随机源，重复发放保留原内容，每份物品和子矿独立签发实例号。
//!
//! [`ResolvedReward`] 描述发放前的奖励。[`crate::RunState::open_crystal`] 等入口逐件结算替换，
//! 返回 [`RewardReceipt`]，其中子矿携带新签发的编号。
use crate::{
    CharacterId, RunState, Unit,
    items::{Consumable, CrystalDrop, CrystalId},
    route::NodeKind,
};

/// 已确定的一项奖励。晶矿和补给可以共用同一组资源与替换规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ResolvedReward<C = CrystalDrop, R = CharacterId> {
    /// 一枚晶矿。待发放时携带完整内容，到账回执只保留新签发的实例编号。
    Crystal(C),
    /// 增加的金币数。
    Coins(u32),
    /// 开矿后增加的普通商店免费手刷次数。
    ShopRefreshes(u32),
    /// 开矿后入账的光环重选与免费刷新次数。
    SpotlightCredits {
        /// 可额外重选已持有光环的次数。
        changes: u8,
        /// 可免费刷新光环候选的次数。
        refreshes: u8,
    },
    /// 按角色定义发放一张角色牌，入手时参与合成。
    Character(R),
    /// 按装备定义编号领取，实际到账结果受替换效果影响。
    Equipment(u32),
    /// 按道具种类登记独立实例或叠加使用次数。
    Item(Consumable),
    /// 按指定类别发放一个尚未展开候选的箱子。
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
mod tests;
