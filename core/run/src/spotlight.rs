//! 主角光环的回放与试算。先对 [RunState] 调用 [RunState::enable_spotlights]，
//! 再用 [Offer::Spotlights](crate::route::session::Offer::Spotlights) 输入当前可见的两项。
//! [SpotlightOption::s2] 提供内置候选，成员效果随阵容动态结算。回放可附加额外属性。
//!
//! ```
//! use run_core::{Layout, RunState, board::CharacterCatalog};
//! use run_core::spotlight::SpotlightRules;
//! let catalog = CharacterCatalog::new([vec![], vec![], vec![], vec![], vec![]]);
//! let mut run = RunState::empty(Layout { offers: 3, field: 4, bench: 3 }, catalog.into());
//! let rules = SpotlightRules {
//!     extended_discount: true,
//!     reselection: false,
//!     great_victory: false,
//! };
//! assert!(run.enable_spotlights(rules));
//! assert!(!run.enable_spotlights(rules));
//! assert!(run.spotlights().history().is_empty());
//! ```
mod abilities;
mod battle;
mod bonds;
mod catalog;
mod combat;
mod events;
mod gear;
mod register;
mod retreat;
mod selection;
mod state;

pub use battle::{BattleSpotlight, SitUpEffect, SpotlightImplant, SpotlightPayload, TicketPrize};
pub use catalog::SpotlightId;
pub use state::Book;

pub(crate) use catalog::lights;
#[cfg(feature = "diagnostics")]
pub(crate) use catalog::name;
pub(crate) use selection::Round;

use crate::{
    RunState, UnitId,
    choice::{ChoiceError, ChoiceState, RefreshLimit, RefreshPrice, RefreshRule, RefreshTarget},
    effect::{EffectHandle, MemberTarget},
    route::{
        NodeKind, RouteNode, RouteStage,
        session::{MatchSession, MemberBonuses},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Environment {
    Early,
    Purchase,
}

/// 本局已确认的账号解锁。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpotlightRules {
    /// S2-27 将每轮 1 金币的刷新次数从 6 延至 8。
    pub extended_discount: bool,
    /// S2-11 在第二位面开放一次重选。
    pub reselection: bool,
    /// S2-15 大胜表彰排除本轮最近展示的 12 项，含首屏两项。
    pub great_victory: bool,
}

/// 外部已经揭晓的候选。数值沿用战斗端 [MemberBonuses] 的单位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightOption {
    /// 光环定义 ID，用于去重和追溯。
    pub id: u32,
    /// 当前试算中该次选择额外增加的难度，若基础难度已包含该项则传零。
    pub difficulty: u8,
    /// 该光环给目标提供的战斗加成。
    pub bonuses: MemberBonuses,
}

/// 当前选择的用途。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum SpotlightMode<H = EffectHandle> {
    /// 第一或第二位面的常规光环选择。提前登场时改在 1-6、2-4。
    Boss,
    /// 唱名五人档的额外光环，独立于首领和重选机会。
    Moon,
    /// 消耗一次重选机会，更换指定的生效光环。
    Reselect(H),
    /// 消耗一次重选机会，补上已解锁的空位。放弃时保留空位。
    Recast,
    /// 双数跃迁在合成三星后触发的额外重选。
    Promotion(H),
    /// 领猎人战败或替罪羊代偿后触发的额外重选。
    Defeat(H),
}

/// 选择成功时追加的历史记录。当前持有的光环由 [Book::owned] 提供。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightRecord {
    /// 选择所在的位面，从 1 开始。
    pub plane: u8,
    /// 首领选择或重选。
    pub mode: SpotlightMode,
    /// 按角色定义绑定，同名实例共享。
    pub target: MemberTarget,
    /// 用于关联 [crate::effect::Effects::records]。
    pub handle: EffectHandle,
    /// 当时确认的光环。
    pub selected: SpotlightOption,
    /// 本枚刷新视界累计的手刷次数。
    pub refresh_stacks: u16,
    /// 本枚光环的节点计数、闭关剩余次数、连胜层数或本轮手刷数。
    pub progress: u8,
    rule: catalog::Rule,
    pub(super) retreat: Option<UnitId>,
    pub(crate) mentor: Option<crate::CharacterId>,
    pub(crate) suit: Option<[u32; 3]>,
}

/// 失败保留原候选和金币。已经打开重选后，放弃或提交失败都不会返还重选机会。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpotlightError {
    /// 本局未启用、所处阶段不符合条件或机会已使用。
    Unavailable,
    /// 目标未上场、是召唤物或缺少指定羁绊。
    InvalidTarget,
    /// 选定炼金术需要立即支付 20 金币。
    InsufficientCoins,
    /// 同屏重复或命中本轮去重记录。
    Duplicate(u32),
    /// 候选格位越界。
    InvalidChoice,
    /// 刷新资源或输入校验失败。
    Refresh(ChoiceError),
    /// 试抽时的候选数量、定义 ID、权重或随机数无效。
    Pool(crate::choice::PoolError),
}
