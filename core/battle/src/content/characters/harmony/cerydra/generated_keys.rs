//! 角色技能、修饰器和变量的类型化身份。
use crate::content::prelude::*;
/// 对应原始声明 `modifier:MAvatar_Cerydra_00_PointB3`。在本角色的装配代码中通过此常量引用。
pub(crate) const SPEED: ModifierKey = ModifierKey::new("cerydra.speed");
/// 对应原始声明 `modifier:MAvatar_Cerydra_00_Skill02_Target`。在本角色的装配代码中通过此常量引用。
pub(crate) const MERIT: ModifierKey = ModifierKey::new("cerydra.merit");
/// 对应原始声明 `modifier:MAvatar_Cerydra_00_Skill02_Target_Lv2`。在本角色的装配代码中通过此常量引用。
pub(crate) const PEERAGE: ModifierKey = ModifierKey::new("cerydra.peerage");
/// 对应原始声明 `skill:Skill01`。在本角色的装配代码中通过此常量引用。
pub(crate) const BASIC: ActionKey = ActionKey::new("cerydra.basic");
/// 对应原始声明 `skill:Skill02`。在本角色的装配代码中通过此常量引用。
pub(crate) const SKILL: ActionKey = ActionKey::new("cerydra.skill");
/// 对应原始声明 `skill:Skill03`。在本角色的装配代码中通过此常量引用。
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("cerydra.ultimate");
/// 对应原始声明 `variable:-545645004`。在本角色的装配代码中通过此常量引用。
pub(crate) const CHARGE: VariableKey = VariableKey::new(0, "cerydra.charge");
/// 对应原始声明 `variable:33837155`。在本角色的装配代码中通过此常量引用。
pub(crate) const REMAINING: VariableKey = VariableKey::new(1, "cerydra.remaining");
