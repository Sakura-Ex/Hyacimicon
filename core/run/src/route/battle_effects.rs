use super::NodeKind;
use crate::{CompletedNode, EquipmentBoxKind, RunState};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BattleEffects {
    pub(crate) champagne_gold: u32,
    pub(crate) reduction: i16,
    risk_increase: i16,
    risk_rewards: u16,
}

impl BattleEffects {
    pub(crate) fn add_risk(&mut self, increase: i16) {
        self.risk_increase += increase;
        self.risk_rewards += 1;
    }
}

impl RunState {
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
