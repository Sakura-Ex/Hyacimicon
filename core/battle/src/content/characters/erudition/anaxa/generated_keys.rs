//! 装配时用这些键登记本角色的技能、修饰器和变量。
//! 变量槽号由持有者解释。不同角色可以使用相同的局部槽号。
use crate::content::prelude::*;
pub(crate) const ATTACK: ModifierKey = ModifierKey::new("anaxa.attack");
pub(crate) const BONUS: ModifierKey = ModifierKey::new("anaxa.skill_bonus");
pub(crate) const TEAM: ModifierKey = ModifierKey::new("anaxa.erudition");
pub(crate) const SUBLIMATION: ModifierKey = ModifierKey::new("anaxa.sublimation");
pub(crate) const BASIC: ActionKey = ActionKey::new("anaxa.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("anaxa.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("anaxa.ultimate");
