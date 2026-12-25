use super::{Effect, RunState, UnitId};

use crate::{CharacterCatalog, CrystalReward, EquipmentCatalog, route::FinishNodeError};

pub(super) fn valid_gift(
    contents: &[CrystalReward],
    characters: &CharacterCatalog,
    equipment: &EquipmentCatalog,
) -> bool {
    // 12 步倒计时每个节点最多推进两步，到期时必已越过 1-1 和 1-2。
    valid_contents(
        contents,
        characters,
        equipment,
        crate::route::economy::STANDARD_BASE_GOLD,
    )
}

fn valid_contents(
    contents: &[CrystalReward],
    characters: &CharacterCatalog,
    equipment: &EquipmentCatalog,
    mandatory_income: u32,
) -> bool {
    !contents.is_empty()
        && crate::items::crystal::reward_balance(mandatory_income, contents).is_some()
        && contents.iter().all(|reward| match reward {
            CrystalReward::Character(id) => id.index() < characters.tier_range(4).end,
            CrystalReward::Equipment(id) => equipment.kind(*id).is_some(),
            CrystalReward::Box(kind) => equipment.can_offer_box(*kind),
            CrystalReward::Coins(amount) => *amount > 0,
            CrystalReward::Item(_) => true,
            CrystalReward::Crystal(drop) => {
                valid_contents(&drop.contents, characters, equipment, 0)
            }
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

    /// 结算前读取本次到期的礼物，用于按实际发放顺序预检入场招募。
    pub(crate) fn due_gift(&self, steps: u8) -> &[CrystalReward] {
        match self.environment.as_ref().map(|active| &active.effect) {
            Some(Effect::Gift {
                remaining,
                contents,
            }) if (1..=steps).contains(remaining) => contents,
            _ => &[],
        }
    }

    /// 推进倒计时前为首领入场预留余额。礼物到账后再单独发放入场金币。
    pub(crate) fn advance_environment_countdown(
        &mut self,
        steps: u8,
        income: u32,
        entry_gold: u32,
    ) -> Result<Option<GiftPayout>, FinishNodeError> {
        let balance = self
            .coins
            .checked_add(income)
            .ok_or(FinishNodeError::BalanceOverflow)?;
        balance
            .checked_add(entry_gold)
            .ok_or(FinishNodeError::BalanceOverflow)?;
        match self.environment.as_mut().map(|active| &mut active.effect) {
            Some(Effect::Gift {
                remaining,
                contents,
            }) if *remaining > 0 && *remaining <= steps => {
                let balance = crate::items::crystal::reward_balance(balance, contents)
                    .filter(|coins| coins.checked_add(entry_gold).is_some())
                    .ok_or(FinishNodeError::GiftBalanceOverflow)?;
                *remaining = 0;
                Ok(Some(GiftPayout {
                    contents: std::mem::take(contents),
                    balance,
                }))
            }
            Some(Effect::Hero { remaining, .. } | Effect::Gift { remaining, .. }) => {
                *remaining = remaining.saturating_sub(steps);
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}
