//! 战斗组装输入和执行结果的公开入口。
mod action;
mod control;
mod enemy_phases;
pub use control::*;
mod currency_wars;
pub use currency_wars::*;
/// 持续生效的基础连击概率。
pub const CURRENCY_WARS_BASE_COMBO_RATE: &str = "currency_wars.base_combo_rate";
/// 额外连击概率，成功触发后清零。
pub const CURRENCY_WARS_COMBO_RATE: &str = "currency_wars.combo_rate";
mod events;
mod formation;
pub use formation::*;
pub mod priority;
mod result;
mod scenario;
mod unit;

pub use action::*;
pub use currency_wars_rules::{DamagePercent, LineupTrait};
pub use events::*;
pub use result::*;
pub use scenario::*;
pub use unit::*;
