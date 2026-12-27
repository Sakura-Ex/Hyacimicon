//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const BASIC_BY_LEVEL: [f64; 7] = [0.45, 0.54, 0.63, 0.72, 0.81, 0.9, 0.99];
const ELATION_BASIC_BONUS_BY_LEVEL: [f64; 6] = [0.1, 0.11, 0.12, 0.13, 0.14, 0.15];
const ELATION_BASIC_BY_LEVEL: [f64; 6] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
const ELATION_BASIC_HEAL_BY_LEVEL: [f64; 6] = [0.04, 0.048, 0.055999998, 0.064, 0.072, 0.08];
const ELATION_BASIC_HEAL_FLAT_BY_LEVEL: [f64; 6] = [80.0, 96.0, 112.0, 128.0, 144.0, 160.0];
const ELATION_FOUR_PLUS_BY_LEVEL: [f64; 12] = [
    0.2, 0.22, 0.24, 0.26, 0.28, 0.3, 0.325, 0.35, 0.375, 0.4, 0.42, 0.44,
];
const ELATION_ONE_BY_LEVEL: [f64; 12] = [
    0.05, 0.055, 0.06, 0.065, 0.07, 0.075, 0.08125, 0.0875, 0.09375, 0.1, 0.105, 0.11,
];
const ELATION_THREE_BY_LEVEL: [f64; 12] = [
    0.1, 0.11, 0.12, 0.13, 0.14, 0.15, 0.1625, 0.175, 0.1875, 0.2, 0.21, 0.22,
];
const ELATION_TWO_BY_LEVEL: [f64; 12] = [
    0.075, 0.0825, 0.09, 0.0975, 0.105, 0.1125, 0.121875, 0.13125, 0.140625, 0.15, 0.1575, 0.165,
];
const ENHANCED_BY_LEVEL: [f64; 6] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
const ENHANCED_HEAL_BY_LEVEL: [f64; 6] = [0.04, 0.048, 0.055999998, 0.064, 0.072, 0.08];
const ENHANCED_HEAL_FLAT_BY_LEVEL: [f64; 6] = [80.0, 96.0, 112.0, 128.0, 144.0, 160.0];
const LOW_HP_REDUCTION_BY_LEVEL: [f64; 12] = [
    0.15, 0.165, 0.18, 0.195, 0.21, 0.225, 0.24375, 0.2625, 0.28125, 0.3, 0.315, 0.33,
];
const MODEL_ELATION_BY_LEVEL: [f64; 12] = [
    0.3, 0.33, 0.36, 0.39, 0.42, 0.45, 0.4875, 0.525, 0.5625, 0.6, 0.63, 0.66,
];
const SKILL_HEAL_BY_LEVEL: [f64; 12] = [
    0.06, 0.066, 0.072, 0.078, 0.084, 0.09, 0.0975, 0.105, 0.1125, 0.12, 0.126, 0.132,
];
const SKILL_HEAL_FLAT_BY_LEVEL: [f64; 12] = [
    120.0, 132.0, 144.0, 156.0, 168.0, 180.0, 195.0, 210.0, 225.0, 240.0, 252.0, 264.0,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_energy: f64,
    pub(super) basic_sp_gain: u8,
    pub(super) basic_stance: f64,
    pub(super) basic: f64,
    pub(super) skill_energy: f64,
    pub(super) skill_sp_cost: u8,
    pub(super) skill_banger: f64,
    pub(super) skill_heal: f64,
    pub(super) skill_heal_flat: f64,
    pub(super) ultimate_cost: f64,
    pub(super) ultimate_energy: f64,
    pub(super) advance_one: f64,
    pub(super) advance_three_plus: f64,
    pub(super) advance_two: f64,
    pub(super) extra_turn_banger: f64,
    pub(super) extra_turn_punchlines: f64,
    pub(super) learning_charges: f64,
    pub(super) model_elation: f64,
    pub(super) ultimate_banger: f64,
    pub(super) banger_cap: f64,
    pub(super) block_per_banger: f64,
    pub(super) block_ratio: f64,
    pub(super) low_hp_reduction: f64,
    pub(super) low_hp_threshold: f64,
    pub(super) technique_banger: f64,
    pub(super) technique_charges: f64,
    pub(super) elation_basic_energy: f64,
    pub(super) elation_basic_sp_gain: u8,
    pub(super) elation_basic_stance: f64,
    pub(super) elation_basic: f64,
    pub(super) elation_basic_bonus: f64,
    pub(super) elation_basic_heal: f64,
    pub(super) elation_basic_heal_flat: f64,
    pub(super) enhanced_energy: f64,
    pub(super) enhanced_sp_gain: u8,
    pub(super) enhanced_stance: f64,
    pub(super) enhanced: f64,
    pub(super) enhanced_heal: f64,
    pub(super) enhanced_heal_flat: f64,
    pub(super) elation_energy: f64,
    pub(super) elation_four_plus: f64,
    pub(super) elation_one: f64,
    pub(super) elation_three: f64,
    pub(super) elation_two: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let basic_index = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let skill_index = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 5)) - 1;
    let ultimate_index = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)) - 1;
    let talent_index = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    let basic_elation_basic_index = usize::from(b.levels.basic) - 1;
    let elation_index =
        usize::from(b.levels.elation + u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        basic: BASIC_BY_LEVEL[basic_index],
        skill_energy: 30.0,
        skill_sp_cost: 1,
        skill_banger: 15.0,
        skill_heal: SKILL_HEAL_BY_LEVEL[skill_index],
        skill_heal_flat: SKILL_HEAL_FLAT_BY_LEVEL[skill_index],
        ultimate_cost: 180.0,
        ultimate_energy: 5.0,
        advance_one: 0.1,
        advance_three_plus: 0.3,
        advance_two: 0.15,
        extra_turn_banger: 30.0,
        extra_turn_punchlines: 60.0,
        learning_charges: 3.0,
        model_elation: MODEL_ELATION_BY_LEVEL[ultimate_index],
        ultimate_banger: 20.0,
        banger_cap: 50.0,
        block_per_banger: 200.0,
        block_ratio: 0.6,
        low_hp_reduction: LOW_HP_REDUCTION_BY_LEVEL[talent_index],
        low_hp_threshold: 0.5,
        technique_banger: 20.0,
        technique_charges: 2.0,
        elation_basic_energy: 30.0,
        elation_basic_sp_gain: 1,
        elation_basic_stance: 30.0,
        elation_basic: ELATION_BASIC_BY_LEVEL[basic_elation_basic_index],
        elation_basic_bonus: ELATION_BASIC_BONUS_BY_LEVEL[basic_elation_basic_index],
        elation_basic_heal: ELATION_BASIC_HEAL_BY_LEVEL[basic_elation_basic_index],
        elation_basic_heal_flat: ELATION_BASIC_HEAL_FLAT_BY_LEVEL[basic_elation_basic_index],
        enhanced_energy: 30.0,
        enhanced_sp_gain: 1,
        enhanced_stance: 30.0,
        enhanced: ENHANCED_BY_LEVEL[basic_elation_basic_index],
        enhanced_heal: ENHANCED_HEAL_BY_LEVEL[basic_elation_basic_index],
        enhanced_heal_flat: ENHANCED_HEAL_FLAT_BY_LEVEL[basic_elation_basic_index],
        elation_energy: 5.0,
        elation_four_plus: ELATION_FOUR_PLUS_BY_LEVEL[elation_index],
        elation_one: ELATION_ONE_BY_LEVEL[elation_index],
        elation_three: ELATION_THREE_BY_LEVEL[elation_index],
        elation_two: ELATION_TWO_BY_LEVEL[elation_index],
    }
}
