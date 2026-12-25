//! 欢愉角色共享一个时刻，参演顺序和升格选择由命途维护。
use super::{ActionKind, BattleRow, Mechanics, Scenario, StatusKind, Unit};
use std::collections::BTreeMap;
pub(crate) const MOMENT_AXIS: &str = "elation/aha_moment";
pub(crate) const OPENING_BANGER: f64 = 20.;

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

impl AhaBonuses {
    pub(crate) fn scaled(self, ratio: f64) -> Self {
        Self {
            front_strength: self.front_strength * ratio,
            back_strength: self.back_strength * ratio,
            damage_bonus: self.damage_bonus * ratio,
            lucky_hit_rate: self.lucky_hit_rate * ratio,
            lucky_hit_damage: self.lucky_hit_damage * ratio,
            break_efficiency: self.break_efficiency * ratio,
            break_effect: self.break_effect * ratio,
        }
    }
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

impl ElationSkillRules {
    pub(crate) fn banger_turns(self) -> u8 {
        2 + self.extra_banger_turns
    }

    pub(crate) fn damage_multiplier(self, points: f64, team: f64, action: f64) -> f64 {
        punchline_multiplier(points) * (1. + self.merrymaking + team + action)
    }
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

impl AhaMoment {
    pub(crate) fn hit_base(&self, ratio: f64, multiplier: f64, extra: f64, elation: f64) -> f64 {
        self.base_damage * ratio * multiplier * extra * (1. + elation)
    }

    pub(crate) fn split_damage(total: f64, ratio: f64, count: usize) -> Option<f64> {
        (count > 0 && total > 0. && ratio > 0.).then(|| total * ratio / count as f64)
    }
}

/// 共享轴仅借用压轴动作和校验所需的面板值。
#[derive(Clone, Copy)]
pub(crate) struct Finale<'a> {
    pub(crate) owner: &'a str,
    pub(crate) action: &'a str,
    emanator_elation: f64,
    emanator_crit_damage: f64,
}

impl Mechanics {
    /// 手写参演名单可独立运行，压轴由角色组装时登记。
    pub(crate) fn finale(&self) -> Option<Finale<'_>> {
        #[cfg(feature = "roster")]
        {
            self.aha.as_ref().map(|s| Finale {
                owner: &s.owner,
                action: &s.finale,
                emanator_elation: s.emanator_elation,
                emanator_crit_damage: s.emanator_crit_damage,
            })
        }
        #[cfg(not(feature = "roster"))]
        {
            None
        }
    }

    /// 星神处于扩展形态时，校验队伍的玩法面板并启用对应的参演加成。
    pub(crate) fn extended_manifold(&self) -> bool {
        #[cfg(feature = "roster")]
        {
            self.aha.as_ref().is_some_and(|s| s.extended_manifold)
        }
        #[cfg(not(feature = "roster"))]
        {
            false
        }
    }
}

