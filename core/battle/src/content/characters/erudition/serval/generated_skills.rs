//! 在角色组装时按养成等级和星魂解析技能参数。
use crate::content::CharacterBuild;
const P_110301_0: [f64; 7] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1];
const P_110302_4: [f64; 12] = [
    0.4, 0.44, 0.48, 0.52, 0.56, 0.62, 0.7, 0.8, 0.92, 1.04, 1.092, 1.144,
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
    pub(super) skill_stance: [f64; 3],
    pub(super) shock_chance: f64,
    pub(super) shock_ratio: f64,
    pub(super) shock_turns: f64,
    pub(super) ultimate_cost: f64,
    pub(super) ultimate_energy: f64,
    pub(super) ultimate_stance: f64,
    pub(super) extend_turns: f64,
    pub(super) maze_chance: f64,
    pub(super) maze_hit: f64,
    pub(super) maze_shock: f64,
    pub(super) maze_turns: f64,
}
/// 按每个技能的加级规则读取参数。传入的养成等级须已经过整队组装校验。
pub(super) fn resolve(b: &CharacterBuild) -> Params {
    let i_110301 = usize::from(b.levels.basic + u8::from(b.eidolons >= 3)) - 1;
    let i_110302 = usize::from(b.levels.skill + 2 * u8::from(b.eidolons >= 3)) - 1;
    Params {
        basic_energy: 20.0,
        basic_sp_gain: 1,
        basic_stance: 10.0,
        basic: P_110301_0[i_110301],
        skill_energy: 30.0,
        skill_sp_cost: 1,
        skill_stance: [60.0, 0.0, 30.0],
        shock_chance: 0.8,
        shock_ratio: P_110302_4[i_110302],
        shock_turns: 2.0,
        ultimate_cost: 100.0,
        ultimate_energy: 5.0,
        ultimate_stance: 20.0,
        extend_turns: 2.0,
        maze_chance: 1.0,
        maze_hit: 0.5,
        maze_shock: 0.5,
        maze_turns: 3.0,
    }
}
