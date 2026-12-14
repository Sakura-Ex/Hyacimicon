use super::NodeKind;
use crate::{CompletedNode, EquipmentBoxKind, RunState};
use battle_core::model::DamagePercent;

/// 本场前台的最终伤害百分比，按实际场格读取。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrontDamage {
    first: DamagePercent,
    others: DamagePercent,
}

impl FrontDamage {
    /// 按战斗单位的顺序传入各角色的实际场格，覆盖上次尝试的个人伤害倍率。
    pub fn apply_to(
        self,
        mechanics: &mut battle_core::model::Mechanics,
        fields: impl IntoIterator<Item = usize>,
    ) {
        mechanics.ally_damage_percent.clear();
        if self != Self::default() {
            mechanics
                .ally_damage_percent
                .extend(fields.into_iter().map(|index| self.at(index)));
        }
    }

    /// 下标与 RunState::field 一致，跳过空位时仍使用原下标。
    pub fn at(self, field_index: usize) -> DamagePercent {
        match field_index {
            0 => self.first,
            1..crate::board::FRONT_SLOTS => self.others,
            _ => DamagePercent::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BattleEffects {
    pub(crate) champagne_gold: u32,
    damage: FrontDamage,
    pub(super) damage_gold: u32,
    pub(crate) opening_enemy_loss: u16,
    pub(crate) opening_front_shield: u16,
    pub(crate) reduction: i16,
    risk_increase: i16,
    risk_rewards: u16,
}

impl BattleEffects {
    pub(crate) fn add_burden(&mut self, gold: u32) {
        for slot in [&mut self.damage.first, &mut self.damage.others] {
            slot.dealt = slot.dealt * 3 / 2;
            slot.taken = slot.taken * 3 / 2;
        }
        self.damage_gold += gold;
    }

    pub(crate) fn add_bounty(&mut self, gold: u32) {
        self.damage.first.dealt *= 2;
        self.damage.others.dealt /= 2;
        self.damage_gold += gold;
    }

    pub(crate) fn add_risk(&mut self, increase: i16) {
        self.risk_increase += increase;
        self.risk_rewards += 1;
    }
}

impl RunState {
    pub fn front_damage(&self) -> FrontDamage {
        self.battle_effects.damage
    }

    /// 战斗端将此值加到敌人基础难度上。查询和重试均保留效果。
    pub fn enemy_difficulty_delta(&self, kind: NodeKind) -> i16 {
        let effects = &self.battle_effects;
        match kind {
            NodeKind::Supply => 0,
            NodeKind::Reward => -effects.reduction,
            NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss => {
                effects.risk_increase - effects.reduction
            }
        }
    }

    pub(super) fn settle_battle_effects(&mut self, node: CompletedNode, perfect: bool) {
        let effects = &mut self.battle_effects;
        effects.champagne_gold = 0;
        effects.damage = FrontDamage::default();
        effects.damage_gold = 0;
        effects.opening_enemy_loss = 0;
        effects.opening_front_shield = 0;
        effects.reduction = 0;
        if matches!(node, CompletedNode::Battle(_)) {
            effects.risk_increase = 0;
            let rewards = std::mem::take(&mut effects.risk_rewards);
            if perfect && rewards > 0 {
                self.grant_free_refreshes(3 * u32::from(rewards));
                for _ in 0..rewards {
                    self.grant_reward_box(EquipmentBoxKind::Basic);
                }
            }
        }
    }
}
