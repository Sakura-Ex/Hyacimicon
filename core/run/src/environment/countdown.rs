use super::{Effect, RunState, UnitId};

use crate::{CharacterCatalog, CrystalReward, EquipmentCatalog, route::FinishNodeError};

pub(super) fn valid_rewards(
    contents: &[CrystalReward],
    reserved_coins: u32,
    characters: &CharacterCatalog,
    equipment: &EquipmentCatalog,
) -> bool {
    !contents.is_empty()
        && crate::items::crystal::reward_balance(reserved_coins, contents).is_some()
        && contents.iter().all(|reward| match reward {
            CrystalReward::Character(id) => id.index() < characters.tier_range(4).end,
            CrystalReward::Equipment(id) => equipment.kind(*id).is_some(),
            CrystalReward::Box(kind) => equipment.can_offer_box(*kind),
            CrystalReward::Coins(amount) => *amount > 0,
            CrystalReward::Item(_) => true,
            CrystalReward::Crystal(drop) => valid_rewards(&drop.contents, 0, characters, equipment),
        })
}

pub(crate) struct GiftPayout {
    pub contents: Box<[CrystalReward]>,
    pub balance: u32,
}

impl RunState {
    /// 返回英雄登场的原始持有者及剩余等待节点数，已离局的实例不再限制其他角色。
    pub fn hero_wait(&self) -> Option<(UnitId, u8)> {
        match self.environment.as_ref()?.effect {
            Effect::Hero {
                unit: Some(id),
                remaining,
            } if self.has_unit(id) => Some((id, remaining)),
            _ => None,
        }
    }

    /// 命运礼物的剩余节点数，0 表示已发放。
    pub fn gift_wait(&self) -> Option<u8> {
        match self.environment.as_ref()?.effect {
            Effect::Gift { remaining, .. } => Some(remaining),
            _ => None,
        }
    }

    /// 推进倒计时前核对节点收入和同时到期的奖励，失败时保留当前战斗。
    pub(crate) fn advance_environment_countdown(
        &mut self,
        steps: u8,
        income: u32,
    ) -> Result<Option<GiftPayout>, FinishNodeError> {
        let after_income = self.coins.checked_add(income);
        let gift_balance = match self.environment.as_ref().map(|active| &active.effect) {
            Some(Effect::Gift {
                remaining,
                contents,
            }) if *remaining > 0 && *remaining <= steps => {
                let balance = after_income
                    .and_then(|coins| self.checked_reward_balance(coins, contents))
                    .ok_or(FinishNodeError::GiftBalanceOverflow)?;
                Some(balance)
            }
            _ if after_income.is_none() => return Err(FinishNodeError::BalanceOverflow),
            _ => None,
        };

        let effect = self.environment.as_mut().map(|active| &mut active.effect);
        match (effect, gift_balance) {
            (
                Some(Effect::Gift {
                    remaining,
                    contents,
                }),
                Some(balance),
            ) => {
                *remaining = 0;
                Ok(Some(GiftPayout {
                    contents: std::mem::take(contents),
                    balance,
                }))
            }
            (Some(Effect::Hero { remaining, .. } | Effect::Gift { remaining, .. }), _) => {
                *remaining = remaining.saturating_sub(steps);
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}
