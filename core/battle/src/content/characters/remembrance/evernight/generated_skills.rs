//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const P_141301_0: [f64; 7] = [0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55];
const P_141302_0: [f64; 12] = [
    0.12, 0.132, 0.144, 0.156, 0.168, 0.18, 0.195, 0.21, 0.225, 0.24, 0.252, 0.264,
];
const P_141303_2: [f64; 12] = [
    0.3, 0.33, 0.36, 0.39, 0.42, 0.45, 0.4875, 0.525, 0.5625, 0.6, 0.63, 0.66,
];
const P_141303_0: [f64; 12] = [
    1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.625, 1.75, 1.875, 2.0, 2.1, 2.2,
];
const P_141303_3: [f64; 12] = [
    0.15, 0.165, 0.18, 0.195, 0.21, 0.225, 0.24375, 0.2625, 0.28125, 0.3, 0.315, 0.33,
];
const P_141304_1: [f64; 12] = [
    0.3, 0.33, 0.36, 0.39, 0.42, 0.45, 0.4875, 0.525, 0.5625, 0.6, 0.63, 0.66,
];
const P_1141301_0: [f64; 7] = [0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55];
const P_1141301_1: [f64; 7] = [0.05, 0.06, 0.07, 0.08, 0.09, 0.1, 0.11];
const P_1141303_0: [f64; 7] = [0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55];
const P_1141307_0: [f64; 7] = [0.06, 0.072, 0.084, 0.096, 0.108, 0.12, 0.132];
const P_1141307_1: [f64; 7] = [0.03, 0.036, 0.042, 0.048, 0.054, 0.06, 0.066];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_break: f64,
    pub(super) basic_energy: f64,
    pub(super) basic_sp: u8,
    pub(super) basic: f64,
    pub(super) skill_energy: f64,
    pub(super) dark_gain: f64,
    pub(super) restore: f64,
    pub(super) skill: f64,
    pub(super) skill_cost: f64,
    pub(super) skill_gain: f64,
    pub(super) skill_turns: f64,
    pub(super) ultimate_break: f64,
    pub(super) ultimate_cost: f64,
    pub(super) ultimate_energy: f64,
    pub(super) charges: f64,
    pub(super) damage_bonus: f64,
    pub(super) ultimate: f64,
    pub(super) vulnerability: f64,
    pub(super) hp_gain: f64,
    pub(super) hp_ratio: f64,
    pub(super) speed: f64,
    pub(super) talent: f64,
    pub(super) talent_turns: f64,
    pub(super) threshold: f64,
    pub(super) technique_gain: f64,
    pub(super) normal_break: f64,
    pub(super) normal_energy: f64,
    pub(super) normal: f64,
    pub(super) normal_bonus: f64,
    pub(super) normal_gain: f64,
    pub(super) step: f64,
    pub(super) aggro: f64,
    pub(super) aura: f64,
    pub(super) haste: f64,
    pub(super) haste_cap: f64,
    pub(super) haste_per_point: f64,
    pub(super) burst_break: [f64; 3],
    pub(super) burst_energy: f64,
    pub(super) burst: f64,
    pub(super) splash: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let i_141301 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let i_141302 = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 3)) - 1;
    let i_141303 = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_141304 = usize::from(b.levels.talent + 2 * u8::from(b.eidolons >= 5)) - 1;
    let i_1141301 = usize::from(b.levels.memosprite_skill + u8::from(b.eidolons >= 5)) - 1;
    let i_1141303 = usize::from(b.levels.memosprite_talent + u8::from(b.eidolons >= 3)) - 1;
    let i_1141307 = usize::from(b.levels.memosprite_skill + u8::from(b.eidolons >= 5)) - 1;
    Params {
        basic_break: 10.0,
        basic_energy: 20.0,
        basic_sp: 1,
        basic: P_141301_0[i_141301],
        skill_energy: 30.0,
        dark_gain: 12.0,
        restore: 0.5,
        skill: P_141302_0[i_141302],
        skill_cost: 0.1,
        skill_gain: 2.0,
        skill_turns: 2.0,
        ultimate_break: 30.0,
        ultimate_cost: 240.0,
        ultimate_energy: 5.0,
        charges: 2.0,
        damage_bonus: P_141303_2[i_141303],
        ultimate: P_141303_0[i_141303],
        vulnerability: P_141303_3[i_141303],
        hp_gain: 2.0,
        hp_ratio: 0.5,
        speed: 160.0,
        talent: P_141304_1[i_141304],
        talent_turns: 2.0,
        threshold: 16.0,
        technique_gain: 1.0,
        normal_break: 10.0,
        normal_energy: 20.0,
        normal: P_1141301_0[i_1141301],
        normal_bonus: P_1141301_1[i_1141301],
        normal_gain: 1.0,
        step: 4.0,
        aggro: 3.0,
        aura: P_1141303_0[i_1141303],
        haste: 0.1,
        haste_cap: 40.0,
        haste_per_point: 0.01,
        burst_break: [90.0, 60.0, 0.0],
        burst_energy: 10.0,
        burst: P_1141307_0[i_1141307],
        splash: P_1141307_1[i_1141307],
    }
}
