//! 自动选招使用的单位标签。手动施放只受动作的合法性约束。
use std::collections::BTreeSet;

/// 4.8 ComplexSkillAI 的队伍标签，由组装方按本场形态提供。
/// 活着且仍在场的队员才参与队伍条件。手写场景可用这些标签描述固定队友。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
pub enum AutoTag {
    /// 遐蝶的额外能力 B1 启用 OverHeal，供治疗战技评分。
    OverHeal,
    /// HadServant，星期日对召唤系输出的评分标签。
    HasSummon,
    /// BPHealingSkill，低血量时需要为战技治疗留点。
    HealingSkill,
    /// NoNeedCharge 使充能需求分减半。
    NoNeedCharge,
    /// AlwaysNeedBP，最后一点优先留给此单位。
    AlwaysNeedsPoint,
    /// AdvancedBPReserve，高消耗队友触发额外留点检查。
    AdvancedReserve,
    /// IgnoreBPFail，跳过治疗和常规留点检查。
    IgnoreReserve,
    /// 具备高消耗队伍的免检标记或存护命途。
    ExemptAdvancedReserve,
    /// DamageIncreaseTypeBP，首个我方回合先由该角色施放增益战技。
    DamageBuffSkill,
    /// SpotLight_100306_NormalPriority，普通攻击的预检评分优先。
    PreferBasic,
    /// BPSkillPriority，通过留点检查后将战技预检分设为 99999。
    PreferSkill,
    /// 2011 羁绊的 BPTeam_HighestPower_Tag，供组队规则标记最高战力的强化者。
    BoostPointCarry,
}

/// Add01_Common_RandomWeight01 经目标倍率修正后的随机加分上限。
/// 每名候选从零到上限之间独立取值。上限为零时仅用原分数。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AutoScoreBonus {
    /// 施放者本人。
    pub own: f64,
    /// 其他候选人。
    pub other: f64,
}

/// 单位的自动决策配置。未登记的动作继续使用各自的选招逻辑。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct AutoProfile {
    /// 当前阵容提供的输出标签。
    pub damage_carry: Option<f64>,
    /// 当前阵容提供的技能标签最高权重。
    pub skill_weight: Option<f64>,
    /// 回能拉条评分使用的队员战力权重。
    pub power_weight: Option<f64>,
    /// 第二季命途评分只区分欢愉与其余命途。
    pub elation_path: Option<bool>,
    /// 施放者星魂数。
    pub eidolons: Option<u8>,
    /// 对队友公开的标签，手写固定队友也可提供。
    pub tags: BTreeSet<AutoTag>,
    /// 剩余回合数大于一时暂停 AlwaysNeedBP，刷新或到期后按当前值重新判断。
    pub reserve_expiry: Option<crate::variables::VariableId>,
    /// 使用 DefaultBPSkill_PreCheck 的动作名。建场时绑定到当前动作表。
    pub checked_skills: BTreeSet<String>,
    /// 两招基础分均为 100 时，战技预检的最低点数。通过门槛后加一分。
    pub skill_point_gate: Option<u8>,
    /// 全体攻击按存活敌人数和最高强度评分时用来比较的普攻。
    pub count_attack: Option<super::BlastScoring>,
    /// 回能动作等待最高输出标签的队友出现能量缺口，未提供完整标签时只检查能量。
    pub energy_carry: std::collections::BTreeMap<super::UnitId, f64>,
    /// 正式选敌时读取目标优先级状态的动作名。
    pub priority_attacks: BTreeSet<String>,
    /// 按动作登记的选敌加分。命中的规则逐项累加，省略时沿用原始评分。
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub enemy_bonuses: std::collections::BTreeMap<String, Vec<AutoTargetBonus>>,
    /// 敌方存在保留行动延后标记时，变身自动策略跳过的拉条动作。
    pub advance_enemies: Option<String>,
    /// 选友权重表和友方 HighestScore 候选的额外随机分。
    pub ally_score_bonus: Option<AutoScoreBonus>,
    /// 终结技使用 DefaultUltra 的开场增益等待条件。
    pub wait_for_opening_buff: bool,
    /// 全体增益通过留点后，按战技点取最高选友分，与普攻预检比较。
    pub team_skill: Option<(super::BlastScoring, [u16; 5])>,
    /// 同一技能内的后续攻击继承仍可选的主目标。
    pub retain_segment_target: bool,
    /// 分段施放的每次选敌按本段动态层数与当前战况重新比较。
    pub segment_score: Option<super::BlastScoring>,
    /// 指定状态生效时切换同一终结技按钮的插入优先级。
    pub ultimate_override: Option<(String, i32)>,
    /// 耗血强化战技、受影响的普攻、强化状态和状态内普攻的选敌评分。
    pub health_stance: Option<(String, String, String, super::BlastScoring)>,
}

/// 当前候选满足全部条件时，按敌人强度叠加一次分值。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AutoTargetBonus {
    /// 所有条件取交集。空列表表示始终加分。
    pub conditions: Vec<AutoTargetCheck>,
    /// 普通、精英、首领三个强度档的加分。
    pub by_rank: [u16; 3],
}

/// 按施放者的局部变量和当前候选状态判断单项选敌条件。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AutoTargetCheck {
    /// 施放者的指定变量严格小于阈值。
    ActorBelow(crate::variables::VariableId, u8),
    /// 施放者的指定变量达到阈值。
    ActorAtLeast(crate::variables::VariableId, u8),
    /// 候选剩余韧性大于零且不超过给定值。
    PositiveToughnessAtMost(u16),
    /// 候选对本次攻击属性的弱点判定符合给定值。
    Weakness(bool),
    /// 候选没有个人或队伍锁韧。
    Unlocked,
    /// 候选的弱点击破状态符合给定值。
    Broken(bool),
    /// 候选持有由本次施放者施加的指定标记。
    OwnMark,
}

/// 状态对自动选敌的影响。多个同类状态只计一次。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
pub enum AutoTargetPriority {
    /// 命中 STAT_AITargetHigherPriority。
    Higher,
    /// 命中 STAT_AITargetLowerPriority。
    Lower,
    /// STAT_AITargetKeepActionDelay，阻止自动策略提前敌方行动。
    KeepActionDelay,
}

pub(crate) mod queries;
pub use queries::AutoQuery;
