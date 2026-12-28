//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const P_121703_1: [f64; 12] = [
    0.24, 0.256, 0.272, 0.288, 0.304, 0.32, 0.34, 0.36, 0.38, 0.4, 0.416, 0.432,
];
const P_121703_0: [f64; 12] = [
    0.15, 0.155, 0.16, 0.165, 0.17, 0.175, 0.18125, 0.1875, 0.19375, 0.2, 0.205, 0.21,
];

/// 当前养成下选用的技能参数和各等级通用的固定字段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Params {
    pub(super) basic_energy: f64,
    pub(super) basic_sp_gain: u8,
    pub(super) basic_stance: f64,
    pub(super) skill_energy: f64,
    pub(super) skill_sp_cost: u8,
    pub(super) ultimate_cost: f64,
    pub(super) ultimate_energy: f64,
    pub(super) attack: f64,
    pub(super) attack_turns: f64,
    pub(super) energy_ratio: f64,
    pub(super) cleanses: f64,
    pub(super) low_hp: f64,
    pub(super) maze_attack: f64,
    pub(super) maze_chance: f64,
    pub(super) maze_turns: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let i_121703 = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        skill_energy: 30.0,
        skill_sp_cost: 1,
        ultimate_cost: 140.0,
        ultimate_energy: 5.0,
        attack: P_121703_1[i_121703],
        attack_turns: 2.0,
        energy_ratio: P_121703_0[i_121703],
        cleanses: 6.0,
        low_hp: 0.5,
        maze_attack: 0.25,
        maze_chance: 1.0,
        maze_turns: 2.0,
    }
}
