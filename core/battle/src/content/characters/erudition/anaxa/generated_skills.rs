//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const P_140501_0: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const P_140502_0: [f64; 12] = [
    0.35, 0.385, 0.42, 0.455, 0.49, 0.525, 0.56875, 0.6125, 0.65625, 0.7, 0.735, 0.77,
];
const P_140503_0: [f64; 12] = [
    0.8, 0.88, 0.96, 1.04, 1.12, 1.2, 1.3, 1.4, 1.5, 1.6, 1.68, 1.76,
];
const P_140504_0: [f64; 12] = [
    0.18, 0.192, 0.204, 0.216, 0.228, 0.24, 0.255, 0.27, 0.285, 0.3, 0.312, 0.324,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic: f64,
    pub(super) skill: f64,
    pub(super) ultimate: f64,
    pub(super) talent: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let i_140501 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let i_140502 = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_140503 = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)) - 1;
    let i_140504 = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    Params {
        basic: P_140501_0[i_140501],
        skill: P_140502_0[i_140502],
        ultimate: P_140503_0[i_140503],
        talent: P_140504_0[i_140504],
    }
}
