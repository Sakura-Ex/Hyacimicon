//! 装配时用这些键登记本角色的技能、修饰器和变量。
//! 变量槽号由持有者解释。不同角色可以使用相同的局部槽号。
use crate::content::prelude::*;
pub(crate) const HEALING: ModifierKey = ModifierKey::new("bailu.healing");
pub(crate) const BASIC: ActionKey = ActionKey::new("bailu.basic");
