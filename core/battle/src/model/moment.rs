//! 欢愉角色共享一个时刻，参演顺序和升格选择由命途维护。
use super::{ActionKind, BattleRow, Mechanics, Scenario, StatusKind, Unit, UnitId};
use std::collections::BTreeMap;
pub(crate) const MOMENT_AXIS: &str = "elation/aha_moment";
pub(crate) const OPENING_BANGER: f64 = 20.;

/// 将持有者的好活换算为全队共享的伤害抵挡量，按受击顺序扣除实际消耗。
///
/// 在 [Mechanics::banger_guards] 按友方实例登记。建场时要求已配置 [AhaMoment]，
/// 两种上限和每点抵挡量均为有限正数，升格上限至少等于常态上限，抵挡比例在 0 到 1 之间。
/// 多个提供者按编号递增，依次抵挡剩余伤害。临时好活的扣除顺序见 [ElationTurnBonus]。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BangerGuard {
    /// 常态下持有者可保存的好活上限。
    pub max_banger: f64,
    /// 持有者升格后的好活上限。
    pub promoted_max_banger: f64,
    /// 每点好活可抵挡的伤害量。
    pub value_per_banger: f64,
    /// 从每次伤害中抵挡的比例，余额不足时扣至零。
    pub damage_ratio: f64,
    /// 启用时仅保护前台队员。
    pub front_only: bool,
    /// 启用时按持有者的护盾量加成换算每点好活。
    pub scale_with_shield: bool,
}

/// [`RequestElationTurn`](crate::model::Effect::RequestElationTurn) 在额外回合开始前发放的临时资源。
///
/// 额度须为有限非负数，保留比例在 0 到 1 之间，默认均为零。消耗时先扣最近发放的临时额度。
/// 若申请者在发放时已升格，结束监听完成后，队伍保留笑点，行动者保留好活。
/// 各自保留量为实际授予量乘保留比例再减去已用量，最低为零。
/// 行动者死亡或同一来源再次为其申请时，原额度立即撤销。
///
/// # 示例
///
/// 下例登记防护和收尾效果。建场还需配置 [AhaMoment] 与参演者。
/// 每次整段时刻结束后，持有者申请一次带临时好活的额外回合。
///
/// ```
/// use battle_core::model::{
///     BangerGuard, BattleEvent, Effect, ElationTurnBonus, InsertActionPriority,
///     Mechanics, Target, Trigger, UnitId,
/// };
///
/// let mut rules = Mechanics::default();
/// let owner = UnitId(0);
/// rules.banger_guards.insert(owner, BangerGuard {
///     max_banger: 40.,
///     promoted_max_banger: 80.,
///     value_per_banger: 5.,
///     damage_ratio: 0.5,
///     front_only: true,
///     scale_with_shield: false,
/// });
/// let grant = Effect::RequestElationTurn {
///     target: Target::SelfUnit,
///     priority: InsertActionPriority::Normal,
///     bonus: ElationTurnBonus { banger: 10., ..Default::default() },
/// };
/// rules.register_trigger(Trigger::new(owner, BattleEvent::AhaMomentEnd, vec![grant]));
/// assert!(rules.banger_guards[&owner].front_only);
/// assert_eq!(rules.triggers[0].event, BattleEvent::AhaMomentEnd);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ElationTurnBonus {
    /// 全队共享的临时笑点。
    pub punchlines: f64,
    /// 行动者在本回合内持有的临时好活。
    pub banger: f64,
    /// 申请者升格时，回合结束可保留的笑点占授予量的比例。
    pub promoted_punchline_retention: f64,
    /// 申请者升格时，回合结束可保留的好活占授予量的比例。
    pub promoted_banger_retention: f64,
}

impl ElationTurnBonus {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !self.punchlines.is_finite()
            || self.punchlines < 0.
            || !self.banger.is_finite()
            || self.banger < 0.
            || !(0.0..=1.0).contains(&self.promoted_punchline_retention)
            || !(0.0..=1.0).contains(&self.promoted_banger_retention)
        {
            return Err("invalid extra turn elation bonus".into());
        }
        Ok(())
    }
}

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
    pub owner: UnitId,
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
    pub bonus_source: Option<UnitId>,
    /// 未指定载体时使用的独立羁绊面板。
    pub bonuses: AhaBonuses,
    pub elation: BTreeMap<UnitId, f64>,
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

