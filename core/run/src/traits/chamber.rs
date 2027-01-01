//! 4.8 GridFightTraitAstropolis、1006021、350110。人数由场上真实角色决定。
use crate::{RunState, companion::Treasury, route::session::BattleMember, traits::TraitId};

mod vault;
pub use vault::{ChamberVault, VaultReward};

const CHAMBER: u32 = 100602;
const PERIOD: u32 = 15;

#[derive(Clone, Debug, Default)]
pub(super) struct Progress {
    manual: u32,
    boosted: u8,
    used: u32,
    issued: bool,
    unlocked: bool,
    vault: Option<ChamberVault>,
    refreshed: bool,
}

/// 三星人数随阵容变化。宝库、卡片和充能按整局保存。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct Chamber {
    pub active: bool,
    pub rank: u8,
    pub manual_refreshes: u32,
    /// 六档仍可用的免费高星手刷。降档时暂停。
    pub boosted_refreshes: u8,
    pub card_issued: bool,
    pub charges: u32,
    pub vault_unlocked: bool,
    pub refresh_available: bool,
    pub vault: Option<ChamberVault>,
}
impl super::Traits {
    pub(crate) fn charge_chamber_card(&mut self, payment: crate::shop::RefreshPayment) {
        let p = &mut self.chamber;
        p.manual = p.manual.saturating_add(1);
        if payment == crate::shop::RefreshPayment::ChamberCredit {
            p.boosted += 1;
        }
    }

    pub(crate) fn consume_chamber_charge(&mut self) {
        self.chamber.used += 1;
    }

    pub(crate) fn chamber_vault(&self) -> Option<ChamberVault> {
        self.chamber.vault
    }
}

impl RunState {
    pub(crate) fn chamber_trait(&self) -> Option<TraitId> {
        let id = self.catalog.s2_trait(CHAMBER)?;
        (self.traits.status(id).active_threshold >= 2).then_some(id)
    }
    pub(crate) fn chamber_rank(&self) -> u8 {
        let Some(id) = self.chamber_trait() else {
            return 0;
        };
        self.board
            .fielded_units()
            .map(|u| self.unit(u))
            .filter(|u| u.stars >= 3 && self.belongs_to(u.character, id))
            .count()
            .min(6) as u8
    }

    /// 检查千星商会六档特权、宝库预览与已充能次数。
    pub fn chamber(&self) -> Chamber {
        let p = &self.traits.chamber;
        Chamber {
            active: self.chamber_trait().is_some(),
            rank: self.chamber_rank(),
            manual_refreshes: p.manual,
            boosted_refreshes: self.boosted_refreshes(),
            card_issued: p.issued,
            charges: if p.issued {
                (1 + p.manual / PERIOD).saturating_sub(p.used)
            } else {
                0
            },
            vault_unlocked: p.unlocked,
            refresh_available: p.vault.is_some() && !p.refreshed,
            vault: p.vault,
        }
    }
    pub(crate) fn boosted_refreshes(&self) -> u8 {
        if self.chamber_rank() >= 6 {
            12u8.saturating_sub(self.traits.chamber.boosted)
        } else {
            0
        }
    }

    pub(crate) fn enter_chamber(&mut self) {
        if self.chamber_rank() >= 2 {
            self.economy.grant_free_refreshes(1);
        }
    }
    pub(crate) fn sync_chamber(&mut self, draw: crate::effect::Draw<'_>) {
        let rank = self.chamber_rank();
        let p = &mut self.traits.chamber;
        if rank >= 4 && !p.unlocked {
            p.vault = Some(ChamberVault::draw(draw));
            p.unlocked = true;
        }
        if rank >= 5 && !p.issued {
            p.issued = true;
            self.grant_consumable(crate::items::Consumable::ChamberCard);
        }
    }

    pub(crate) fn can_refresh_chamber(&self) -> bool {
        self.traits.chamber_vault().is_some()
            && !self.traits.chamber.refreshed
            && self.economy.coins() >= Treasury::PRICE
    }
    pub(crate) fn refresh_chamber(&mut self, draw: crate::effect::Draw<'_>) -> bool {
        if !self.can_refresh_chamber() {
            return false;
        }
        self.pay_checked(Treasury::PRICE);
        self.traits.chamber.refreshed = true;
        self.traits.chamber.vault = Some(ChamberVault::draw(draw));
        true
    }

    pub(crate) fn apply_chamber_bonuses(&self, members: &mut [BattleMember]) {
        let Some(id) = self.chamber_trait() else {
            return;
        };
        let scale = if self.chamber_rank() >= 3 { 4 } else { 2 };
        let percent: u16 = self
            .board
            .fielded_units()
            .map(|u| self.unit(u))
            .filter(|u| self.belongs_to(u.character, id))
            .map(|u| scale << (u.stars.clamp(1, 4) - 1))
            .sum();
        for m in members.iter_mut().filter(|m| m.receives_trait(CHAMBER)) {
            m.trait_bonuses.lucky_chance = m.trait_bonuses.lucky_chance.saturating_add(percent);
            m.trait_bonuses.lucky_damage = m.trait_bonuses.lucky_damage.saturating_add(percent);
        }
    }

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
