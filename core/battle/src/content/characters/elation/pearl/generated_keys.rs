//! 装配时用这些键登记本角色的技能、修饰器和变量。
//! 变量槽号由持有者解释。不同角色可以使用相同的局部槽号。
use crate::content::prelude::*;
pub(crate) const LOW_HP_GUARD: ModifierKey = ModifierKey::new("pearl.low_hp_guard");
pub(crate) const DEFENSE_ELATION: ModifierKey = ModifierKey::new("pearl.defense_elation");
pub(crate) const DEFENSE_HEALING: ModifierKey = ModifierKey::new("pearl.defense_healing");
pub(crate) const EFFECT_RESISTANCE: ModifierKey = ModifierKey::new("pearl.effect_resistance");
pub(crate) const ENERGY_REFUND: ModifierKey = ModifierKey::new("pearl.energy_refund");
pub(crate) const RES_PEN: ModifierKey = ModifierKey::new("pearl.res_pen");
pub(crate) const DEEP_LEARNING: ModifierKey = ModifierKey::new("pearl.deep_learning");
pub(crate) const MODEL_BONUS_DAMAGE: ModifierKey = ModifierKey::new("pearl.model_bonus_damage");
pub(crate) const ELATION_MODEL: ModifierKey = ModifierKey::new("pearl.elation_model");
pub(crate) const OTHER_MODEL: ModifierKey = ModifierKey::new("pearl.other_model");
pub(crate) const MODEL: ModifierKey = ModifierKey::new("pearl.model");
pub(crate) const NEXT_ATTACK: ModifierKey = ModifierKey::new("pearl.next_attack");
pub(crate) const BASIC: ActionKey = ActionKey::new("pearl.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("pearl.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("pearl.ultimate");
pub(crate) const ELATION: ActionKey = ActionKey::new("pearl.elation");
pub(crate) const ELATION_BASIC: ActionKey = ActionKey::new("pearl.elation_basic");
pub(crate) const ENHANCED: ActionKey = ActionKey::new("pearl.enhanced");
pub(crate) const RESCUES_LEFT: VariableKey = VariableKey::new(1, "pearl.rescues_left");
pub(crate) const CHARGES: VariableKey = VariableKey::new(0, "pearl.charges");