/// 共享轴末尾的动作与被动规则。组装方已将养成、形态和技能等级换算成战斗参数。
/// 只有压轴动作时，可将各可选规则留空。运行时只查在场状态、速度与资源余额。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct FinaleRules {
    /// 压轴施放者的参战实例编号。
    pub owner: UnitId,
    /// 登记在施放者动作表中的零消耗欢愉技。
    pub action: String,
    /// 启用玩法面板和参演者强化规则。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub enhanced: bool,
    /// 仅覆盖施放者在共享轴内借用面板的比例。缺省时沿用该单位的欢愉技规则。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub borrow: Option<f64>,
    /// 施放者存活时为全队提供的增笑比例。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub team_merrymaking: f64,
    /// 施放者造成欢愉伤害时借用其他存活队友好活当赏的比例。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub ally_banger_ratio: f64,
    /// 按速度下限严格递增排列，每档分别为速度下限和欢愉度增量。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub speed_tiers: Vec<[f64; 2]>,
    /// 参演者切换强化动作的条件和时刻结束时的返还规则。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub promotion: Option<PromotionRules>,
    /// 指定其他参战队员的动作和该队员的伤害参数。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub designation: Option<DesignationRules>,
    /// 每次常规时刻内至多触发一次的笑点奖励。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub reward: Option<PunchlineReward>,
}

/// 施放者存活且持有指定状态时，本人和符合排位条件的参演者获得提拔。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct PromotionRules {
    /// 施放者必须持有的状态编号。
    pub status: String,
    /// 后台参演者是否也具备提拔资格。
    pub include_back: bool,
    /// 常规时刻每消耗满指定点数返还一点，缺省时不返还。
    pub refund_step: Option<f64>,
}

/// 指定队友时，手动和自动共用存活、可选且非本人的参战队员名单。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct DesignationRules {
    /// 指定队友的动作编号。
    pub action: String,
    /// 唯一持有者的标记，重新指定前清理全体参战队员的旧标记。
    pub status: String,
    /// 已有存活持有者时，自动再次指定所需的最低战技点。
    pub refresh_sp: u8,
    /// 按队员实例编号登记的自动选择权重。未登记者权重为零。
    pub weights: BTreeMap<UnitId, f64>,
    /// 按队员实例编号登记的代行伤害属性。
    pub elements: BTreeMap<UnitId, crate::elements::Element>,
    /// 代行欢愉伤害同时计入的攻击类别。
    pub attack_alias: super::AttackType,
    /// 指定增益生效期间增加的欢愉度。
    pub elation: f64,
    /// 指定增益生效期间增加的暴击伤害。
    pub crit_damage: f64,
}

impl DesignationRules {
    /// 每次选人时只比较当前可选队员，同分优先取编队下标较小者。
    pub(crate) fn choose_ally(
        &self,
        candidates: impl Iterator<Item = (UnitId, UnitId)>,
    ) -> Option<UnitId> {
        let weight = |id: UnitId| self.weights.get(&id).copied().unwrap_or_default();
        candidates
            .max_by(|(a, left), (b, right)| weight(*left).total_cmp(&weight(*right)).then(b.cmp(a)))
            .map(|(i, _)| i)
    }
}

/// 增加笑点并达到门槛时，由压轴施放者按登记顺序执行奖励效果。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct PunchlineReward {
    /// 增加后的笑点总量下限。
    pub threshold: f64,
    /// 施放者的领取标记。先置位再发奖，常规时刻结算时清零。
    pub used_key: crate::variables::ValueKey,
    /// 由内容侧预先生成的效果，允许奖励本身再次增加笑点。
    pub effects: Vec<super::Effect>,
}

impl FinaleRules {
    /// 校验手写场景和回放重建的数值及引用。参演者名单由共享轴统一校验。
    fn validate(&self, m: &Mechanics, owner: &Unit) -> Result<(), String> {
        let invalid = |x: f64| !x.is_finite() || x < 0.;
        if invalid(self.team_merrymaking)
            || invalid(self.ally_banger_ratio)
            || self.borrow.is_some_and(invalid)
            || self
                .speed_tiers
                .iter()
                .any(|&[speed, bonus]| invalid(speed) || invalid(bonus))
            || self.speed_tiers.windows(2).any(|p| p[0][0] >= p[1][0])
        {
            return Err("invalid finale bonuses".into());
        }
        if let Some(p) = &self.promotion {
            if p.status.is_empty()
                || !m.modifier_definitions.contains_key(&p.status)
                || p.refund_step
                    .is_some_and(|step| !step.is_finite() || step <= 0.)
            {
                return Err("invalid promotion rules".into());
            }
        }
        if let Some(d) = &self.designation {
            let mut actions = owner.actions.iter().filter(|a| a.id == d.action);
            if d.action.is_empty()
                || !matches!(actions.next(), Some(a) if a.kind == ActionKind::Skill)
                || actions.next().is_some()
                || !m
                    .ally_target_actions
                    .get(&owner.id)
                    .is_some_and(|ids| ids.contains(&d.action))
                || d.status.is_empty()
                || !m.modifier_definitions.contains_key(&d.status)
                || d.weights.values().any(|w| !w.is_finite())
                || invalid(d.elation)
                || invalid(d.crit_damage)
            {
                return Err("invalid teammate designation".into());
            }
        }
        if let Some(r) = &self.reward {
            if r.used_key.is_empty() || invalid(r.threshold) || r.effects.is_empty() {
                return Err("invalid punchline reward".into());
            }
        }
        Ok(())
    }
}