impl AhaMoment {
    /// 核对共享轴、面板来源与参演动作，返回星神所在的队员下标。
    pub(crate) fn validate(
        &self,
        scene: &Scenario,
        installed: bool,
    ) -> Result<Option<usize>, String> {
        let allies = &scene.allies;
        let m = &scene.mechanics;
        let star = m.finale();
        let waves = &scene.waves;
        let moment = self;
        let b = &moment.bonuses;
        if m.aha_moment.is_some() != installed
            || (star.is_some() && !installed)
            || (m.extended_manifold() && m.currency_wars.len() != allies.len())
            || (star.is_none() && moment.performers.is_empty())
            || moment.speed <= 0.
            || !moment.speed.is_finite()
            || !(10000. / moment.speed).is_finite()
            || moment.base_damage <= 0.
            || [
                moment.base_damage,
                star.map_or(0., |s| s.emanator_elation),
                star.map_or(0., |s| s.emanator_crit_damage),
                b.front_strength,
                b.back_strength,
                b.damage_bonus,
                b.lucky_hit_rate,
                b.lucky_hit_damage,
                b.break_efficiency,
                b.break_effect,
            ]
            .into_iter()
            .any(|v| !v.is_finite() || v < 0.)
            || allies
                .iter()
                .chain(waves.iter().flatten())
                .any(|u| u.id == MOMENT_AXIS)
            || m.memosprites.iter().any(|s| s.unit.id == MOMENT_AXIS)
            || m.traditional_summons.iter().any(|s| s.id == MOMENT_AXIS)
            || m.starskiff.as_ref().is_some_and(|s| s.id == MOMENT_AXIS)
            || m.opening_battle_event
                .as_ref()
                .is_some_and(|s| s.id == MOMENT_AXIS)
        {
            return Err("invalid or duplicate Aha moment or missing currency wars panels".into());
        }
        if let Some(id) = &moment.emanator_status {
            if id.trim().is_empty()
                || !m.modifier_definitions.contains_key(id)
                || m.status_rules
                    .get(id)
                    .is_some_and(|rule| rule.kind != StatusKind::Buff)
            {
                return Err(format!("expected a registered emanator buff {id:?}"));
            }
        }
        let ally = |id: &str| {
            let mut found = m.participants(allies).filter(|(_, u)| u.id == id);
            found
                .next()
                .filter(|_| !id.is_empty() && found.next().is_none())
                .ok_or_else(|| format!("expected unique Aha participant {id:?}"))
        };
        if let Some(source) = &moment.bonus_source {
            let (i, _) = ally(source)?;
            if i >= m.currency_wars.len() {
                return Err("missing Aha bonus source panel".into());
            }
        }
        for (owner, rules) in &m.elation_skills {
            ally(owner)?;
            if rules.extra_banger_turns > u8::MAX - 2
                || [
                    rules.borrow,
                    rules.fixed_punchlines,
                    rules.merrymaking,
                    rules.aha_speed_bonus,
                ]
                .into_iter()
                .any(|v| !v.is_finite() || v < 0.)
            {
                return Err(format!("invalid elation skill rules for {owner}"));
            }
        }
        let index = if let Some(star) = star {
            let (index, unit) = ally(star.owner)?;
            if m.line_row(index) != Some(BattleRow::Front) || star.action.is_empty() {
                return Err("invalid front Aha or duplicate finale".into());
            }
            check_skill(unit, star.action)?;
            Some(index)
        } else {
            None
        };
        for (id, value) in &moment.elation {
            ally(id)?;
            if !value.is_finite() || *value < 0. {
                return Err("invalid elation".into());
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        if let Some(s) = star {
            seen.insert(s.owner);
        };
        let mut last = None;
        for p in &moment.performers {
            if !seen.insert(p.owner.as_str()) || last.is_some_and(|n| n >= p.number) {
                return Err("duplicate performer or invalid performance order".into());
            }
            last = Some(p.number);
            let (i, unit) = ally(&p.owner)?;
            if m.line_row(i).is_none() {
                return Err(format!("performer {:?} must be in a battle row", p.owner));
            }
            check_skill(unit, &p.action)?;
            if let Some(id) = &p.promoted_action {
                check_skill(unit, id)?;
            }
        }
        Ok(index)
    }
}

/// 确认指定编号唯一对应一个零消耗的欢愉技。
fn check_skill(unit: &Unit, id: &str) -> Result<(), String> {
    let mut actions = unit.actions.iter().filter(|a| a.id == id);
    if id.is_empty()
        || !actions
            .next()
            .is_some_and(|a| a.kind == ActionKind::Elation && a.sp_cost == 0 && a.energy_cost == 0.)
        || actions.next().is_some()
    {
        return Err(format!(
            "expected unique cost-free elation skill {:?}/{id}",
            unit.id
        ));
    }
    Ok(())
}

/// 整个回合只允许顺序施放，不向参演者暴露调度队列。
pub(crate) trait MomentTurn {
    fn promoted(&self, owner: &str) -> Result<bool, String>;
    fn cast(&mut self, owner: &str, skill: &str) -> Result<(), String>;
    fn needs_field_update(&self) -> bool;
}

/// 返回尚未施放的第一项。压轴占最后一位，恢复时才读取升格状态和行动资格。
pub(crate) fn perform(
    turn: &mut impl MomentTurn,
    moment: &AhaMoment,
    star: Option<Finale<'_>>,
    next: usize,
) -> Result<Option<usize>, String> {
    for (index, p) in moment.performers.iter().enumerate().skip(next) {
        let skill = if turn.promoted(&p.owner)? {
            p.promoted_action.as_ref().unwrap_or(&p.action)
        } else {
            &p.action
        };
        turn.cast(&p.owner, skill)?;
        let remaining = index + 1;
        if (remaining < moment.performers.len() || star.is_some()) && turn.needs_field_update() {
            return Ok(Some(remaining));
        }
    }
    if let Some(star) = star {
        turn.cast(star.owner, star.action)?;
    }
    Ok(None)
}
