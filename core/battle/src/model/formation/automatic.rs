//! 按动作登记的可选评分和预检。未配置的动作沿用原有选人规则。
use super::*;

/// 单个动作的自动选招和目标选项。由 [`Mechanics::automatic_actions`] 按我方施放者和动作名绑定。
///
/// [`Self::minimum_skill_points`] 和 [`Self::minimum_score`] 影响自动选招。手动选招后省略点名时，
/// 仍按动作的目标规则选人。使用 [`Self::blast_precheck`] 可为选招另设评分，
/// [`Self::enemy_bonuses`] 则在正式选敌时计入。
///
/// # 示例
///
/// 为已在 [`Mechanics::break_blast_targets`] 登记评分、顶层含 [`Effect::SelectNextEnemy`] 的普攻保留主目标。
///
/// ```
/// use battle_core::model::{AutoSegmentTarget, Mechanics, UnitId};
/// let mut rules = Mechanics::default();
/// let split = rules.automatic_actions.entry(UnitId(0)).or_default()
///     .entry("split".into()).or_default();
/// split.segment_target = Some(AutoSegmentTarget::Retain);
/// assert_eq!(split.segment_target, Some(AutoSegmentTarget::Retain));
/// ```
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct AutoActionRule {
    /// 省略时由 [`Effect::SelectNextEnemy`] 自身的选择器决定后续目标。
    pub segment_target: Option<AutoSegmentTarget>,
    /// 选友权重按目标的当前属性相乘，默认直接使用登记权重。
    pub score_attribute: Option<AllyScoreAttribute>,
    /// 自动选招要求至少一位合格队友的权重经过来源状态修正后达到此值。
    /// 预检不计入随机加分、属性乘数和拉条偏好。
    pub minimum_score: Option<u16>,
    /// 自动同分时按当前排、格号、入场顺序比较。队友优先较大格号，敌人优先较小格号。
    pub formation_ties: bool,
    /// 正式选敌时对各个可选中心累加的分数。保持预检与手动候选独立。
    pub enemy_bonuses: Vec<AutoTargetBonus>,
    /// 自动战技要求的当前战技点下限，独立于实际费用。
    pub minimum_skill_points: Option<u8>,
    /// 为 [扩散比较](Mechanics::auto_blast_attacks) 单独指定普攻和战技的预检评分。
    pub blast_precheck: Option<BlastPrecheck>,
    /// 为 [群攻比较](Mechanics::auto_marked_attacks) 改用固定普攻分和未覆盖加分。
    pub marked_coverage: Option<MarkedCoverage>,
    /// 使用 [层数评分](Mechanics::enemy_scores) 时，目标没有本人标记的强度项百分比。默认 100。
    pub unmarked_percent: Option<u8>,
    /// 层数评分战技要比较的普攻和战技点加分。普攻允许使用层数或扩散评分。
    pub compare_enemy_scores: Option<AutoBlastAttack>,
}

/// 只在自动选招时比较两招的得分，正式选敌继续使用各自的目标配置。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BlastPrecheck {
    /// 普攻的候选目标评分。
    pub basic: BlastScoring,
    /// 战技的候选目标评分，另加 [当前战技点加分](AutoBlastAttack::by_sp)。
    pub skill: BlastScoring,
}

/// 按群攻可命中的敌人检查覆盖情况。战技基础分沿用 [战技点档位](AutoMarkedAttack::by_sp)。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct MarkedCoverage {
    /// 指定普攻本次可用时的固定得分。
    pub basic: u16,
    /// 获得未覆盖加分所需的最低战技点。
    pub minimum_points: u8,
    /// 至少一名敌人缺少标记且战技点足够时加一次。
    pub missing_bonus: u16,
}

/// 当前候选满足所有条件时，按敌人强度叠加一次分值。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AutoTargetBonus {
    /// 空列表表示始终加分。
    pub conditions: Vec<AutoTargetCheck>,
    /// 普通、精英、首领三个强度档的加分。
    pub by_rank: [u16; 3],
}

/// 正式选敌的单项条件。变量编号属于动作施放者，目标状态在实际选敌时读取。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AutoTargetCheck {
    /// 施放者的局部变量严格小于阈值。
    ActorBelow(crate::variables::VariableId, u8),
    /// 施放者的局部变量达到阈值。
    ActorAtLeast(crate::variables::VariableId, u8),
    /// 剩余韧性大于零且不超过给定值。
    PositiveToughnessAtMost(u16),
    /// 是否匹配该动作的攻击属性。
    Weakness(bool),
    /// 目标的个人锁韧与队伍锁韧均已解除。
    Unlocked,
    /// 目标当前的弱点击破状态。
    Broken(bool),
    /// 按完整可选阵列计算的同排邻位数，2 表示至少两个。
    Neighbors(u8),
    /// 目标持有由施放者施加的 [`Mechanics::enemy_target_modifiers`] 标记。
    OwnMark,
}

/// 自动选友时用于乘入基础权重的实时属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AllyScoreAttribute {
    /// 含临时加速、减速的当前速度。
    Speed,
    /// 当前前台基础强度乘以一加前台强度增幅。需要队员的货币战争面板。
    FrontPower,
}

/// 普攻或战技在顶层 [`Effect::SelectNextEnemy`] 省略点名时的选敌方式。
/// 需要为该动作登记 [`Mechanics::break_blast_targets`] 或 [`Mechanics::enemy_scores`]。
/// 本段有合法强制嘲讽时优先采用嘲讽来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AutoSegmentTarget {
    /// 沿用本次施放上一段的可选敌人，失效时按当前阵列重评。
    Retain,
    /// 每段都按当前阵列和本动作的选敌规则重评。
    Rescore,
}

