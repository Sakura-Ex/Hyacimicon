//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const BASIC_BY_LEVEL: [f64; 7] = [
    0.5,
    0.6000000000000001,
    0.7000000000000001,
    0.8,
    0.9,
    1.0,
    1.1,
];
const CRIT_TAKEN_BY_LEVEL: [f64; 12] = [
    0.09, 0.096, 0.102, 0.108, 0.114, 0.12, 0.1275, 0.135, 0.1425, 0.15, 0.156, 0.162,
];
const EFF_RES_BY_LEVEL: [f64; 12] = [
    0.25, 0.275, 0.3, 0.325, 0.35, 0.375, 0.40625, 0.4375, 0.46875, 0.5, 0.525, 0.55,
];
const SHIELD_FLAT_BY_LEVEL: [f64; 12] = [
    80.0, 128.0, 164.0, 200.0, 224.0, 248.0, 266.0, 284.0, 302.0, 320.0, 338.0, 356.0,
];
const SHIELD_RATIO_BY_LEVEL: [f64; 12] = [
    0.16, 0.17, 0.18, 0.19, 0.2, 0.208, 0.216, 0.224, 0.232, 0.24, 0.248, 0.256,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_energy: f64,
    pub(super) basic_sp_gain: u8,
    pub(super) basic_stance: f64,
    pub(super) basic: f64,
    pub(super) skill_energy: f64,
    pub(super) shield_flat: f64,
    pub(super) shield_ratio: f64,
    pub(super) ult_cost: f64,
    pub(super) ult_energy: f64,
    pub(super) ult_stance: f64,
    pub(super) crit_taken: f64,
    pub(super) eff_res: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let basic_index = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let skill_index = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 5)) - 1;
    let ultimate_index = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)) - 1;
    let talent_index = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        basic: BASIC_BY_LEVEL[basic_index],
        skill_energy: 30.0,
        shield_flat: SHIELD_FLAT_BY_LEVEL[skill_index],
        shield_ratio: SHIELD_RATIO_BY_LEVEL[skill_index],
        ult_cost: 110.0,
        ult_energy: 5.0,
        ult_stance: 30.0,
        crit_taken: CRIT_TAKEN_BY_LEVEL[ultimate_index],
        eff_res: EFF_RES_BY_LEVEL[talent_index],
    }
}
