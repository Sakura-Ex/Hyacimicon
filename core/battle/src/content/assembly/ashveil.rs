//! 本体和货币战争后台共用观测名称，供调用方读取动作、状态与角色变量。
use crate::content::characters::hunt::ashveil;

/// 不死途战技的场景与回放键名。
pub const ASHVEIL_SKILL: &str = ashveil::SKILL.name();
/// 不死途终结技的场景与回放键名。
pub const ASHVEIL_ULTIMATE: &str = ashveil::ULTIMATE.name();
/// 不死途普通追击的场景与回放键名。
pub const ASHVEIL_FOLLOW_UP: &str = ashveil::FOLLOW_UP.name();
/// 不死途强化追击的场景与回放键名。
pub const ASHVEIL_ENHANCED_FOLLOW_UP: &str = ashveil::ENHANCED_FOLLOW_UP.name();
/// 不死途饲饵标记的场景与回放键名。
pub const ASHVEIL_BAIT: &str = ashveil::BAIT.name();
/// 不死途天赋充能的场景与回放键名。
pub const ASHVEIL_CHARGE: &str = ashveil::CHARGE.name();
/// 不死途婪酣层数的场景与回放键名。
pub const ASHVEIL_GLUTTONY: &str = ashveil::GLUTTONY.name();
