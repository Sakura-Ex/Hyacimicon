//! 装配时用这些键登记本角色的技能、修饰器和变量。
//! 变量槽号由持有者解释。不同角色可以使用相同的局部槽号。
use crate::content::prelude::*;
pub(crate) const STREAM: ModifierKey = ModifierKey::new("sparxie.stream");
pub(crate) const LOCK: ModifierKey = ModifierKey::new("sparxie.lock");
pub(crate) const THRILL: ModifierKey = ModifierKey::new("sparxie.thrill");
pub(crate) const RES_PEN: ModifierKey = ModifierKey::new("sparxie.res_pen");
pub(crate) const THRILL_CRIT: ModifierKey = ModifierKey::new("sparxie.thrill_crit");
pub(crate) const SAVED_TURNS: ModifierKey = ModifierKey::new("sparxie.saved_turns");
pub(crate) const FAME: ModifierKey = ModifierKey::new("sparxie.fame");
pub(crate) const PENETRATION: ModifierKey = ModifierKey::new("sparxie.penetration");
pub(crate) const GRAND_PRIZE: ModifierKey = ModifierKey::new("sparxie.grand_prize");
pub(crate) const GUARANTEE: ModifierKey = ModifierKey::new("sparxie.guarantee");
pub(crate) const LIMIT: ModifierKey = ModifierKey::new("sparxie.limit");
pub(crate) const SIGNING: ModifierKey = ModifierKey::new("sparxie.signing");
pub(crate) const CRIT: ModifierKey = ModifierKey::new("sparxie.crit");
pub(crate) const BASIC: ActionKey = ActionKey::new("sparxie.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("sparxie.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("sparxie.ultimate");
pub(crate) const ELATION: ActionKey = ActionKey::new("sparxie.elation");
pub(crate) const ENHANCED: ActionKey = ActionKey::new("sparxie.enhanced");
pub(crate) const ENGAGE: ActionKey = ActionKey::new("sparxie.engage");
pub(crate) const MINOR: VariableKey = VariableKey::new(2, "sparxie.minor");
pub(crate) const STREAK: VariableKey = VariableKey::new(3, "sparxie.streak");
pub(crate) const INTERACTIONS: VariableKey = VariableKey::new(0, "sparxie.interactions");
pub(crate) const GRAND: VariableKey = VariableKey::new(1, "sparxie.grand");
