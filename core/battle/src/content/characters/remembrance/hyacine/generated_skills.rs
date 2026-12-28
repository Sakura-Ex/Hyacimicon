//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const SKILL_HEAL_FLAT_BY_LEVEL: [f64; 12] = [
    40.0, 64.0, 82.0, 100.0, 112.0, 124.0, 133.0, 142.0, 151.0, 160.0, 169.0, 178.0,
];
const SKILL_ICA_HEAL_FLAT_BY_LEVEL: [f64; 12] = [
    50.0, 80.0, 102.5, 125.0, 140.0, 155.0, 166.25, 177.5, 188.75, 200.0, 211.25, 222.5,
];
const SUNNY_HP_FLAT_BY_LEVEL: [f64; 12] = [
    150.0, 240.0, 307.5, 375.0, 420.0, 465.0, 498.75, 532.5, 566.25, 600.0, 633.75, 667.5,
];
const SUNNY_HP_RATIO_BY_LEVEL: [f64; 12] = [
    0.15, 0.165, 0.18, 0.195, 0.21, 0.225, 0.24375, 0.2625, 0.28125, 0.3, 0.315, 0.33,
];
const TALENT_DAMAGE_BONUS_BY_LEVEL: [f64; 12] = [
    0.4, 0.44, 0.48, 0.52, 0.56, 0.6, 0.65, 0.7, 0.75, 0.8, 0.84, 0.88,
];
const ULTIMATE_HEAL_FLAT_BY_LEVEL: [f64; 12] = [
    50.0, 80.0, 102.5, 125.0, 140.0, 155.0, 166.25, 177.5, 188.75, 200.0, 211.25, 222.5,
];
const ULTIMATE_ICA_HEAL_FLAT_BY_LEVEL: [f64; 12] = [
    60.0, 96.0, 123.0, 150.0, 168.0, 186.0, 199.5, 213.0, 226.5, 240.0, 253.5, 267.0,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) skill_heal_flat: f64,
    pub(super) skill_ica_heal_flat: f64,
    pub(super) sunny_hp_flat: f64,
    pub(super) sunny_hp_ratio: f64,
    pub(super) ultimate_heal_flat: f64,
    pub(super) ultimate_ica_heal_flat: f64,
    pub(super) talent_damage_bonus: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let skill_index = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 5)) - 1;
    let ultimate_index = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)) - 1;
    let talent_index = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    Params {
        skill_heal_flat: SKILL_HEAL_FLAT_BY_LEVEL[skill_index],
        skill_ica_heal_flat: SKILL_ICA_HEAL_FLAT_BY_LEVEL[skill_index],
        sunny_hp_flat: SUNNY_HP_FLAT_BY_LEVEL[ultimate_index],
        sunny_hp_ratio: SUNNY_HP_RATIO_BY_LEVEL[ultimate_index],
        ultimate_heal_flat: ULTIMATE_HEAL_FLAT_BY_LEVEL[ultimate_index],
        ultimate_ica_heal_flat: ULTIMATE_ICA_HEAL_FLAT_BY_LEVEL[ultimate_index],
        talent_damage_bonus: TALENT_DAMAGE_BONUS_BY_LEVEL[talent_index],
    }
}
