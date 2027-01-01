//! Match state, route progression and squad-health settlement reference.
//!
//! ```
//! use run_core::{Layout, Position, RunState, Unit, board::{CharacterCatalog, CharacterSpec}, shop::CardPool};
//!
//! let pool = CardPool::new(CharacterCatalog::new([vec![CharacterSpec {max_stars: 4}],vec![],vec![],vec![],vec![]]).into());
//! let character = pool.character_id(1, 0);
//! let mut run = RunState::with_card_pool(Layout { offers: 3, field: 1, bench: 2 }, pool);
//! let id = run.insert_unit(Unit { character, stars: 1 });
//! run.set_position(Position::Bench(0), Some(id)).unwrap();
//! run.swap_positions(Position::Bench(0), Position::Field(0)).unwrap();
//! assert_eq!(run.board().field(), &[Some(id)]);
//! ```
mod affix;
pub mod board;
mod catalog;
pub mod choice;
mod choice_pool;
pub mod companion;
pub mod effect;
pub mod environment;
mod event;
mod generated_enemy_difficulty;
mod generated_run_catalog;
pub mod items;
pub mod opponents;
pub mod reward;
mod rival_catalog;
pub mod route;
mod sampling;
pub mod shop;
pub mod simulation;
pub mod spotlight;
pub mod traits;
pub mod transaction;

pub use board::{CharacterId, Position, Unit, UnitId};
pub use route::session::MatchSession;
pub use shop::Difficulty;

use board::CharacterCatalog;
use route::{InvestmentId, StreakBonuses, session};
use shop::CardPool;
use std::sync::Arc;

// 固定版本的赛季生成表从 crate 内引用这些名字。
use items::{Consumable, CrystalQuality};
use traits::{ChimeraKind, TrailblazeOffer, TrailblazeProduct};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub current: u32,
    pub maximum: u32,
}

impl Health {
    /// 非战斗扣血保留最后 1 点生命，返回计入失血奖励的实际扣除量。
    fn lose_outside_battle(&mut self, amount: u32) -> u32 {
        let loss = amount.min(self.current.saturating_sub(1));
        self.current = self.current.saturating_sub(loss);
        loss
    }

    pub(crate) fn after_gain(self, amount: u8) -> Self {
        let gain = u32::from(amount);
        Self {
            current: self.current.saturating_add(gain),
            maximum: self.maximum.saturating_add(gain),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub offers: usize,
    pub field: usize,
    pub bench: usize,
}

#[derive(Clone, Debug)]
pub struct RunState {
    companion: companion::State,
    catalog: Arc<CharacterCatalog>,
    pool: Option<CardPool>,
    investments: Vec<InvestmentId>,
    effects: effect::Effects,
    spotlights: spotlight::Book,
    economy: transaction::Economy,
    win_streak: u32,
    account: currency_wars_rules::RunAccount,
    claims_paid: bool,
    streak_bonuses: StreakBonuses,
    battle_effects: route::BattleEffects,
    battle_counters: session::BattleCounters,
    health: Health,
    cumulative_health_loss: u32,
    long_campaign: bool,
    insurance_available: bool,
    investment_loss_multiplier: u8,
    environment: Option<environment::ActiveEnvironment>,
    last_attempt: session::AttemptId,
    route_step: u32,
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
    /// 开局选定并完成配置的环境。直接构造的空局返回 None。
    pub fn environment(&self) -> Option<&environment::ActiveEnvironment> {
        self.environment.as_ref()
    }
    /// 查看前后台、备战席、溢出位以及特殊单位的占位。
    pub fn board(&self) -> &board::Board {
        &self.board
    }

    pub fn spotlights(&self) -> &spotlight::Book {
        &self.spotlights
    }
    pub fn companion(&self) -> &companion::State {
        &self.companion
    }
    pub fn effects(&self) -> &effect::Effects {
        &self.effects
    }
    pub fn items(&self) -> &items::Items {
        &self.items
    }
    pub fn crystals(&self) -> &items::Crystals {
        &self.crystals
    }
    pub fn shop(&self) -> &shop::Shop {
        &self.shop
    }
    pub fn traits(&self) -> &traits::Traits {
        &self.traits
    }
    pub fn economy(&self) -> &transaction::Economy {
        &self.economy
    }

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
        self.counter_fields().cipher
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

    /// 返回 S2 飞霄所在的前台格，供战勋结算核对参战资格。
    pub fn feixiao_field(&self) -> Option<usize> {
        self.counter_fields().feixiao
    }

    pub fn empty(layout: Layout, catalog: Arc<CharacterCatalog>) -> Self {
        Self {
            traits: traits::Traits::new(&catalog),
            catalog,
            pool: None,
            economy: transaction::Economy::new(),
            win_streak: 0,
            account: currency_wars_rules::RunAccount {
                extra_supply: true,
                ..Default::default()
            },
            claims_paid: false,
            streak_bonuses: StreakBonuses::default(),
            battle_effects: route::BattleEffects::default(),
            battle_counters: session::BattleCounters::default(),
            investments: Default::default(),
            effects: Default::default(),
            spotlights: spotlight::Book::default(),
            health: Health::default(),
            cumulative_health_loss: 0,
            long_campaign: false,
            insurance_available: false,
            investment_loss_multiplier: 1,
            companion: companion::State::default(),
            environment: None,
            last_attempt: session::AttemptId::initial(None),
            route_step: 0,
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

    pub fn health(&self) -> Health {
        self.health
    }
    /// 记录实际扣血。返回本次理赔，交由当前交易或战斗结算入账。
    #[must_use]
    fn record_health_loss(&mut self, loss: u32, remaining: u32) -> u32 {
        self.cumulative_health_loss = self.cumulative_health_loss.saturating_add(loss);
        if self.account.claims_business && !self.claims_paid && loss > 0 && remaining < 50 {
            self.claims_paid = true;
            5
        } else {
            0
        }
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

    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }

    /// 当前站位允许结算的角色场格。
    pub fn counter_fields(&self) -> session::CounterFields {
        session::CounterFields::collect(self.board.field().iter().enumerate().filter_map(
            |(field, slot)| {
                self.battle_role(self.unit((*slot)?).character)
                    .map(|role| (field, role))
            },
        ))
    }

    /// 已接受的战果累计值。重开与暂离不写入这份记录。
    pub fn battle_counters(&self) -> session::BattleCounters {
        self.battle_counters
    }
}

#[cfg(test)]
mod tests;
