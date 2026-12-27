//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const P_150101_0: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const P_150103_1: [f64; 12] = [
    0.3, 0.32, 0.34, 0.36, 0.38, 0.4, 0.425, 0.45, 0.475, 0.5, 0.52, 0.54,
];
const P_150104_2: [f64; 12] = [
    0.2, 0.22, 0.24, 0.26, 0.28, 0.3, 0.325, 0.35, 0.375, 0.4, 0.42, 0.44,
];
const P_150104_0: [f64; 12] = [
    0.1, 0.11, 0.12, 0.13, 0.14, 0.15, 0.1625, 0.175, 0.1875, 0.2, 0.21, 0.22,
];
const P_150104_3: [f64; 12] = [
    0.1, 0.11, 0.12, 0.13, 0.14, 0.15, 0.1625, 0.175, 0.1875, 0.2, 0.21, 0.22,
];
const P_150104_1: [f64; 12] = [
    0.24, 0.264, 0.288, 0.312, 0.336, 0.36, 0.39, 0.42, 0.45, 0.48, 0.504, 0.528,
];
const P_150108_0: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const P_150108_1: [f64; 7] = [0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55];
const P_150109_3: [f64; 12] = [
    0.1, 0.11, 0.12, 0.13, 0.14, 0.15, 0.1625, 0.175, 0.1875, 0.2, 0.21, 0.22,
];
const P_150109_4: [f64; 12] = [
    0.05, 0.055, 0.06, 0.065, 0.07, 0.075, 0.08125, 0.0875, 0.09375, 0.1, 0.105, 0.11,
];
const P_150120_1: [f64; 12] = [
    0.25, 0.275, 0.3, 0.325, 0.35, 0.375, 0.40625, 0.4375, 0.46875, 0.5, 0.525, 0.55,
];
const P_150120_0: [f64; 12] = [
    0.125, 0.1375, 0.15, 0.1625, 0.175, 0.1875, 0.203125, 0.21875, 0.234375, 0.25, 0.2625, 0.275,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_energy: f64,
    pub(super) basic_sp_gain: u8,
    pub(super) basic_stance: f64,
    pub(super) basic: f64,
    pub(super) skill_sp_cost: u8,
    pub(super) grand: f64,
    pub(super) max_interactions: f64,
    pub(super) pity: f64,
    pub(super) pool: f64,
    pub(super) ultimate_cost: f64,
    pub(super) ultimate_energy: f64,
    pub(super) ultimate_stance: f64,
    pub(super) ultimate: f64,
    pub(super) ultimate_elation: f64,
    pub(super) ultimate_points: f64,
    pub(super) echo_stance: f64,
    pub(super) echo: f64,
    pub(super) echo_bounce: f64,
    pub(super) echo_splash: f64,
    pub(super) ultimate_echo: f64,
    pub(super) technique: f64,
    pub(super) technique_sp: f64,
    pub(super) enhanced_energy: f64,
    pub(super) enhanced_sp_gain: u8,
    pub(super) enhanced_stance: [f64; 3],
    pub(super) enhanced: f64,
    pub(super) enhanced_splash: f64,
    pub(super) engage_sp_cost: u8,
    pub(super) grand_points: f64,
    pub(super) grand_sp: f64,
    pub(super) increment: f64,
    pub(super) increment_splash: f64,
    pub(super) minor_points: f64,
    pub(super) elation_energy: f64,
    pub(super) elation_stance: [f64; 3],
    pub(super) area: f64,
    pub(super) bounce: f64,
    pub(super) bounces: f64,
    pub(super) thrill: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let i_150101 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let i_150103 = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_150104 = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_150108 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let i_150109 = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 3)) - 1;
    let i_150120 =
        usize::from(b.levels.elation + u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        basic: P_150101_0[i_150101],
        skill_sp_cost: 1,
        grand: 3.0,
        max_interactions: 20.0,
        pity: 7.0,
        pool: 28.0,
        ultimate_cost: 160.0,
        ultimate_energy: 5.0,
        ultimate_stance: 20.0,
        ultimate: P_150103_1[i_150103],
        ultimate_elation: 0.6,
        ultimate_points: 2.0,
        echo_stance: 5.0,
        echo: P_150104_2[i_150104],
        echo_bounce: P_150104_0[i_150104],
        echo_splash: P_150104_3[i_150104],
        ultimate_echo: P_150104_1[i_150104],
        technique: 0.5,
        technique_sp: 2.0,
        enhanced_energy: 40.0,
        enhanced_sp_gain: 1,
        enhanced_stance: [30.0, 0.0, 15.0],
        enhanced: P_150108_0[i_150108],
        enhanced_splash: P_150108_1[i_150108],
        engage_sp_cost: 1,
        grand_points: 2.0,
        grand_sp: 2.0,
        increment: P_150109_3[i_150109],
        increment_splash: P_150109_4[i_150109],
        minor_points: 1.0,
        elation_energy: 5.0,
        elation_stance: [5.0, 20.0, 0.0],
        area: P_150120_1[i_150120],
        bounce: P_150120_0[i_150120],
        bounces: 20.0,
        thrill: 2.0,
    }
}