impl Mechanics {
    fn validate_skill_prechecks(
        &self,
        unit: &Unit,
        action: &Action,
        rule: &AutoActionRule,
    ) -> Result<(), String> {
        let owner = unit.id;
        let id = &action.id;
        if action.kind != ActionKind::Skill {
            return Err(format!("invalid automatic skill {owner:?}/{id:?}"));
        }
        let basic = |name: &str| {
            unit.actions
                .iter()
                .any(|a| a.id == name && a.kind == ActionKind::Basic)
        };
        let has_basic = |name: &str| {
            action_rule(owner, name, &self.break_blast_targets).is_some() && basic(name)
        };
        if let Some(pair) = &rule.compare_enemy_scores {
            let scored = |name: &str| action_rule(owner, name, &self.enemy_scores).is_some();
            if !scored(id)
                || !basic(&pair.attack)
                || (!scored(&pair.attack)
                    && action_rule(owner, &pair.attack, &self.break_blast_targets).is_none())
                || pair.by_sp.is_empty()
                || pair.by_sp.iter().any(|n| !n.is_finite())
                || action_rule(owner, id, &self.auto_blast_attacks).is_some()
                || action_rule(owner, id, &self.auto_marked_attacks).is_some()
                || action_rule(owner, id, &self.auto_healing).is_some()
            {
                return Err(format!("invalid enemy score comparison {owner:?}/{id:?}"));
            }
        }
        if rule.blast_precheck.is_some()
            && !action_rule(owner, id, &self.auto_blast_attacks)
                .is_some_and(|r| has_basic(&r.attack))
        {
            return Err(format!("invalid blast precheck {owner:?}/{id:?}"));
        }
        if rule.marked_coverage.is_some() {
            let Some(marked) = action_rule(owner, id, &self.auto_marked_attacks).filter(|r| {
                has_basic(&r.attack) && !r.by_sp.is_empty() && r.by_sp.iter().all(|v| v.is_finite())
            }) else {
                return Err(format!("invalid marked coverage {owner:?}/{id:?}"));
            };
            self.validate_enemy_binding(unit, id, &marked.modifier)?;
        }
        Ok(())
    }

    fn validate_target_bonuses(
        &self,
        owner: UnitId,
        id: &str,
        bonuses: &[AutoTargetBonus],
    ) -> Result<(), String> {
        for check in bonuses.iter().flat_map(|b| &b.conditions) {
            match *check {
                AutoTargetCheck::ActorBelow(key, _) | AutoTargetCheck::ActorAtLeast(key, _) => {
                    key.registered_key(self.variable_keys.get(&owner))?;
                }
                AutoTargetCheck::OwnMark
                    if action_rule(owner, id, &self.enemy_target_modifiers).is_none() =>
                {
                    return Err(format!("missing automatic target mark {owner:?}/{id:?}"));
                }
                AutoTargetCheck::Neighbors(n) if n > 2 => {
                    return Err(format!("invalid neighbor count {owner:?}/{id:?}"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn validate_automatic_actions(&self, allies: &[Unit]) -> Result<(), String> {
        for (&owner, rules) in &self.automatic_actions {
            let unit = self.target_owner(allies, owner)?;
            for (id, rule) in rules {
                let Some(action) = unique_action(&unit.actions, id).filter(|_| !id.is_empty())
                else {
                    return Err(format!("invalid automatic action {owner:?}/{id:?}"));
                };
                let blast = action_rule(owner, id, &self.break_blast_targets);
                if rule.minimum_skill_points.is_some()
                    || rule.blast_precheck.is_some()
                    || rule.marked_coverage.is_some()
                    || rule.compare_enemy_scores.is_some()
                {
                    self.validate_skill_prechecks(unit, action, rule)?;
                }
                if rule.minimum_score.is_some() || rule.score_attribute.is_some() {
                    let friendly = self.targets_ally(owner, action);
                    let weighted = action_rule(owner, id, &self.ally_target_weights).is_some()
                        || action_rule(owner, id, &self.ally_preferences).is_some();
                    if !friendly || !weighted {
                        return Err(format!(
                            "automatic ally score requires ally weights {owner:?}/{id:?}"
                        ));
                    }
                    if rule.score_attribute == Some(AllyScoreAttribute::FrontPower)
                        && self.currency_wars.len() != allies.len()
                    {
                        return Err(format!("missing front power panels for {owner:?}/{id:?}"));
                    }
                }
                let enemy = action_rule(owner, id, &self.enemy_scores);
                if rule.unmarked_percent.is_some() && enemy.is_none() {
                    return Err(format!(
                        "missing enemy scores for unmarked strength {owner:?}/{id:?}"
                    ));
                }
                if !rule.enemy_bonuses.is_empty() {
                    if blast.is_none()
                        || enemy.is_some()
                        || action_rule(owner, id, &self.strong_enemy_targets).is_some()
                    {
                        return Err(format!("invalid automatic target bonus {owner:?}/{id:?}"));
                    }
                    self.validate_target_bonuses(owner, id, &rule.enemy_bonuses)?;
                }
                if rule.segment_target.is_some()
                    && (!action.kind.is_turn_action()
                        || (blast.is_none() && enemy.is_none())
                        || !action
                            .effects
                            .iter()
                            .any(|e| matches!(e, Effect::SelectNextEnemy { .. })))
                {
                    return Err(format!("invalid automatic segment {owner:?}/{id:?}"));
                }
            }
        }
        Ok(())
    }
}
