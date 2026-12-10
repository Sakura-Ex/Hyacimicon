//! Match state, route progression and squad-health settlement reference.
//!
//! ```
//! use run_core::{CharacterCatalog, CharacterSpec, CardPool, Layout, Position, RunState, Unit};
//!
//! let pool = CardPool::new(CharacterCatalog::new([vec![CharacterSpec {max_stars: 4}],vec![],vec![],vec![],vec![]]).into());
//! let character = pool.character_id(1, 0);
//! let mut run = RunState::with_card_pool(Layout { offers: 3, field: 1, bench: 2, crystal_kinds: 2 }, pool);
//! let id = run.insert_unit(Unit { character, stars: 1 });
//! run.set_position(Position::Bench(0), Some(id));
//! run.swap_positions(Position::Bench(0), Position::Field(0));
//! assert_eq!(run.field(), &[Some(id)]);
//! ```

mod character;
pub use character::{CharacterCatalog, CharacterDefinition, CharacterId, CharacterSpec};
use std::sync::Arc;
mod board;
mod economy;
pub use economy::{CompletedNode, NodeGold, NodeResult, NodeSettlement, StreakBonuses};
mod items;
mod pool;
pub use pool::CardPool;
mod shop;
pub use shop::{BuyXpError, PurchaseError, SHOP_REFRESH_PRICE, SHOP_XP_PRICE};
mod unit;

pub use board::Position;
pub use items::{Equipment, EquipmentLocation};
pub use unit::{Unit, UnitId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub current: u32,
    pub maximum: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub offers: usize,
    pub field: usize,
    pub bench: usize,
    pub crystal_kinds: usize,
}

#[derive(Clone, Debug)]
pub struct RunState {
    catalog: Arc<CharacterCatalog>,
    pool: Option<CardPool>,
    coins: u32,
    win_streak: u32,
    streak_bonuses: StreakBonuses,
    health: Health,
    units: unit::Units,
    shop: shop::Shop,
    board: board::Board,
    items: items::Items,
}

impl RunState {
    pub fn empty(layout: Layout, catalog: Arc<CharacterCatalog>) -> Self {
        Self {
            catalog,
            pool: None,
            coins: 0,
            win_streak: 0,
            streak_bonuses: StreakBonuses::default(),
            health: Health::default(),
            units: unit::Units::default(),
            shop: shop::Shop::empty(layout.offers),
            board: board::Board::empty(layout.field, layout.bench),
            items: items::Items::empty(layout.crystal_kinds),
        }
    }

    pub fn with_card_pool(layout: Layout, pool: CardPool) -> Self {
        let catalog = Arc::clone(pool.catalog());
        Self {
            pool: Some(pool),
            ..Self::empty(layout, catalog)
        }
    }

    pub fn catalog(&self) -> &CharacterCatalog {
        &self.catalog
    }

    pub fn card_pool(&self) -> Option<&CardPool> {
        self.pool.as_ref()
    }

    pub fn coins(&self) -> u32 {
        self.coins
    }
    pub fn set_coins(&mut self, coins: u32) {
        self.coins = coins;
    }
    pub fn health(&self) -> Health {
        self.health
    }
    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }
}

#[cfg(test)]
mod tests;

pub mod route;

use battle_core::model::{BattleResult, Outcome};

/// Effective rule parameters for an ordinary timed node with no threshold penalty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryTimedNodeHpRule {
    /// Squad HP requested as a base loss when effective progress is below 100%.
    pub base_loss: u32,
    /// Squad HP requested for the unfinished fraction, before integer truncation.
    pub progress_loss_coefficient: u32,
}

/// Squad state and inputs resolved by the caller for the completed node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedNodeHpInput {
    /// Squad HP immediately before the node settles.
    pub hp_before: u32,
    /// Effective squad HP cap at settlement.
    pub hp_cap: u32,
    /// Effective rule for the selected ordinary timed node.
    pub rule: OrdinaryTimedNodeHpRule,
    /// Effective integer progress percent after node-specific adjustments, or unknown.
    pub progress_percent: Option<u8>,
    /// Resolved recovery amount. Use Some(0) for known inactive and None for unknown.
    pub post_battle_healing: Option<u32>,
}

