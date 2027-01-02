//! 货币战争 S2 的开局、备战、战斗交接与路线结算。
//!
//! # 选择入口
//!
//! - **策略搜索**。用 [`simulation::RunSession`] 固定种子和账号，按 [`simulation::Observation`] 选择操作。
//! - **还原一局记录**。用 [`environment::EnvironmentSelection`] 确认环境，将局面和路线交给 [`MatchSession`]。
//!   通过 [`route::session::DecisionSession`] 提交已展示的候选和实际选择。
//! - **连接战斗**。按 [`route::session::BattleStart`] 的尝试编号读取 [`route::session::BattleInput`]，
//!   绑定成员、场格与敌人，再提交 [`route::session::BattleReport`]。
//! - **验证单条规则**。从 [`RunState`] 构造小局面，修改后通过 [`board`]、[`shop`]、[`items`] 和 [`traits`] 的视图检查结果。
//!
//! 底层入口由调用方提供随机下标。每次 `below(n)` 传入正上界，返回值须落在 `0..n`。
//! 整局模拟按触发操作划分随机流。复现时使用同一版本、种子、账号和操作序列。
//!
//! # 将一张备战牌移到前台
//!
//! ```
//! use run_core::{Layout, Position, RunState, Unit, shop::CardPool};
//! use run_core::board::{CharacterCatalog, CharacterSpec};
//!
//! let card = CharacterSpec { max_stars: 4 };
//! let catalog = CharacterCatalog::new([vec![card], vec![], vec![], vec![], vec![]]);
//! let pool = CardPool::new(catalog.into());
//! let character = pool.character_id(1, 0);
//! let mut run = RunState::with_card_pool(Layout { offers: 3, field: 1, bench: 2 }, pool);
//! let id = run.insert_unit(Unit { character, stars: 1 });
//! run.set_position(Position::Bench(0), Some(id))?;
//! run.swap_positions(Position::Bench(0), Position::Field(0))?;
//! assert_eq!(run.board().field(), &[Some(id)]);
//! # Ok::<(), run_core::board::PositionError>(())
//! ```

#![warn(missing_docs)]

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

/// 小队生命。开局以相同的正数填入当前值与上限，战斗结算后当前值为零表示生命耗尽。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// 当前生命点数，默认值为零。
    pub current: u32,
    /// 当前生命上限，包含已经生效的上限加成。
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

/// 建立空局面时的基础格数。升人口、特殊单位和奖励溢出可能改变可用格位。
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// 商店货位数。标准 S2 商店有五格。
    pub offers: usize,
    /// 初始场上格数，最多开放十格，前四格属于前台。
    pub field: usize,
    /// 常规备战席的容量。奖励超出容量时使用独立的溢出区。
    pub bench: usize,
}

/// 保存一局的角色、库存、商店、经济与规则进度。用 [`Self::empty`] 构造固定场景，发牌时使用 [`Self::with_card_pool`]。
///
/// 向 [`MatchSession::new`] 交付局面后，通过会话推进节点。需要内置赛季目录、账号与种子时直接使用 [`simulation::RunSession`]。
/// 局内编号只在签发它的局面及保留相同实例的副本中使用。策略读取 [`simulation::Observation`] 中的公开信息。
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

    /// 读取已选光环的历史、生效绑定、空位和剩余重选次数。
    pub fn spotlights(&self) -> &spotlight::Book {
        &self.spotlights
    }
    /// 读取本局伙伴已公开的进度及其对商店、茶歇和结算的影响。
    pub fn companion(&self) -> &companion::State {
        &self.companion
    }
    /// 查看已登记的效果来源、有效状态和当前节点修正。
    pub fn effects(&self) -> &effect::Effects {
        &self.effects
    }
    /// 读取装备位置、独立道具与按次数叠放的道具余额。
    pub fn items(&self) -> &items::Items {
        &self.items
    }
    /// 读取待开晶矿及仍需调用方补充掉落的请求。
    pub fn crystals(&self) -> &items::Crystals {
        &self.crystals
    }
    /// 读取本轮货架、锁定状态和难度。带折扣的角色价格由 [`Self::shop_unit_price`] 计算。
    pub fn shop(&self) -> &shop::Shop {
        &self.shop
    }
    /// 读取当前羁绊、角色选择和专属资源。角色名单或装备变化后重新查询。
    pub fn traits(&self) -> &traits::Traits {
        &self.traits
    }
    /// 读取金币、商店等级和经验。预估一次手动刷新可用 [`Self::preview_shop_refresh`]。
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

    /// 使用指定角色目录构造空局面，初始生命为零，货架为空且未绑定牌库。适合手工布置回放或合成用例。
    ///
    /// 开始战斗前用 [`Self::set_health`] 设置生命并安排前台角色。自动发牌的对局用 [`Self::with_card_pool`]。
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

    /// 以传入牌库的角色目录建立空局面。后续发牌、入队和出售共用这份库存。首批货位由开局流程或 [`Self::refresh_shop`] 填充。
    pub fn with_card_pool(layout: Layout, pool: CardPool) -> Self {
        let catalog = Arc::clone(pool.catalog());
        Self {
            pool: Some(pool),
            ..Self::empty(layout, catalog)
        }
    }

    /// 返回本局共用的定义表。用它把费用组、赛季编号和角色定义互相转换。
    pub fn catalog(&self) -> &CharacterCatalog {
        &self.catalog
    }

    /// 查看牌库中可用和已持有的份数。通过 [`Self::empty`] 构造的局面返回 `None`。
    pub fn card_pool(&self) -> Option<&CardPool> {
        self.pool.as_ref()
    }

    /// 读取当前小队生命和上限，包含最近一次已提交的结算。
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

    /// 一次性保险尚可在致命结算中触发时返回 `true`。
    pub fn insurance_available(&self) -> bool {
        self.insurance_available
    }

    /// 投资生效或结束时设置当前整数倍率，普通倍率为 1。
    pub fn set_investment_loss_multiplier(&mut self, multiplier: u8) {
        self.investment_loss_multiplier = multiplier;
    }

    /// 开局或恢复场景时直接写入当前生命和上限。调用方保证当前值不超过上限。实际战损由路线结算以便累计失血和理赔。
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
