//! 装配时用这些键登记本角色的技能、修饰器和变量。
//! 变量槽号由持有者解释。不同角色可以使用相同的局部槽号。
use crate::content::prelude::*;
pub(crate) const FATIGUE: ModifierKey = ModifierKey::new("huohuo.fatigue");
pub(crate) const SPEED: ModifierKey = ModifierKey::new("huohuo.speed");
pub(crate) const DAMAGE: ModifierKey = ModifierKey::new("huohuo.damage");
pub(crate) const ATTACK: ModifierKey = ModifierKey::new("huohuo.attack");
pub(crate) const BASIC: ActionKey = ActionKey::new("huohuo.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("huohuo.skill");
pub(crate) const ULT: ActionKey = ActionKey::new("huohuo.ultimate");
pub(crate) const CLEANSES: VariableKey = VariableKey::new(1, "huohuo.cleanses");
pub(crate) const TURNS: VariableKey = VariableKey::new(0, "huohuo.divine_turns");
pub(crate) const SAVES: VariableKey = VariableKey::new(2, "huohuo.saves");
