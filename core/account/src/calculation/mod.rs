//! 通用静态属性和面板计算，调用方提供已选定的角色、光锥和加成。
pub mod attributes;
pub mod panel;
use crate::reference::Element;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 无特殊基础暴击率时使用的数值。
pub const BASE_CRIT_RATE: f64 = 0.05;
/// 角色统一基础暴击伤害。
pub const BASE_CRIT_DAMAGE: f64 = 0.5;

/// 一项属性的基础值及静态加成。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelStat {
    /// 角色和光锥提供的基础值。
    pub base: f64,
    /// 固定加成与百分比加成折算后的增加值。
    pub added: f64,
}

impl PanelStat {
    /// 读取基础值与加成之和。
    pub fn total(&self) -> f64 {
        self.base + self.added
    }
}

/// 静态来源已计入的角色面板，供后续加入局内因素。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterPanel {
    /// 面板生命。
    pub hp: PanelStat,
    /// 面板攻击。
    pub attack: PanelStat,
    /// 面板防御。
    pub defense: PanelStat,
    /// 面板速度。
    pub speed: PanelStat,
    /// 嘲讽值。
    pub aggro: f64,
    /// 暴击率。
    pub crit_rate: f64,
    /// 暴击伤害。
    pub crit_damage: f64,
    /// 效果命中。
    pub effect_hit_rate: f64,
    /// 效果抵抗。
    pub effect_resistance: f64,
    /// 击破特攻。
    pub break_effect: f64,
    /// 能量恢复效率，以 1 为基础值。
    pub energy_regeneration_rate: f64,
    /// 治疗量加成。
    pub outgoing_healing_boost: f64,
    /// 受到治疗量加成。
    pub incoming_healing_boost: f64,
    /// 全属性伤害加成。
    pub all_damage_boost: f64,
    /// 各属性伤害加成。
    pub elemental_damage_boost: BTreeMap<Element, f64>,
    /// 欢愉度。
    pub elation: f64,
}
