//! 在 [`Scenario`] 中组装单场输入，运行后从 [`BattleResult`] 读取战果。
//!
//! 1. 按 [`Scenario::validate_declared_order`] 为每个实例分配 [`UnitId`]。
//!    在 [`Unit::actions`] 登记 [`Action`]，按结算顺序排列 [`Action::effects`]。
//!    完整建场与分支试算见 [`crate::engine::BattleSession`]。
//! 2. 用 [`TargetPattern::with_effects`] 声明单体、扩散或群体。需要筛选和排序时用 [`TargetSelection`]。
//!    [`Target::AbilityTarget`] 指技能主目标，[`Target::ContextTarget`] 指当前接收者。
//!    省略点名时的评分见 [`Mechanics::automatic_actions`]。
//! 3. 在 [`Mechanics`] 配置资源、状态和监听器。用 [`Resource::read`] 查询余额，
//!    用 [`Effect::ChangeResource`] 写入并[读取结果](ResourceChangeField::read)。
//!    状态的施加、叠层和移除见 [`crate::modifiers`]。
//! 4. 在 [`BattleEvent`] 发生时响应，用 [`Mechanics::register_trigger`] 登记 [`Trigger`]。
//!    需要等到满足条件再申请动作时，用 [`PersistentListener`]。
//!
//! 例如队友受击时，监听 [`BattleEvent::Hit`]，通过 [`Target::EventTarget`] 取得受击者。
//! [`Target::SelfUnit`] 指监听效果的执行者。跨回调判断单位是否仍在场见 [`UnitLifeState`]。
mod action;
mod outcome;
pub use outcome::*;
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
mod scheduled;
pub use scheduled::{EventActors, EventInstance, EventRetiming, EventSelector};
mod skill;
pub use skill::SkillOverride;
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
