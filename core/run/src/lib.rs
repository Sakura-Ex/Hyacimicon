//! Match state, route progression and squad-health settlement reference.
//!
//! ```
//! use run_core::{CharacterCatalog, CharacterSpec, CardPool, Layout, Position, RunState, Unit};
//!
//! let pool = CardPool::new(CharacterCatalog::new([vec![CharacterSpec {max_stars: 4}],vec![],vec![],vec![],vec![]]).into());
//! let character = pool.character_id(1, 0);
//! let mut run = RunState::with_card_pool(Layout { offers: 3, field: 1, bench: 2 }, pool);
//! let id = run.insert_unit(Unit { character, stars: 1 });
//! run.set_position(Position::Bench(0), Some(id)).unwrap();
//! run.swap_positions(Position::Bench(0), Position::Field(0)).unwrap();
//! assert_eq!(run.field(), &[Some(id)]);
//! ```

use std::sync::Arc;

mod board;
pub mod environment;
pub use board::S2RoleError;
pub use route::opening::{OpeningError, StandardOpening};
mod items;
pub use board::FRONT_SLOTS;
pub mod route;
mod sampling;
mod shop;
mod traits;

pub use board::{
    BenchOccupant, CharacterCatalog, CharacterDefinition, CharacterId, CharacterSpec, Position,
    PositionError, Unit, UnitId,
};
pub use items::{
    AhaEquipment, AhaEquipmentId, Consumable, ConsumableId, ConsumableInstance, CrystalDrop,
    CrystalId, CrystalQuality, CrystalReward, Equipment, EquipmentBox, EquipmentBoxKind,
    EquipmentCatalog, EquipmentKind, EquipmentLocation, GrantedCrystalReward, ProjectorKind,
    ReforgePool, ReforgeTarget,
};
pub use route::economy::{CompletedNode, NodeGold, NodeResult, NodeSettlement, StreakBonuses};
pub use route::opening::OpeningBonuses;
pub use route::session;
pub use route::supply::{SupplyOption, TakeSupplyError};
pub use shop::{
    AhaProduct, AhaShopWeights, BuyXpError, CardPool, Miracle, PurchaseError, SHOP_REFRESH_PRICE,
    SHOP_XP_PRICE, ShopEffects, ShopOffer,
};
pub use traits::{
    Chimera, ChimeraId, ChimeraKind, Garden, MoonLordProgress, MoonLordRules, Recruitment,
    SvarogProgress, TargetRule, TrailblazeOffer, TrailblazeProduct, TrailblazeShop,
    TraitDefinition, TraitId, TraitKind, TraitStatus, TraitThresholdChange, WishProgress,
};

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
}

#[derive(Clone, Debug)]
pub struct RunState {
    catalog: Arc<CharacterCatalog>,
    pool: Option<CardPool>,
    coins: u32,
    win_streak: u32,
    streak_bonuses: StreakBonuses,
    battle_effects: route::BattleEffects,
    battle_counters: session::BattleCounters,
    recurring_recruits: Vec<CharacterId>,
    health: Health,
    long_campaign: bool,
    insurance_available: bool,
    investment_loss_multiplier: u8,
    environment: Option<environment::ActiveEnvironment>,
    last_attempt: session::AttemptId,
    traits: traits::Traits,
    units: board::Units,
    shop: shop::Shop,
    board: board::Board,
    extra_population: u8,
    twin_dragons: Option<(UnitId, UnitId)>,
    items: items::Items,
    crystals: items::Crystals,
}

impl RunState {
    /// 本局已结算的飞霄战勋总数。换位、离场和重试都保留这份记录。
    pub fn feixiao_merit(&self) -> u32 {
        self.battle_counters.feixiao_merit
    }

    /// 本局已结算的翻飞之币充能。首领前发放金币后保留累计值。
    pub fn cipher_coins(&self) -> u32 {
        self.battle_counters.cipher_coins
    }

    /// S2 赛飞儿在后台时使用翻飞之币。返回原场格下标，供战果按站位核对本人。
    pub fn cipher_field(&self) -> Option<usize> {
        self.back()
            .iter()
            .position(|slot| {
                slot.is_some_and(|id| self.battle_role(self.unit(id).character) == Some(140602))
            })
            .map(|index| FRONT_SLOTS + index)
    }

    /// 4.8 1d1c113d0，GridFightBackBESkillConfig 1406029901 至 1406029903。
    /// 进入首领节点前，后台赛飞儿的实际充能与花园基础点数合计每满 15 点发放 1 金币。
    fn cipher_gold(&self, charge: u32) -> u32 {
        if self.cipher_field().is_none() {
            return 0;
        }
        let total = u64::from(charge) + u64::from(self.cipher_bonus_coins());
        (total / 15) as u32
    }

    /// 预期实际参战的 S2 飞霄所占原场格。前台白厄会在装配时转化其他前台成员。
    pub fn feixiao_field(&self) -> Option<usize> {
        let mut field = None;
        for (index, slot) in self.front().iter().enumerate() {
            let Some(id) = *slot else { continue };
            match self.battle_role(self.unit(id).character) {
                Some(currency_wars_rules::PHAINON_ROLE) => return None,
                Some(122002) => field = Some(index),
                _ => {}
            }
        }
        field
    }

