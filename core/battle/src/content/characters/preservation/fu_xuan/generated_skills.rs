//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const DAMAGE_BY_LEVEL: [f64; 12] = [
    0.6, 0.64, 0.68, 0.72, 0.76, 0.8, 0.85, 0.9, 0.95, 1.0, 1.04, 1.08,
];
const HEAL_BY_LEVEL: [f64; 12] = [
    0.8, 0.81, 0.82, 0.83, 0.84, 0.85, 0.8625, 0.875, 0.8875, 0.9, 0.91, 0.92,
];
const REDUCTION_BY_LEVEL: [f64; 12] = [
    0.1, 0.108, 0.116, 0.124, 0.132, 0.14, 0.15, 0.16, 0.17, 0.18, 0.188, 0.196,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) ultimate_stance: f64,
    pub(super) damage: f64,
    pub(super) heal: f64,
    pub(super) reduction: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let ultimate_index = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5)) - 1;
    let talent_index = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 3)) - 1;
    Params {
        ultimate_stance: 20.0,
        damage: DAMAGE_BY_LEVEL[ultimate_index],
        heal: HEAL_BY_LEVEL[talent_index],
        reduction: REDUCTION_BY_LEVEL[talent_index],
    }
}