impl Mechanics {
    /// 返回当前压轴是否启用参演者的强化规则。
    pub(crate) fn extended_manifold(&self) -> bool {
        self.finale.as_ref().is_some_and(|s| s.enhanced)
    }
}

impl AhaMoment {
    /// 核对共享轴、面板来源与参演动作。
    pub(crate) fn validate(&self, scene: &Scenario, installed: bool) -> Result<(), String> {
        let allies = &scene.allies;
        let m = &scene.mechanics;
        let star = m.finale.as_ref();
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
        let ally = |id: UnitId| {
            allies
                .get(id.index())
                .filter(|_| m.participates(id.index()))
                .map(|unit| (id.index(), unit))
                .ok_or_else(|| format!("expected unique Aha participant {id:?}"))
        };
        if let Some(source) = moment.bonus_source {
            let (i, _) = ally(source)?;
            if i >= m.currency_wars.len() {
                return Err("missing Aha bonus source panel".into());
            }
        }
        for (&owner, guard) in &m.banger_guards {
            ally(owner)?;
            if [
                guard.max_banger,
                guard.promoted_max_banger,
                guard.value_per_banger,
            ]
            .into_iter()
            .any(|v| !v.is_finite() || v <= 0.)
                || guard.promoted_max_banger < guard.max_banger
                || !(guard.promoted_max_banger * guard.value_per_banger).is_finite()
                || !(0.0..=1.0).contains(&guard.damage_ratio)
            {
                return Err(format!("invalid banger guard for {owner}"));
            }
        }
        for (&owner, rules) in &m.elation_skills {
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
        if let Some(star) = star {
            let (index, unit) = ally(star.owner)?;
            if m.line_row(index) != Some(BattleRow::Front) || star.action.is_empty() {
                return Err("invalid front Aha or duplicate finale".into());
            }
            check_skill(unit, &star.action)?;
            star.validate(m, unit)?;
        }
        for (&id, value) in &moment.elation {
            ally(id)?;
            if !value.is_finite() || *value < 0. {
                return Err("invalid elation".into());
            }
        }
        let mut seen = std::collections::BTreeSet::<UnitId>::new();
        if let Some(s) = star {
            seen.insert(s.owner);
        };
        let mut last = None;
        for p in &moment.performers {
            if !seen.insert(p.owner) || last.is_some_and(|n| n >= p.number) {
                return Err("duplicate performer or invalid performance order".into());
            }
            last = Some(p.number);
            let (i, unit) = ally(p.owner)?;
            if m.line_row(i).is_none() {
                return Err(format!("performer {:?} must be in a battle row", p.owner));
            }
            check_skill(unit, &p.action)?;
            if let Some(id) = &p.promoted_action {
                check_skill(unit, id)?;
            }
        }
        Ok(())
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
    fn cast(&mut self, owner: UnitId) -> Result<(), String>;
    fn needs_field_update(&self) -> bool;
}

/// 返回尚未施放的第一项。压轴占最后一位，恢复时才读取升格状态和行动资格。
pub(crate) fn perform(
    turn: &mut impl MomentTurn,
    moment: &AhaMoment,
    star: Option<&FinaleRules>,
    next: usize,
) -> Result<Option<usize>, String> {
    for (index, p) in moment.performers.iter().enumerate().skip(next) {
        turn.cast(p.owner)?;
        let remaining = index + 1;
        if (remaining < moment.performers.len() || star.is_some()) && turn.needs_field_update() {
            return Ok(Some(remaining));
        }
    }
    if let Some(star) = star {
        turn.cast(star.owner)?;
    }
    Ok(None)
}
