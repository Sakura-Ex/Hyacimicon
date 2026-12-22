//! 战斗组装输入和执行结果的公开入口。
mod action;
mod aglaea;
pub use aglaea::*;
/// UnitResult.dynamic_values 中阿格莱雅的剑锋（百分点）与剑舞层数。
pub const AGLAEA_EDGE: &str = "aglaea.edge";
pub const AGLAEA_LAYERS: &str = "aglaea.layers";
/// 主人记录衣匠天赋层数（含离场保留值），在场衣匠记录当前层数。
pub const AGLAEA_SPEED_STACKS: &str = "aglaea.speed_stacks";
/// 敌人身上是否有生效的间隙织线，1 为有，0 为无。
pub const AGLAEA_THREAD: &str = "aglaea.thread";
mod aha_debt;
mod elation_support;
pub use crate::characters::elation::aventurine_sp::AventurineSp;
pub use crate::characters::elation::{silver_wolf_999::SilverWolf999, yao_guang::YaoGuang};
mod elation;
mod enemy_phases;
pub use crate::characters::elation::{aha::*, moment::*};
mod control;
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
mod kafka;
pub use kafka::*;
mod lineup;
pub use crate::currency_wars::twin_dragons::TwinDragonsBuild;
pub use lineup::*;
mod registry;
pub use registry::*;
mod result;
mod scenario;
mod setup;
pub(crate) use setup::{CharacterSetup, TeamLinkSetup};
mod unit;

pub use action::*;
pub use currency_wars_rules::{
    phainon_flame_value, DamagePercent, ImbibitorLunaePath, LineupTrait, SvarogBuild,
};
pub use events::*;
pub use result::*;
pub use scenario::*;
pub use unit::*;