/// A requested HP change and its magnitude after the applicable HP limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpChange {
    /// Magnitude before limiting it to the available HP or healing capacity.
    pub requested: u32,
    /// Magnitude actually applied.
    pub applied: u32,
}

/// Known losses applied in order, followed by the remaining squad HP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquadHpLosses {
    /// Base loss.
    pub base: HpChange,
    /// Progress loss, applied after the base loss.
    pub progress: HpChange,
    /// Squad HP after both loss components and before any recovery.
    pub hp_after_losses: u32,
}

/// Preview of the squad HP changes, with incomplete or unresolved inputs made explicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimedNodeHpSettlement {
    /// The simulation stopped before a battle outcome was reached.
    Incomplete,
    /// The effective progress is unknown. No loss is calculated.
    ProgressUnknown,
    /// Losses can be calculated while the recovery amount is unknown.
    RecoveryUnknown {
        /// Known losses and the HP before recovery.
        losses: SquadHpLosses,
    },
    /// A complete squad HP preview.
    Settled {
        /// Losses and HP before recovery.
        losses: SquadHpLosses,
        /// Recovery after applying the HP cap. None means HP reached zero before this step.
        recovery: Option<HpChange>,
        /// Squad HP after settlement.
        hp_after: u32,
    },
}

/// Calculate a squad HP preview using the 4.7 ordinary timed-node reference rule.
///
/// The caller supplies the effective rule, progress and recovery. The battle
/// outcome only determines whether settlement has been reached. This function
/// performs no write to the run or to the battle result.
pub fn settle_ordinary_timed_node_hp(
    battle: &BattleResult,
    input: TimedNodeHpInput,
) -> Result<TimedNodeHpSettlement, &'static str> {
    if battle.outcome == Outcome::Incomplete {
        return Ok(TimedNodeHpSettlement::Incomplete);
    }
    if input.hp_cap == 0 || input.hp_before > input.hp_cap {
        return Err("squad HP must fit within a positive HP cap");
    }
    let Some(progress) = input.progress_percent else {
        return Ok(TimedNodeHpSettlement::ProgressUnknown);
    };
    let unfinished = 100u8
        .checked_sub(progress)
        .ok_or("effective progress must be between 0 and 100 percent")?;
    let base_requested = if unfinished == 0 {
        0
    } else {
        input.rule.base_loss
    };
    // The widened product fits in u64. Dividing by 100 brings the result
    // back within the coefficient's u32 range because unfinished is at most 100.
    let progress_requested =
        (u64::from(unfinished) * u64::from(input.rule.progress_loss_coefficient) / 100) as u32;
    let base_applied = base_requested.min(input.hp_before);
    let hp_after_base = input.hp_before - base_applied;
    let progress_applied = progress_requested.min(hp_after_base);
    let hp_after_losses = hp_after_base - progress_applied;
    let losses = SquadHpLosses {
        base: HpChange {
            requested: base_requested,
            applied: base_applied,
        },
        progress: HpChange {
            requested: progress_requested,
            applied: progress_applied,
        },
        hp_after_losses,
    };

    if hp_after_losses == 0 {
        return Ok(TimedNodeHpSettlement::Settled {
            losses,
            recovery: None,
            hp_after: 0,
        });
    }
    let Some(recovery_requested) = input.post_battle_healing else {
        return Ok(TimedNodeHpSettlement::RecoveryUnknown { losses });
    };
    let recovery_applied = recovery_requested.min(input.hp_cap - hp_after_losses);
    Ok(TimedNodeHpSettlement::Settled {
        losses,
        recovery: Some(HpChange {
            requested: recovery_requested,
            applied: recovery_applied,
        }),
        hp_after: hp_after_losses + recovery_applied,
    })
}
