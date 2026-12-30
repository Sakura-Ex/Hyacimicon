//! 战斗组装输入和执行结果的公开入口。
//!
//! # 从一条被动规则开始
//!
//! 1. 在 [`Scenario`] 中准备参战单位，把共用规则放进 [`Mechanics`]。
//!    [`crate::engine::BattleSession`] 提供从零创建场景和分支试算的完整示例。
//! 2. 用 [`Action`] 声明费用和效果。用 [`TargetPattern`] 组织常用范围，
//!    用 [`TargetSelection`] 设置排序和人数。[`Target`] 说明各个效果如何取得单位。
//! 3. 逐击响应可在 [`BattleEvent::Hit`] 登记 [`Trigger`]。等待资源或行动权限就绪时，
//!    参见 [`PersistentListener`]。
//! 4. 用 [`crate::variables!`] 登记跨次保留的值。把 [`crate::expression::Expression`]
//!    交给效果或 [`crate::modifiers::PropertyChange`]，由使用位置决定何时求值。
//!
//! 队友受击时，监听器可以给另一名队员加攻。[`Target::EventTarget`] 指受击者，
//! [`Target::SelfUnit`] 指当前效果执行者，[`Target::ContextTarget`] 可指逐人选出的受益者。
//! 跨回调查看单位身份和生命状态见 [`UnitId`] 与 [`UnitLifeState`]。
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
pub(crate) mod identity;
pub use formation::*;
mod keys;
pub use keys::VariableKey;
pub use keys::{ActionKey, ModifierKey, TimerKey};
pub(crate) mod moment;
pub use moment::*;
pub mod performers;
pub mod priority;
mod profiles;
pub use profiles::*;
mod resource;
pub use resource::*;
mod result;
mod scenario;
pub mod script;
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
    /// 按场景中的单位和动作类型绑定施放期间的面板权限。
    fn input_permission(&self, _actor: UnitId, _kind: ActionKind) -> InputPermission {
        InputPermission::Open
    }

    /// 按登记顺序提供每名参演者的规则。
    fn listeners(
        &self,
    ) -> impl Iterator<Item = (UnitId, performers::registration::Registration<'_>)>;
    /// 核对动作和主人后绑定当前场景内的联动实例。
    fn links(&self, scene: &Scenario) -> Result<links::Links, String>;
}
