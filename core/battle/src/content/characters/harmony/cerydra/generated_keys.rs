//! 角色技能、修饰器和变量的类型化身份。
use crate::content::prelude::*;
pub(crate) const SPEED: ModifierKey = ModifierKey::new("cerydra.speed");
pub(crate) const MERIT: ModifierKey = ModifierKey::new("cerydra.merit");
pub(crate) const PEERAGE: ModifierKey = ModifierKey::new("cerydra.peerage");
pub(crate) const BASIC: ActionKey = ActionKey::new("cerydra.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("cerydra.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("cerydra.ultimate");
pub(crate) const CHARGE: VariableKey = VariableKey::new(0, "cerydra.charge");
pub(crate) const REMAINING: VariableKey = VariableKey::new(1, "cerydra.remaining");