    pub fn empty(layout: Layout, catalog: Arc<CharacterCatalog>) -> Self {
        Self {
            traits: traits::Traits::new(&catalog),
            catalog,
            pool: None,
            coins: 0,
            win_streak: 0,
            streak_bonuses: StreakBonuses::default(),
            battle_effects: route::BattleEffects::default(),
            battle_counters: session::BattleCounters::default(),
            recurring_recruits: Vec::new(),
            health: Health::default(),
            long_campaign: false,
            insurance_available: false,
            investment_loss_multiplier: 1,
            environment: None,
            last_attempt: session::AttemptId::initial(None),
            units: board::Units::default(),
            shop: shop::Shop::empty(layout.offers),
            board: board::Board::empty(layout.field, layout.bench),
            extra_population: 0,
            twin_dragons: None,
            items: items::Items::default(),
            crystals: items::Crystals::default(),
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
    /// 开局或恢复局面时设置解锁状态与尚可使用的保险。
    pub fn set_health_bonuses(&mut self, long_campaign: bool, insurance_available: bool) {
        self.long_campaign = long_campaign;
        self.insurance_available = insurance_available;
    }

    pub fn insurance_available(&self) -> bool {
        self.insurance_available
    }

    /// 投资生效或结束时设置当前整数倍率，普通倍率为 1。
    pub fn set_investment_loss_multiplier(&mut self, multiplier: u8) {
        self.investment_loss_multiplier = multiplier;
    }

    fn preview_combat_health(&self, loss: u32) -> (u32, bool) {
        let after_loss = i64::from(self.health.current)
            - i64::from(loss) * i64::from(self.investment_loss_multiplier);
        let healing = 2 * u32::from(self.long_campaign);
        final_health(
            after_loss,
            healing,
            self.health.maximum,
            self.insurance_available,
        )
    }

    fn settle_combat_health(&mut self, loss: u32) {
        let (hp, used) = self.preview_combat_health(loss);
        self.health.current = hp;
        self.insurance_available &= !used;
    }

    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }
}

#[cfg(test)]
mod tests;

/// Effective rule parameters for an ordinary timed node with no threshold penalty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryTimedNodeHpRule {
    /// Squad HP requested as a base loss when effective progress is below 100%.
    pub base_loss: u32,
    /// Squad HP requested for the unfinished fraction, before rounding to the nearest integer.
    pub progress_loss_coefficient: u32,
}

impl OrdinaryTimedNodeHpRule {
    fn losses(self, progress: f64) -> (u32, u32) {
        if progress == 100.0 {
            return (0, 0);
        }
        let coefficient = f64::from(self.progress_loss_coefficient);
        if coefficient == 0.0 {
            return (self.base_loss, 0);
        }
        let whole = ((100.0 - progress) * coefficient / 100.0).floor();
        // 在输入进度上比较半点分界，避免 97.2% 对应的 3.5 被减法误差压低。
        let boundary = (coefficient - whole - 0.5) * 100.0 / coefficient;
        (
            self.base_loss,
            whole as u32 + u32::from(progress <= boundary),
        )
    }
}

/// 扣血可暂时产生负值。回血后才判定是否触发保险或结束对局。
fn final_health(after_loss: i64, healing: u32, cap: u32, insurance: bool) -> (u32, bool) {
    let net = after_loss + i64::from(healing);
    if net <= 0 {
        (u32::from(insurance), insurance)
    } else {
        (net.min(i64::from(cap)) as u32, false)
    }
}

/// Squad state and inputs resolved by the caller for the completed node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedNodeHpInput {
    /// Squad HP immediately before the node settles.
    pub hp_before: u32,
    /// Effective squad HP cap at settlement.
    pub hp_cap: u32,
    /// Effective rule for the selected ordinary timed node.
    pub rule: OrdinaryTimedNodeHpRule,
    /// Actual progress percent after node-specific adjustments, or unknown.
    pub progress_percent: Option<f64>,
    /// Resolved recovery amount. Use Some(0) for known inactive and None for unknown.
    pub post_battle_healing: Option<u32>,
    pub insurance_available: bool,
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
    pub hp_after_losses: i64,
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
        /// Recovery after applying the HP cap.
        recovery: HpChange,
        insurance_used: bool,
        /// Squad HP after settlement.
        hp_after: u32,
    },
}

/// 按已结算的普通计时节点进度与恢复量预览小队生命变化。
pub fn preview_ordinary_timed_node_hp(
    input: TimedNodeHpInput,
) -> Result<TimedNodeHpSettlement, &'static str> {
    if input.hp_cap == 0 || input.hp_before > input.hp_cap {
        return Err("squad HP must fit within a positive HP cap");
    }
    let Some(progress) = input.progress_percent else {
        return Ok(TimedNodeHpSettlement::ProgressUnknown);
    };
    if !(0.0..=100.0).contains(&progress) {
        return Err("effective progress must be between 0 and 100 percent");
    }
    let (base_requested, progress_requested) = input.rule.losses(progress);
    let hp_after_losses =
        i64::from(input.hp_before) - i64::from(base_requested) - i64::from(progress_requested);
    let losses = SquadHpLosses {
        base: HpChange {
            requested: base_requested,
            applied: base_requested,
        },
        progress: HpChange {
            requested: progress_requested,
            applied: progress_requested,
        },
        hp_after_losses,
    };

    let Some(recovery_requested) = input.post_battle_healing else {
        return Ok(TimedNodeHpSettlement::RecoveryUnknown { losses });
    };
    let recovery_applied =
        i64::from(recovery_requested).min(i64::from(input.hp_cap) - hp_after_losses) as u32;
    let (hp_after, insurance_used) = final_health(
        hp_after_losses,
        recovery_requested,
        input.hp_cap,
        input.insurance_available,
    );
    Ok(TimedNodeHpSettlement::Settled {
        losses,
        recovery: HpChange {
            requested: recovery_requested,
            applied: recovery_applied,
        },
        insurance_used,
        hp_after,
    })
}
