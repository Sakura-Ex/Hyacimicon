//! 装配时用这些键登记本角色的技能、修饰器和变量。
//! 变量槽号由持有者解释。不同角色可以使用相同的局部槽号。
use crate::content::prelude::*;
pub(crate) const ENDURANCE: ModifierKey = ModifierKey::new("evernight.endurance");
pub(crate) const E1: ModifierKey = ModifierKey::new("evernight.e1");
pub(crate) const TALENT: ModifierKey = ModifierKey::new("evernight.talent");
pub(crate) const TRACE_CRIT: ModifierKey = ModifierKey::new("evernight.trace_crit");
pub(crate) const TRACES: ModifierKey = ModifierKey::new("evernight.traces");
pub(crate) const E2_CRIT: ModifierKey = ModifierKey::new("evernight.e2_crit");
pub(crate) const E4: ModifierKey = ModifierKey::new("evernight.e4");
pub(crate) const E6: ModifierKey = ModifierKey::new("evernight.e6");
pub(crate) const LAST_TARGET: ModifierKey = ModifierKey::new("evernight.last_target");
pub(crate) const MOONLIGHT: ModifierKey = ModifierKey::new("evernight.moonlight");
pub(crate) const SPRITE_CRIT: ModifierKey = ModifierKey::new("evernight.sprite_crit");
pub(crate) const DAWN: ModifierKey = ModifierKey::new("evernight.dawn");
pub(crate) const PRESENT: ModifierKey = ModifierKey::new("evernight.present");
pub(crate) const DARKEST: ModifierKey = ModifierKey::new("evernight.darkest");
pub(crate) const DARK_POWER: ModifierKey = ModifierKey::new("evernight.dark_power");
pub(crate) const VULNERABILITY: ModifierKey = ModifierKey::new("evernight.vulnerability");
pub(crate) const CHARGE: ModifierKey = ModifierKey::new("evernight.charge");
pub(crate) const BASIC: ActionKey = ActionKey::new("evernight.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("evernight.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("evernight.ultimate");
pub(crate) const REFRESH: ActionKey = ActionKey::new("evernight.refresh");
pub(crate) const SPENT: VariableKey = VariableKey::new(1, "evernight.spent");
pub(crate) const EXTRA_CRIT: VariableKey = VariableKey::new(2, "evernight.extra_crit");
pub(crate) const MEMORIA: VariableKey = VariableKey::new(0, "evernight.memoria");
