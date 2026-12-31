//! 战斗扣血、回血和致死保护只预览一次，战果校验后再消费保护次数。
use super::{RunState, Variable};
use crate::{CompletedNode, InvestmentId, NodeSettlement};

#[derive(Clone, Copy, Debug)]
pub(super) struct Protection {
    pub source: super::EffectSource,
    pub hp: u8,
    pub xp: u8,
    pub gold: u8,
    pub uses: Variable,
}

#[derive(Clone, Copy)]
pub(crate) struct CombatHealth {
    pub remaining: u32,
    /// 以扣血前生命为上限，未扣除战后回复和致死保护返还的生命。
    pub lost: u32,
    insurance: bool,
    protection: Option<Protection>,
}

impl CombatHealth {
    pub(crate) fn add_rewards(self, payout: &mut NodeSettlement) {
        if let Some(rule) = self.protection {
            payout.gold.investment_gold =
                payout.gold.investment_gold.saturating_add(rule.gold.into());
            payout.shop_xp = payout.shop_xp.saturating_add(rule.xp.into());
        }
    }

    pub(crate) fn commit(self, run: &mut RunState) -> u32 {
        // 理赔按扣血瞬间判断，战后恢复不撤销奖励。
        let claim = run.record_health_loss(self.lost, run.health.current.saturating_sub(self.lost));
        run.health.current = self.remaining;
        if self.insurance {
            run.insurance_available = false;
        }
        if let Some(rule) = self.protection {
            run.effects.vars.tick(rule.uses);
        }
        claim
    }
}

impl RunState {
    fn protection(&self) -> Option<Protection> {
        self.effects
            .bindings
            .triggers
            .protections
            .iter()
            .copied()
            .find(|rule| self.effects.vars.read(rule.uses) > 0)
    }

    /// 下一次致死伤害会消耗的投资保护。普通保险通过 [Self::insurance_available] 单独查询。
    pub fn defeat_protection(&self) -> Option<InvestmentId> {
        match self.defeat_protection_source()? {
            super::EffectSource::Investment(id) => Some(id),
            _ => None,
        }
    }

    /// 下一次致死保护的规则来源，按登记顺序跳过已经用完的保护。
    pub fn defeat_protection_source(&self) -> Option<super::EffectSource> {
        self.protection().map(|rule| rule.source)
    }

    pub(crate) fn battle_healing(&self, node: CompletedNode) -> u32 {
        let rules = self.effects.node();
        match node {
            CompletedNode::Boss(_) => rules.battle_heal.saturating_add(rules.boss_heal),
            CompletedNode::Battle(_) | CompletedNode::Reward(_) => rules.battle_heal,
            CompletedNode::Supply | CompletedNode::TeaBreak => 0,
        }
    }

    // 4035 每次攻击扣 2 点小队生命。与结算失血同批应用保护，但不乘结算倍率。
    pub(crate) fn preview_combat_health(
        &self,
        loss: u32,
        healing: u32,
        assassin_attacks: u32,
    ) -> CombatHealth {
        let after_loss = i64::from(self.health.current)
            - 2 * i64::from(assassin_attacks)
            - i64::from(loss)
                * i64::from(self.investment_loss_multiplier)
                * i64::from(self.effects.node().loss_factor.max(1));
        let lost = self.health.current - after_loss.max(0) as u32;
        let healing = healing.saturating_add(2 * u32::from(self.long_campaign));
        // 普通保险最后生效。只有本次战斗确实造成了致死扣血，才会消费投资保护。
        if (loss > 0 || assassin_attacks > 0)
            && self.health.current > 0
            && after_loss + i64::from(healing) <= 0
            && let Some(rule) = self.protection()
        {
            return CombatHealth {
                lost,
                remaining: u32::from(rule.hp).min(self.health.maximum),
                insurance: false,
                protection: Some(rule),
            };
        }
        let (remaining, insurance) = crate::final_health(
            after_loss,
            healing,
            self.health.maximum,
            self.insurance_available,
        );
        CombatHealth {
            lost,
            remaining,
            insurance,
            protection: None,
        }
    }
}
