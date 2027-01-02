use super::NodeKind;
use crate::{RunState, route::CompletedNode};
use currency_wars_rules::DamagePercent;

/// 本场前台的最终伤害百分比，按实际场格读取。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrontDamage {
    first: DamagePercent,
    others: DamagePercent,
}

impl FrontDamage {
    /// 按战斗单位的顺序传入各角色的实际场格，覆盖上次尝试的个人伤害倍率。
    pub fn write_for_fields(
        self,
        output: &mut Vec<DamagePercent>,
        fields: impl IntoIterator<Item = usize>,
    ) {
        output.clear();
        if self != Self::default() {
            output.extend(fields.into_iter().map(|index| self.at(index)));
        }
    }

    /// 下标与 [crate::board::Board::field] 一致，跳过空位时仍使用原下标。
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
    pub(super) quality_increase: i16,
    risk_increase: i16,
    risk_rewards: u16,
}

impl BattleEffects {
    pub(crate) fn add_burden(&mut self, gold: u32) {
        for slot in [&mut self.damage.first, &mut self.damage.others] {
            slot.dealt = (u32::from(slot.dealt) * 3 / 2).min(u16::MAX.into()) as u16;
            slot.taken = (u32::from(slot.taken) * 3 / 2).min(u16::MAX.into()) as u16;
        }
        self.damage_gold = self.damage_gold.saturating_add(gold);
    }

    pub(crate) fn add_bounty(&mut self, gold: u32) {
        self.damage.first.dealt = self.damage.first.dealt.saturating_mul(2);
        self.damage.others.dealt /= 2;
        self.damage_gold = self.damage_gold.saturating_add(gold);
    }

    pub(crate) fn add_risk(&mut self, increase: i16) {
        self.risk_increase = self.risk_increase.saturating_add(increase);
        self.risk_rewards = self.risk_rewards.saturating_add(1);
    }

    /// 清除本节点的临时加成。风险奖励保留到下一场正式战斗。
    pub(super) fn settle(&mut self, node: CompletedNode, perfect: bool) -> u16 {
        self.champagne_gold = 0;
        self.damage = FrontDamage::default();
        self.damage_gold = 0;
        self.opening_enemy_loss = 0;
        self.opening_front_shield = 0;
        self.reduction = 0;
        if matches!(node, CompletedNode::Battle(_)) {
            self.risk_increase = 0;
            let rewards = std::mem::take(&mut self.risk_rewards);
            if perfect {
                return rewards;
            }
        }
        0
    }
}

impl RunState {
    /// 返回当前前台各格的造成和承受伤害倍率，含首格修正。开战后以本次签发值为准。
    pub fn front_damage(&self) -> FrontDamage {
        let mut damage = self.battle_effects.damage;
        damage.first.dealt = (u32::from(damage.first.dealt)
            * (100 + u32::from(self.effects.modifiers().slot_damage))
            / 100)
            .min(u16::MAX.into()) as u16;
        damage
    }

    /// 环境、投资、光环和伙伴等对节点的修正。战斗签发时再合入所选遭遇分支。
    pub fn enemy_difficulty_delta(&self, kind: NodeKind) -> i16 {
        let effects = &self.battle_effects;
        let adjustment = match kind {
            NodeKind::Supply => return 0,
            NodeKind::Reward => -effects.reduction,
            NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss => {
                effects.risk_increase - effects.reduction
            }
        };
        let streak = if self.effects.node().streak_difficulty {
            self.win_streak()
        } else {
            0
        };
        (i64::from(adjustment) - i64::from(self.companion.reduction)
            + i64::from(effects.quality_increase)
            + i64::from(self.effects.difficulty_delta(kind))
            + i64::from(streak)
            + i64::from(self.spotlight_difficulty()))
        .clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
    }
}
