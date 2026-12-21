//! 欢愉角色共享一个时刻，参演顺序和升格选择由命途维护。
use super::aha::AhaStar;
use std::collections::BTreeMap;
pub(crate) const MOMENT_AXIS: &str = "elation/aha_moment";

/// 羁绊阿哈在施放时提供的增量。所有比例均用小数，零值表示没有贡献。
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct AhaBonuses {
    pub front_strength: f64,
    pub back_strength: f64,
    pub damage_bonus: f64,
    pub lucky_hit_rate: f64,
    pub lucky_hit_damage: f64,
    pub break_efficiency: f64,
    pub break_effect: f64,
}

/// 参演者的欢愉技须已装入其动作表。升格后使用可选的替代动作。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct AhaPerformer {
    pub owner: String,
    pub number: u32,
    pub action: String,
    pub promoted_action: Option<String>,
}

/// 角色按自身养成与玩法登记的欢愉规则。速度为固定点数，借用和增笑用小数。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct ElationSkillRules {
    pub extra_banger_turns: u8,
    pub borrow: f64,
    pub fixed_punchlines: f64,
    pub merrymaking: f64,
    pub aha_speed_bonus: f64,
}

/// 欢愉伤害的笑点乘区，参照 cowaii.io/HonkaiSR/StatsInfo 的 Elation 公式。
/// 零点时仍有完整的等级基础量。
pub(crate) fn punchline_multiplier(points: f64) -> f64 {
    1. + 5. * (points / (points + 240.))
}

/// 由组装方提供时刻基础速度和等级伤害。
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct AhaMoment {
    pub speed: f64,
    /// ElationBasicLevelDamage，80 级为 7535.107。笑点在命中时另算。
    pub base_damage: f64,
    /// 指定羁绊阿哈的面板载体时，每次施放前读取该单位的实时增量。
    pub bonus_source: Option<String>,
    /// 未指定载体时使用的独立羁绊面板。
    pub bonuses: AhaBonuses,
    pub elation: BTreeMap<String, f64>,
    /// 已登记增益的完整 ID，例如 cw/status/emanator。
    pub emanator_status: Option<String>,
    pub performers: Vec<AhaPerformer>,
}

/// 整个回合只允许顺序施放，不向参演者暴露调度队列。
pub(crate) trait MomentTurn {
    fn promoted(&self, owner: &str) -> Result<bool, String>;
    fn cast(&mut self, owner: &str, skill: &str) -> Result<(), String>;
}
pub(crate) fn perform(
    turn: &mut impl MomentTurn,
    moment: &AhaMoment,
    star: Option<&AhaStar>,
) -> Result<(), String> {
    for p in &moment.performers {
        let skill = if turn.promoted(&p.owner)? {
            p.promoted_action.as_ref().unwrap_or(&p.action)
        } else {
            &p.action
        };
        turn.cast(&p.owner, skill)?;
    }
    if let Some(star) = star {
        turn.cast(&star.owner, &star.finale)?;
    }
    Ok(())
}
