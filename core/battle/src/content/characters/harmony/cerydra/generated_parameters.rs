//! 刻律德菈的养成倍率与 S2 星级参数。由 `battle-codegen generate avatar` 生成。
use crate::content::characters::skill_growth_steps as growth;
use crate::content::CharacterBuild;

pub(crate) const E1_MERIT: f64 = 0.16;
pub(crate) const E1_PEERAGE: f64 = 0.2;
pub(crate) const E1_ENERGY: f64 = 2.0;
pub(crate) const E2_MERIT: f64 = 0.4;
pub(crate) const E2_SUPPORT: f64 = 1.6;
pub(crate) const BACK_E3_AMP: f64 = 0.03;
pub(crate) const E4_ULTIMATE: f64 = 2.4;
pub(crate) const BACK_E4_DAMAGE: f64 = 0.25;
pub(crate) const BACK_E5_AMP: f64 = 0.03;
pub(crate) const E6_PEN: f64 = 0.2;
pub(crate) const E6_ADDITIONAL: f64 = 3.0;

/// 本体技能倍率，星魂提供的等级已计入，额外伤害由对应技能结算。
pub(crate) struct Base {
    pub(crate) basic: f64,
    pub(crate) ultimate: f64,
    pub(crate) crit: f64,
    pub(crate) pen: f64,
    pub(crate) attack: f64,
    pub(crate) additional: f64,
}

/// 根据星魂加级前的技能等级计算本场本体参数。
pub(crate) fn base(b: &CharacterBuild) -> Base {
    let basic = b.levels.basic + if b.eidolons >= 3 { 1 } else { 0 };
    let skill = growth(b.levels.skill + if b.eidolons >= 3 { 2 } else { 0 });
    let ultimate = growth(b.levels.ultimate + if b.eidolons >= 5 { 2 } else { 0 });
    let talent = growth(b.levels.talent + if b.eidolons >= 5 { 2 } else { 0 });

    Base {
        basic: 0.4 + 0.1 * f64::from(basic),
        crit: 0.36 + 0.036 * skill,
        pen: 0.08 + 0.002 * skill,
        ultimate: 1.44 + 0.096 * ultimate,
        attack: 0.18 + 0.006 * talent,
        additional: 0.3 + 0.03 * talent,
    }
}

#[derive(Clone, Copy)]
/// S2 星级面板及后台技能倍率。军功暴伤在安装时另计身高加成。
pub(crate) struct Season {
    pub(crate) power: f64,
    pub(crate) combo_rate: f64,
    pub(crate) speed: f64,
    pub(crate) crit: f64,
    pub(crate) pen: f64,
    pub(crate) attack: f64,
    pub(crate) additional: f64,
    pub(crate) merit_crit: f64,
    pub(crate) self_crit: f64,
}

/// 读取已校验的星级下标。一星至四星分别对应 0 至 3，越界会触发 panic。
pub(crate) fn season(i: usize) -> Season {
    [
        Season {
            power: 100.0,
            combo_rate: 0.15,
            crit: 0.3,
            pen: 0.08,
            speed: 1.6,
            attack: 0.2,
            additional: 0.8,
            self_crit: 3.0,
            merit_crit: 0.15,
        },
        Season {
            power: 160.0,
            combo_rate: 0.2,
            crit: 0.4,
            pen: 0.12,
            speed: 2.0,
            attack: 0.24,
            additional: 1.0,
            self_crit: 3.6,
            merit_crit: 0.2,
        },
        Season {
            power: 220.0,
            combo_rate: 0.3,
            crit: 0.5,
            pen: 0.16,
            speed: 2.4,
            attack: 0.28,
            additional: 1.44,
            self_crit: 4.2,
            merit_crit: 0.25,
        },
        Season {
            power: 280.0,
            combo_rate: 0.4,
            crit: 0.6,
            pen: 0.2,
            speed: 2.8,
            attack: 0.32,
            additional: 2.24,
            self_crit: 4.8,
            merit_crit: 0.3,
        },
    ][i]
}
