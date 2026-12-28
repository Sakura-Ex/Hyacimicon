//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const P_131501_0: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const P_131502_0: [f64; 12] = [
    0.15, 0.165, 0.18, 0.195, 0.21, 0.225, 0.24375, 0.2625, 0.28125, 0.3, 0.315, 0.33,
];
const P_131503_1: [f64; 12] = [
    0.3, 0.31, 0.32, 0.33, 0.34, 0.35, 0.3625, 0.375, 0.3875, 0.4, 0.41, 0.42,
];
const P_131503_0: [f64; 12] = [
    2.4, 2.56, 2.72, 2.88, 3.04, 3.2, 3.4, 3.6, 3.8, 4.0, 4.16, 4.32,
];
const P_131504_0: [f64; 12] = [
    0.35, 0.385, 0.42, 0.455, 0.49, 0.525, 0.56875, 0.6125, 0.65625, 0.7, 0.735, 0.77,
];
const P_131504_1: [f64; 12] = [
    0.6, 0.66, 0.72, 0.78, 0.84, 0.9, 0.975, 1.05, 1.125, 1.2, 1.26, 1.32,
];
const P_131504_2: [f64; 12] = [
    0.85, 0.935, 1.02, 1.105, 1.19, 1.275, 1.38125, 1.4875, 1.59375, 1.7, 1.785, 1.87,
];
const P_131508_0: [f64; 7] = [1.1, 1.32, 1.54, 1.76, 1.98, 2.2, 2.42];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic: f64,
    pub(super) self_vulnerability: f64,
    pub(super) vulnerability: f64,
    pub(super) delay: f64,
    pub(super) ultimate: f64,
    pub(super) talent_1: f64,
    pub(super) talent_2: f64,
    pub(super) talent_3: f64,
    pub(super) enhanced: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let i_131501 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let i_131502 = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_131503 = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)) - 1;
    let i_131504 = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_131508 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    Params {
        basic: P_131501_0[i_131501],
        self_vulnerability: 0.15,
        vulnerability: P_131502_0[i_131502],
        delay: P_131503_1[i_131503],
        ultimate: P_131503_0[i_131503],
        talent_1: P_131504_0[i_131504],
        talent_2: P_131504_1[i_131504],
        talent_3: P_131504_2[i_131504],
        enhanced: P_131508_0[i_131508],
    }
}
