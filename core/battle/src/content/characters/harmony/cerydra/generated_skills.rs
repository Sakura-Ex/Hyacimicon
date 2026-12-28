//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const ADDITIONAL_BY_LEVEL: [f64; 12] = [
    0.3, 0.33, 0.36, 0.39, 0.42, 0.45, 0.4875, 0.525, 0.5625, 0.6, 0.63, 0.66,
];
const ATTACK_BY_LEVEL: [f64; 12] = [
    0.18, 0.186, 0.192, 0.198, 0.204, 0.21, 0.2175, 0.225, 0.2325, 0.24, 0.246, 0.252,
];
const BASIC_BY_LEVEL: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const CRIT_BY_LEVEL: [f64; 12] = [
    0.36, 0.396, 0.432, 0.468, 0.504, 0.54, 0.585, 0.63, 0.675, 0.72, 0.756, 0.792,
];
const PEN_BY_LEVEL: [f64; 12] = [
    0.08, 0.082, 0.084, 0.086, 0.088, 0.09, 0.0925, 0.095, 0.0975, 0.1, 0.102, 0.104,
];
const ULTIMATE_BY_LEVEL: [f64; 12] = [
    1.44, 1.536, 1.632, 1.728, 1.824, 1.92, 2.04, 2.16, 2.28, 2.4, 2.496, 2.592,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_energy: f64,
    pub(super) basic_sp_gain: u8,
    pub(super) basic_stance: f64,
    pub(super) basic: f64,
    pub(super) skill_sp_cost: u8,
    pub(super) crit: f64,
    pub(super) pen: f64,
    pub(super) ultimate: f64,
    pub(super) additional: f64,
    pub(super) attack: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let basic_index = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let skill_index = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 3)) - 1;
    let ultimate_index = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5)) - 1;
    let talent_index = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        basic: BASIC_BY_LEVEL[basic_index],
        skill_sp_cost: 1,
        crit: CRIT_BY_LEVEL[skill_index],
        pen: PEN_BY_LEVEL[skill_index],
        ultimate: ULTIMATE_BY_LEVEL[ultimate_index],
        additional: ADDITIONAL_BY_LEVEL[talent_index],
        attack: ATTACK_BY_LEVEL[talent_index],
    }
}
