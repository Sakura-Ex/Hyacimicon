//! 战斗组装输入和执行结果的公开入口。
mod action;
pub mod links;
pub use links::LinkSignal;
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
pub mod instances;
mod keys;
pub use keys::VariableKey;
pub use keys::{ActionKey, ModifierKey, TimerKey};
pub(crate) mod moment;
pub use moment::*;
pub mod performers;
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

/// 建场时从已装配的场景恢复规则。运行中的可变状态归各个战斗分支所有。
pub(crate) trait Bindings {
    /// 按登记顺序提供每名参演者的规则。
    fn listeners(&self)
        -> impl Iterator<Item = (&str, performers::registration::Registration<'_>)>;
    /// 核对动作和主人后绑定当前场景内的联动实例。
    fn links(&self, scene: &Scenario) -> Result<links::Links, String>;
}
