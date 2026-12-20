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

/// 由战斗组装方提供时刻速度、含等级与笑点修正的基础伤害、各角色欢愉度和令使状态 ID。
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct AhaMoment {
    pub speed: f64,
    pub base_damage: f64,
    /// 待实测取值时点。当前按场景提供的阿哈面板，在每次压轴施放期间借用。
    pub bonuses: AhaBonuses,
    pub elation: BTreeMap<String, f64>,
    /// 已登记增益的完整 ID，例如 cw/status/emanator。
    pub emanator_status: Option<String>,
    pub performers: Vec<AhaPerformer>,
}

/// 整个回合只允许顺序施放，不向参演者暴露调度队列。
pub(crate) trait MomentTurn {
    fn promoted(&self, owner: &str) -> Result<bool, String>;
    fn cast(&mut self, owner: &str, skill: &str, borrow: bool) -> Result<(), String>;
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
        turn.cast(&p.owner, skill, false)?;
    }
    if let Some(star) = star {
        turn.cast(&star.owner, &star.finale, star.extended_manifold)?;
    }
    Ok(())
}
