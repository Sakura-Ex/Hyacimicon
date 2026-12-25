//! 战斗组装输入和执行结果的公开入口。
mod action;
#[cfg(feature = "roster")]
pub use crate::assembly::*;
#[cfg(feature = "roster")]
pub(crate) use crate::assembly::{waiting, CharacterSetup, Team, TeamLinkSetup};
mod control;
mod enemy_phases;
pub use control::*;
mod currency_wars;
pub use currency_wars::*;
/// 持续生效的基础连击概率。
pub const CURRENCY_WARS_BASE_COMBO_RATE: &str = "currency_wars.base_combo_rate";
/// 队员当前的普通装备件数。组装按实际穿戴实例写入，战斗内换装时同步更新。
pub const CURRENCY_WARS_NORMAL_EQUIPMENT_COUNT: &str = "currency_wars.normal_equipment_count";
/// 额外连击概率，成功触发后清零。
pub const CURRENCY_WARS_COMBO_RATE: &str = "currency_wars.combo_rate";
mod events;
mod formation;
pub use formation::*;
mod keys;
pub(crate) use keys::VariableKey;
#[cfg(feature = "roster")]
pub(crate) use keys::{ActionKey, ModifierKey, TimerKey};
pub(crate) mod moment;
pub use moment::*;
pub(crate) mod performers;
pub mod priority;
mod result;
mod scenario;
mod unit;

pub use action::*;
pub use currency_wars_rules::{
    phainon_flame_value, DamagePercent, ImbibitorLunaePath, LineupTrait, SvarogBuild,
};
pub use events::*;
pub use result::*;
pub use scenario::*;
pub use unit::*;
