//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const BASIC_BY_LEVEL: [f64; 7] = [
    0.25,
    0.30000000000000004,
    0.35000000000000003,
    0.4,
    0.45,
    0.5,
    0.55,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_energy: f64,
    pub(super) basic_sp_gain: u8,
    pub(super) basic_stance: f64,
    pub(super) basic: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let basic_index = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        basic: BASIC_BY_LEVEL[basic_index],
    }
}
