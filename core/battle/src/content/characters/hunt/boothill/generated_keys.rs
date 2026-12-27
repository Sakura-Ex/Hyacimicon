//! 角色技能、修饰器和变量的类型化身份。
use crate::content::prelude::*;
/// 对应原始声明 `modifier:Avatar_Boothill_00_SkillMazeInLevel/MAvatar_Boothill_00_MazeSkill_Skill02`。在本角色的装配代码中通过此常量引用。
pub(crate) const TECH: ModifierKey = ModifierKey::new("boothill/technique");
/// 对应原始声明 `modifier:MAvatar_Boothill_00_DuelState`。在本角色的装配代码中通过此常量引用。
pub(crate) const DUEL: ModifierKey = ModifierKey::new("boothill/duel");
/// 对应原始声明 `modifier:MAvatar_Boothill_00_DuelTarget`。在本角色的装配代码中通过此常量引用。
pub(crate) const MARK: ModifierKey = ModifierKey::new("boothill/mark");
/// 对应原始声明 `modifier:MAvatar_Boothill_00_Rank02_CD`。在本角色的装配代码中通过此常量引用。
pub(crate) const CD: ModifierKey = ModifierKey::new("boothill/cooldown");
/// 对应原始声明 `modifier:MAvatar_Boothill_00_Rank02_Enhance`。在本角色的装配代码中通过此常量引用。
pub(crate) const E2: ModifierKey = ModifierKey::new("boothill/break_effect");
/// 对应原始声明 `modifier:MAvatar_Boothill_00_Ultra_PhysicalWeakness`。在本角色的装配代码中通过此常量引用。
pub(crate) const WEAK: ModifierKey = ModifierKey::new("boothill/weakness");
/// 对应原始声明 `skill:Skill01`。在本角色的装配代码中通过此常量引用。
pub(crate) const BASIC: ActionKey = ActionKey::new("boothill/basic");
/// 对应原始声明 `skill:Skill02`。在本角色的装配代码中通过此常量引用。
pub(crate) const SKILL: ActionKey = ActionKey::new("boothill/skill");
/// 对应原始声明 `skill:Skill03`。在本角色的装配代码中通过此常量引用。
pub(crate) const ULT: ActionKey = ActionKey::new("boothill/ultimate");
/// 对应原始声明 `skill:Skill11`。在本角色的装配代码中通过此常量引用。
pub(crate) const ENHANCED: ActionKey = ActionKey::new("boothill/enhanced_basic");
/// 对应原始声明 `variable:1798905670`。在本角色的装配代码中通过此常量引用。
pub(crate) const POCKET: VariableKey = VariableKey::new(0, "boothill/pocket");
