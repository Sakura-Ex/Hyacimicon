//! 角色技能、修饰器和变量的类型化身份。
use crate::content::prelude::*;
pub(crate) const TECH: ModifierKey = ModifierKey::new("boothill/technique");
pub(crate) const DUEL: ModifierKey = ModifierKey::new("boothill/duel");
pub(crate) const MARK: ModifierKey = ModifierKey::new("boothill/mark");
pub(crate) const CD: ModifierKey = ModifierKey::new("boothill/cooldown");
pub(crate) const E2: ModifierKey = ModifierKey::new("boothill/break_effect");
pub(crate) const WEAK: ModifierKey = ModifierKey::new("boothill/weakness");
pub(crate) const BASIC: ActionKey = ActionKey::new("boothill/basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("boothill/skill");
pub(crate) const ULT: ActionKey = ActionKey::new("boothill/ultimate");
pub(crate) const ENHANCED: ActionKey = ActionKey::new("boothill/enhanced_basic");
pub(crate) const POCKET: VariableKey = VariableKey::new(0, "boothill/pocket");
