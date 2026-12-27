//! 角色技能、修饰器和变量的类型化身份。
use crate::content::prelude::*;
/// 对应原始声明 `modifier:Avatar_Anaxa_00_Skill02_Phase02/MAvatar_Anaxa_00_BPSkill_Buff`。在本角色的装配代码中通过此常量引用。
pub(crate) const ATTACK: ModifierKey = ModifierKey::new("anaxa.attack");
/// 对应原始声明 `modifier:Avatar_Anaxa_00_Skill02_Phase02/M_Anaxa_00_BPSkill_ModifyDamage`。在本角色的装配代码中通过此常量引用。
pub(crate) const BONUS: ModifierKey = ModifierKey::new("anaxa.skill_bonus");
/// 对应原始声明 `modifier:Avatar_Anaxa_00_SkillTree02/MAvatar_Anaxa_00_SkillTree02_SubAll`。在本角色的装配代码中通过此常量引用。
pub(crate) const TEAM: ModifierKey = ModifierKey::new("anaxa.erudition");
/// 对应原始声明 `modifier:MAvatar_Anaxa_00_UltraDebuff`。在本角色的装配代码中通过此常量引用。
pub(crate) const SUBLIMATION: ModifierKey = ModifierKey::new("anaxa.sublimation");
/// 对应原始声明 `skill:Skill01`。在本角色的装配代码中通过此常量引用。
pub(crate) const BASIC: ActionKey = ActionKey::new("anaxa.basic");
/// 对应原始声明 `skill:Skill02`。在本角色的装配代码中通过此常量引用。
pub(crate) const SKILL: ActionKey = ActionKey::new("anaxa.skill");
/// 对应原始声明 `skill:Skill03`。在本角色的装配代码中通过此常量引用。
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("anaxa.ultimate");
