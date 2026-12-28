//! 丹恒·腾荒与昔涟共享的同袍标记和祝福状态。

use crate::content::prelude::{ModifierKey, VariableKey};

/// 腾荒施加在当前同袍身上的标记，昔涟据此选择祝福受益者。
pub(crate) const BOND: ModifierKey = ModifierKey::new("twin_dragons.comrade");
/// 昔涟为同袍提供的增伤，腾荒更换同袍时转移此效果。
pub(crate) const EARTH: ModifierKey = ModifierKey::new("cyrene.earth");

/// 腾荒是否持有昔涟的祝福。槽 0、1 分别用于龙灵部署和双龙吟充能。
pub(crate) const EARTH_ACTIVE: VariableKey = VariableKey::new(2, "cyrene.earth_active");
/// 龙灵还能触发的护盾附伤次数，由腾荒记录。
pub(crate) const DRAGON: VariableKey = VariableKey::new(3, "cyrene.dragon");
/// 龙灵下次行动的护盾强化标记，由腾荒记录。
pub(crate) const DRAGON_SHIELD: VariableKey = VariableKey::new(4, "cyrene.dragon_shield");

/// 护盾附伤倍率写入各前台候选人的面板，按共享名称读取，避免占用角色私有槽。
pub(crate) const SHIELD_RATIO: &str = "cyrene.shield_ratio";
