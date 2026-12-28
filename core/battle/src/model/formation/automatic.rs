//! 按动作登记的可选评分和预检。未配置的动作沿用原有选人规则。
use super::*;

/// 单个动作的自动选招和目标选项。由 [`Mechanics::automatic_actions`] 按施放者和动作名绑定。
///
/// # 示例
///
/// 为已有扩散评分的分段普攻保留主目标。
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

/// 回合动作在顶层 [`Effect::SelectNextEnemy`] 省略目标时的选敌方式。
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
                    if !self
                        .enemy_target_modifiers
                        .get(&owner)
                        .is_some_and(|m| m.contains_key(id)) =>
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
                let mut matches = unit.actions.iter().filter(|a| a.id == *id);
                let Some(action) = matches
                    .next()
                    .filter(|_| !id.is_empty() && matches.next().is_none())
                else {
                    return Err(format!("invalid automatic action {owner:?}/{id:?}"));
                };
                let blast = self.break_blast_targets.get(&owner).and_then(|m| m.get(id));
                if rule.minimum_score.is_some() || rule.score_attribute.is_some() {
                    let friendly = self
                        .ally_target_actions
                        .get(&owner)
                        .is_some_and(|ids| ids.contains(id));
                    let weighted = self
                        .ally_target_weights
                        .get(&owner)
                        .is_some_and(|m| m.contains_key(id))
                        || self
                            .ally_preferences
                            .get(&owner)
                            .is_some_and(|m| m.contains_key(id));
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
                let enemy = self.enemy_scores.get(&owner).and_then(|m| m.get(id));
                if !rule.enemy_bonuses.is_empty() {
                    if blast.is_none()
                        || enemy.is_some()
                        || self
                            .strong_enemy_targets
                            .get(&owner)
                            .is_some_and(|m| m.contains_key(id))
                    {
                        return Err(format!("invalid automatic target bonus {owner:?}/{id:?}"));
                    }
                    self.validate_target_bonuses(owner, id, &rule.enemy_bonuses)?;
                }
                if rule.segment_target.is_some()
                    && (!matches!(action.kind, ActionKind::Basic | ActionKind::Skill)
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
