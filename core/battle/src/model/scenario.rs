//! 局面运营层组装的单场配置与显式战斗规则。
use super::*;
use crate::model::performers::Values;
use std::collections::BTreeMap;

/// 行动轴观测策略。调度和技能选人独立判断行动资格。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum AxisVisibility {
    /// 展示已激活的轴和仍在场的零速普通单位。
    #[default]
    Automatic,
    /// 普通单位失去自然回合时仍展示位置。计时条、召唤物和事件仍以激活期为限。
    Persistent,
    /// 从行动条观测中隐藏，保留计时与技能选人资格。
    Hidden,
}

/// 每条轴最多一条显示规则，后续实例沿用模板配置。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct AxisDisplay {
    /// 单位、具名轴或计时条。主人使用场景声明编号。
    pub id: EventId,
    /// 只影响可见行动条。
    pub visibility: AxisVisibility,
}

/// 独立战斗事件。排期和行动计数独立，效果以本次排期的发起者为上下文。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct ScheduledEvent {
    /// 全场唯一的轴名。
    pub id: String,
    /// 正数。标准一轮等待 10000 / speed 行动值。
    pub speed: f64,
    /// 敌方事件跟随敌方行动轴暂停。
    pub enemy: bool,
    /// 到达行动点时运行。需要重复时显式安排下一次。
    pub effects: Vec<Effect>,
}

/// 在同一行动轴上独立占位的召唤阵列。按召唤者编号登记。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct DetachedFormation {
    /// 此召唤者划入新阵列的预留单位。
    pub members: std::collections::BTreeSet<UnitId>,
    /// 由召唤者施加到参战角色的状态。忆灵跟随主人。
    pub participant_status: String,
    /// 阵列内还有敌人时，指定类别的我方行动优先针对该阵列。
    pub redirect: Vec<ActionKind>,
}

/// 按施放者和动作单独启用的选友规则。空配置沿用动作原有的候选与评分。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct AllyActionRule {
    /// 只允许选择其他参战角色，排除本人、忆灵和独立事件。手动与自动共用。
    pub other_character: bool,
    /// 将友方主目标范围限制在前台，独立于自动评分与能量偏好。
    pub front_only: bool,
    /// 主人可选时将忆灵合并到主人，手动与自动共用。
    pub merge_memosprite: bool,
    /// 自动施放要求的自身状态与最低战技点。
    pub required_status: Option<(String, u8)>,
    /// 自动回能只选择其他尚未满能的队友。
    pub needs_energy: bool,
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    /// 拉条回能动作的自动评分方式。满能量队友仍可被选中。
    pub charge_advance: Option<ChargeAdvance>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(skip_serializing_if = "Option::is_none")
    )]
    /// 目标持有施放者给予的该状态时，自动施放等待或改选其他队友。
    pub auto_target_lock: Option<String>,
    /// 依次检查本人施加的目标状态，按登记顺序先加分再乘倍率。
    pub score_modifiers: Vec<(String, f64, f64)>,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
/// 同时拉条与充能时，将行动延迟和能量缺口与队友的输出权重合计。
pub enum ChargeAdvance {
    /// 使用角色的输出定位标签，优先选择使用普通能量的队友。
    DamageCarry,
    /// 使用队内战力占比，大幅降低行动条已经就绪的目标的分数。
    TeamPower,
}

/// 自动选敌评分。强度依次为普通、精英、首领，邻位依次为零至两人。
/// 层数按本人施加的状态读取，各区间左闭右开，区间内线性插值。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct EnemyScore {
    /// 后台默认攻击给当前生命最低的可选敌人加一分，同血量取首位。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub prefer_lowest_hp: bool,
    pub strength: [f64; 3],
    pub neighbors: [f64; 3],
    pub modifier: String,
    /// 每项依次为层数下界、上界、起始分值和结束分值。
    pub ranges: Vec<[f64; 4]>,
}

/// 自动战技将最佳扩散目标得分与战技点加分相加。指定普攻可用时，战技总分须高于普攻最高分。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AutoBlastAttack {
    /// 参与比较的普攻，沿用该动作的单攻评分。
    pub attack: String,
    /// 从零点起各档战技点的加分。超出表长时沿用末档。
    pub by_sp: Vec<f64>,
}

/// 按当前战技点和范围内带标记的敌人数给群攻评分。指定普攻可用时，群攻得分须高于普攻最高分。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AutoMarkedAttack {
    /// 参与比较的单攻动作，沿用该动作的选敌评分。
    pub attack: String,
    /// 每名可选敌人至多贡献一次标记。
    pub modifier: String,
    /// 从零点起的基础分，已包含战技点权重。超过表长时使用末档。
    pub by_sp: Vec<f64>,
    /// 从零名起的标记加分，超过表长时使用末档。
    pub by_count: Vec<f64>,
}

/// 终结技内部反复选择充能或释放。子动作借用原动作的事件、费用和执行者。
/// 充能须减少 `remaining`。释放须减少 `resource`，且 `remaining` 只能持平或减少。
/// 次数耗尽后，若执行者存活、仍有目标和剩余充能，自动释放一次再收尾。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ChargeSequence {
    pub ultimate: String,
    pub charge: String,
    pub release: String,
    pub remaining: crate::variables::VariableId,
    pub resource: crate::variables::VariableId,
    pub release_at: u8,
    pub finish: Vec<Effect>,
}

/// 由队员支付资源，为一名前台角色抵挡一次致命伤害。费用按扣血前余额判定。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct FrontLethalGuard {
    /// 守护者支付费用的变量键。
    pub resource: crate::variables::ValueKey,
    /// 守护者的整场使用标记，首次保护后置为一。
    pub used: crate::variables::ValueKey,
    /// 本次保护需要并扣除的资源点数。
    pub cost: f64,
    /// 支付后由守护者同步关联状态。
    pub after_payment: Vec<Effect>,
}

/// 忆灵在同一攻击内连续消耗生命施放战技，或以普攻结束。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BreathSequence {
    /// 可以重复施放的战技。
    pub breath: String,
    /// 主动结束连击的普攻。
    pub claw: String,
    /// 生命不足且主人无替代资源时取代战技的终演。
    pub finish: String,
    /// 主人持有的替代资源槽。
    pub ardor: crate::variables::VariableId,
    /// 单次战技消耗的生命上限比例。
    pub cost_fraction: f64,
    /// 主人记录的忆灵已完成回合数。
    pub turns: crate::variables::VariableId,
    /// 到达最后一回合时，战技必须连续施放至终演。
    pub limit: u8,
}

/// 一次终结技锁定首选敌人，两种子动作各消耗一段，耗尽后自动执行尾击。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ComboSequence {
    pub ultimate: String,
    /// 自动操作按每段开始时的击破状态选择子动作。
    pub broken: String,
    pub intact: String,
    pub remaining: crate::variables::VariableId,
    pub finish: Vec<Effect>,
}

/// 回合所有者交出本次行动，登记者以自身属性施放指定战技。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AssistSkill {
    pub action: String,
    pub refresh_action: String,
    /// 以下键均指向登记者的动态变量。
    pub charges: crate::variables::ValueKey,
    pub flag_turns: crate::variables::ValueKey,
    pub self_use: crate::variables::ValueKey,
    /// 名单下标从 1 开始，0 表示未匹配。
    pub partner_index: crate::variables::ValueKey,
    pub partners: Vec<UnitId>,
    pub self_free: bool,
    pub extra_turn: bool,
    pub all_extra: bool,
    pub user_energy: f64,
    pub self_effects: Vec<Effect>,
    pub other_effects: Vec<Effect>,
    pub partner_effects: Vec<Effect>,
}

/// 终结技展开的独立回合序列，最后一次固定执行收尾动作。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct Transformation {
    pub entity_id: UnitId,
    pub entity_actions: Vec<Action>,
    pub enter_effects: Vec<Effect>,
    /// 归队时写回原主的变量。
    pub returned_values: Vec<crate::variables::ValueKey>,
    pub turns: u8,
    /// 速度、击杀增量和上限使用行动轴的绝对单位。
    pub speed: f64,
    pub speed_increment: f64,
    pub speed_cap: f64,
    pub speed_bonus_ratio: f64,
    pub weakness: crate::elements::Element,
    /// 顺序及条件控制自动选招。
    pub actions: Vec<(String, Vec<Condition>)>,
    /// 手动和自动共同检查的动作条件。
    pub required: std::collections::BTreeMap<String, Vec<Condition>>,
    pub finisher: String,
    pub end_effects: Vec<Effect>,
    /// 自然耗尽时，最终一击结算后由在场实体判断是否续期。
    pub renew_after_finisher: Option<Condition>,
    pub remaining_resource: crate::variables::ValueKey,
}

/// 按普攻的战技点费用逐档选择。两个操作仅用于选招，不能作为技能执行。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BasicEnhancement {
    /// 预览下一档。
    pub enhance: String,
    /// 恢复零费普攻。
    pub cancel: String,
}

impl BasicEnhancement {
    pub(crate) fn is_control(&self, action: &Action) -> bool {
        action.id == self.enhance || action.id == self.cancel
    }

    // 动作顺序也是默认策略的优先级。强化排在所有普攻前，取消排在所有普攻后。
    fn valid_for(&self, actions: &[Action]) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        let mut tiers = std::collections::BTreeSet::new();
        let mut enhanced = false;
        let mut cancelled = false;
        for a in actions {
            if a.id.trim().is_empty() || !ids.insert(&a.id) {
                return false;
            }
            if self.is_control(a) {
                if a.kind != ActionKind::Skill
                    || a.sp_cost != 0
                    || a.sp_gain != 0
                    || a.energy_cost != 0.
                    || a.energy_gain != 0.
                    || !a.effects.is_empty()
                {
                    return false;
                }
                if a.id == self.enhance {
                    enhanced = true;
                } else {
                    cancelled = true;
                }
            } else if a.kind == ActionKind::Basic
                && (!enhanced || cancelled || !tiers.insert(a.sp_cost))
            {
                return false;
            }
        }
        cancelled && tiers.len() >= 2 && tiers.iter().copied().map(usize::from).eq(0..tiers.len())
    }
}

/// 互妨替换受控者的动作，自妨在回合开始时对自身结算同一组效果。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct MindControl {
    pub owner: UnitId,
    pub mutual: String,
    pub self_harm: String,
    pub action: Action,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 局面运营层组装完成的单场配置，调用方保证静态数据与引用完整。
///
/// 将初始面板、行动预算和各波敌人保存在一份输入中。货币战争乘区按我方阵容顺序传入。
/// 每次创建 [`crate::engine::BattleSession`] 都从初始状态重新开始。若要从当前决策比较
/// 不同选择，使用 [`crate::engine::BattleSession::fork`] 保留此前已经发生的行动与随机抽取。
/// 参见会话页的最小双人场景。
pub struct Scenario {
    #[cfg_attr(
        feature = "diagnostics",
        serde(
            default,
            deserialize_with = "crate::diagnostics::deserialize_mechanics"
        )
    )]
    /// 本场选用的机制配置。
    pub mechanics: Mechanics,
    /// 全场行动值预算。分轮时等于各轮额度之和，复活扣时最多用完当前轮余额。
    /// 若双方尚未分出胜负，耗尽预算会判负并记录 [`Termination::AvBudgetExhausted`]。
    pub max_av: f64,
    /// 跨波次累计的动作次数上限，包含终结技。先检查胜负、预算和取消请求。
    /// 单独达到次数上限时返回 [`Outcome::Incomplete`] 和 [`Termination::ActionLimit`]，
    /// 调用方应将此次模拟标记为未完成。
    pub max_actions: u32,
    /// 我方共享战技点的初值和上限。
    pub ally_skill_points: SkillPoints,
    /// 敌方共享战技点的初值和上限。
    pub enemy_skill_points: SkillPoints,
    /// 我方参战单位。
    pub allies: Vec<Unit>,
    /// 敌方波次，队列模式只使用第一项。
    pub waves: Vec<Vec<Unit>>,
}

/// 同一敌人后续的一条生命。省略韧性或动作时沿用上一阶段的配置。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct EnemyPhase {
    /// 应用生命占据前的生命上限。
    pub max_hp: f64,
    /// 重置后的当前韧性与上限。
    pub toughness: Option<f64>,
    /// 当前阶段的完整动作列表。
    pub actions: Option<Vec<Action>>,
    /// 进入本阶段时清除状态，默认保留。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub clear_modifiers: bool,
}

type GainEffects = fn(&dyn Values, f64, f64) -> Vec<Effect>;

/// 持有者的变量写入规则。伤害加成同时声明该变量是面板缓存的依赖。
#[derive(Clone, Copy)]
pub struct DynamicValueRule {
    pub id: crate::model::performers::ResourceId,
    /// 此键必须绑定到持有者的终结技资源。
    pub ultimate_balance: bool,
    pub on_gain: Option<GainEffects>,
    /// 用写入前后的实际值判断是否延长本人增益。初值绑定不触发写入。
    pub extend_buffs: Option<fn(f64, f64) -> bool>,
    pub damage_bonus: bool,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 仅用于自动选择友方的评分。升格时为指定实例叠加额外权重。
pub struct AllyPreference {
    pub weights: BTreeMap<UnitId, f64>,
    pub promoted: Option<(UnitId, f64)>,
    /// 按目标输出权重抽取一人后增加的分数，手动指定时跳过抽取。
    pub random_bonus: Option<f64>,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 本场选择的时序、状态、元素和行动规则。
///
/// 从 `Mechanics::default()` 开始，只登记场景实际使用的规则。按实例标识登记时，
/// 使用场景中对应单位的 ID，同一角色的不同实例各自拥有变量和资源。
/// 用 [`Self::variables_for`] 分配本地变量，用 [`Self::register_trigger`] 登记事件响应。
/// 需要在控制解除或目标变化后复查的条件见 [`PersistentListener`]。
pub struct Mechanics {
    /// 场景绑定的身份、属性和技能选人覆盖。按规则实例编号登记。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub battle_profiles: BTreeMap<UnitId, BattleProfile>,
    /// 按施放者实例登记独占操控的终结技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub charge_sequences: BTreeMap<UnitId, ChargeSequence>,
    /// 以持有者实例登记锁定同一目标的连续攻击。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub combo_sequences: BTreeMap<UnitId, ComboSequence>,
    /// 按实际施放者 ID 登记的共享助战技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub assist_skills: BTreeMap<UnitId, AssistSkill>,
    /// 按完整敌方阵容配置击败权重。空表按每个实例一份计算。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub challenge_weights: std::collections::BTreeMap<UnitId, u32>,
    /// 挑战上限降低的百分点，读取指定队员的持久变量。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub challenge_reduction: Option<(UnitId, crate::variables::ValueKey)>,
    /// 按召唤轴名登记可控的常驻召唤物，值为开战时是否在场。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub controlled_summons: std::collections::BTreeMap<String, bool>,
    /// 按角色 ID 绑定变身规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub transformations: std::collections::BTreeMap<UnitId, Transformation>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    /// 由施放者指向自身的动作。即使效果中包含对敌攻击，也不参与对敌动作复制。
    pub self_target_actions: std::collections::BTreeMap<UnitId, std::collections::BTreeSet<String>>,
    /// 本场参战时运营层已确定的羁绊人数和门槛，按运营目录下标排列。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub trait_status: Vec<LineupTrait>,
    /// 按施放者 ID 声明普攻选档操作。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub basic_enhancements: std::collections::BTreeMap<UnitId, BasicEnhancement>,
    /// 按施放者 ID 指定普攻优先消耗的自身状态，每层抵扣一点战技点。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub skill_point_substitutes: std::collections::BTreeMap<UnitId, String>,
    /// 持有指定状态时战技免付战技点，状态的消耗时机由角色动作定义。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub free_skill_modifiers: BTreeMap<UnitId, String>,
    /// 有限敌人队列的在场槽位数。启用时容量须为正，所有敌人按顺序列在唯一一波中。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub queue_capacity: Option<usize>,
    /// 每波末尾待召唤的声明编号映射到同波召唤者。首次入场使用声明编号，重召追加独立实例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub enemy_reserves: std::collections::BTreeMap<UnitId, UnitId>,
    /// 与召唤者共享生命的预留部位。先扣受击部位的护盾，再向主体结算生命变化。
    /// 部位保留独立韧性和受击事件，随主体转阶段或退场。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub shared_hp_reserves: std::collections::BTreeSet<UnitId>,
    /// 召唤者与其独立阵列。默认所有召唤物进入主阵列。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub detached_formations: BTreeMap<UnitId, DetachedFormation>,
    /// 按敌方实例 ID 列出第二阶段起的配置。第一阶段由 waves 提供。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub enemy_phases: std::collections::BTreeMap<UnitId, Vec<EnemyPhase>>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub mind_control: Option<MindControl>,
    /// 按控制状态登记受控普攻。使用无资源费用与收益的普攻，技能效果由原施加者结算。
    /// 状态持有者的回合随机攻击一名其他同阵营单位。独处时仍消耗本次行动。
    /// 只读取异阵营存活来源的非共享状态，同时命中多条时按实例顺序使用首条。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub control_actions: BTreeMap<String, Action>,
    /// 受控者使用自身面板向对面发动指定普攻的控制状态。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub control_by_holder: std::collections::BTreeSet<String>,
    /// 这些控制状态让持有者按当前形态施放自身普攻，随机选择一名合法对手。
    /// 同一状态只能选择自身普攻或 control_actions 指定动作中的一种。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub control_basics: std::collections::BTreeSet<String>,
    /// 按状态登记替代普攻或战技的动作名。动作与原招一起装配，状态消失后恢复原招。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub action_replacements: BTreeMap<String, Vec<String>>,
    /// 初始待命的独立行动事件。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub scheduled_events: Vec<ScheduledEvent>,
    /// 无法使用魅惑攻击或强制可行动的敌人，只允许自妨。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub mind_control_resistant: std::collections::BTreeSet<UnitId>,
    /// 自妨候补实例。可互妨时仍参加互妨抽取，其他自妨候选为空时参加自妨抽取。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub mind_control_fallback: std::collections::BTreeSet<UnitId>,
    /// 受控怪魅惑技能的伤害段数。按敌方实例 ID 配置，缺省一段。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub mind_control_hits: std::collections::BTreeMap<UnitId, u8>,
    /// 完全排除于心控和互妨攻击选人的敌方实例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub mind_control_excluded: std::collections::BTreeSet<UnitId>,
    /// 我方单位收到治疗或护盾时，按给定倍率和单次上限改为自身耗血。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub support_costs: std::collections::BTreeMap<UnitId, SupportCost>,
    /// 首批在场敌人直接失去的生命，以各自生命上限的百分比给出。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub opening_enemy_hp_loss_percent: u16,
    /// 按 allies 顺序给出的开场护盾，取各自生命上限的百分比。空表表示无盾。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub opening_ally_shield_percent: Vec<u16>,
    /// 按施加者 ID 与盾编号登记随盾生效的属性和控制抵抗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub shield_bonuses:
        std::collections::BTreeMap<UnitId, std::collections::BTreeMap<u32, ShieldBonuses>>,
    /// 新敌人初始行动距离的可选延迟比例，等概率抽取。空表沿用默认距离。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub enemy_spawn_delay_ratios: Vec<f64>,
    /// 按效果入场的友方忆灵。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub memosprites: Vec<Memosprite>,
    /// 通过专用补给恢复生命、免疫普通治疗的忆灵实例编号。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub supply_only_memosprites: std::collections::BTreeSet<UnitId>,
    /// 代偿其他友方致命损血的忆灵及其耗血倍率，按忆灵实例编号索引。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub memosprite_lethal_guards: BTreeMap<UnitId, f64>,
    /// 按守护者实例编号登记。多个守护者按队伍顺序检查，本次仅支付一份费用。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub front_lethal_guards: BTreeMap<UnitId, FrontLethalGuard>,
    /// 按忆灵实例编号登记的连续吐息选招规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub breath_sequences: BTreeMap<UnitId, BreathSequence>,
    /// 按忆灵、状态和方向配置共享或复制规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub memosprite_status_links: Vec<MemospriteStatusLink>,
    /// 按忆灵 ID 指定额外继承的主人属性，每项属性最多配置一次。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub memosprite_inheritance: std::collections::BTreeMap<UnitId, Vec<MemospriteInheritance>>,
    /// Traditional summons configured for the starting allied roster.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub traditional_summons: Vec<TraditionalSummon>,
    /// 在首波入场事件后登记一次的我方独立战斗事件。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub opening_battle_event: Option<OpeningBattleEvent>,
    /// A fleet assist event with its own action distance and damage ledger.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub starskiff: Option<Starskiff>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub aha_moment: Option<AhaMoment>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub elation_skills: BTreeMap<UnitId, ElationSkillRules>,
    /// 各提供者消耗好活抵挡队友伤害的规则。键是本场实例身份。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub banger_guards: BTreeMap<UnitId, BangerGuard>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    /// 角色组装登记的星神压轴。手写参演名单使用 [Self::aha_moment]。
    pub finale: Option<FinaleRules>,
    /// 角色组装时登记的规则及装队状态。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "crate::InstalledRules::is_empty")
    )]
    pub characters: crate::InstalledRules,
    /// 友方伤害按实际损血占据敌人的可回复生命。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hp_occupation: Option<HpOccupation>,
    /// Reporter IDs mapped to their resource-free photo action IDs.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub reporter_photos: std::collections::BTreeMap<UnitId, String>,
    /// Explicit immutable natural weaknesses. Missing units remain unknown.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub natural_weaknesses: std::collections::BTreeMap<UnitId, Vec<crate::elements::Element>>,
    /// Weakness contributions owned by the corresponding active modifier instance.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub modifier_weaknesses: std::collections::BTreeMap<String, Vec<crate::elements::Element>>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 按单位 ID 关联的七元素面板。
    pub element_profiles: std::collections::BTreeMap<UnitId, crate::elements::ElementProfile>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 本场共用的属性状态规则，按状态 ID 关联。
    pub modifier_definitions:
        std::collections::BTreeMap<String, crate::modifiers::ModifierDefinition>,
    /// 按状态 ID 选择免疫、命中与驱散规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub status_rules: std::collections::BTreeMap<String, StatusRule>,
    /// 共享阶段定义，键同时作为独立轴名。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub shared_phases: BTreeMap<String, SharedPhase>,
    /// 单位参加的共享阶段。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub phase_members: BTreeMap<UnitId, Vec<String>>,
    /// 按状态 ID 登记持有者的单位事件响应。原状态到期或移除时停止监听。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub modifier_triggers: std::collections::BTreeMap<String, Vec<ModifierTrigger>>,
    /// 按事件实际目标查找状态，适用于命中等以攻击者为主体的事件。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub modifier_target_triggers: std::collections::BTreeMap<String, Vec<ModifierTrigger>>,
    /// 在施加时保存指定元素的来源面板，供该实例触发的攻击力附伤使用。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub modifier_damage_snapshots: std::collections::BTreeMap<String, crate::elements::Element>,
    /// 由状态施加者承担的伤害比例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub damage_shares: std::collections::BTreeMap<String, f64>,
    /// 将同名 damage_shares 限定到持有者实际受击的攻击内，并指定承接资格。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub attack_damage_shares: BTreeMap<String, AttackShareRecipient>,
    /// 同源状态持有者均摊伤害，可指定前排首位承担的比例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub team_damage_shares: std::collections::BTreeMap<String, Option<f64>>,
    /// 同源持有者共享一次行动的控制抵抗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub control_resists: std::collections::BTreeSet<String>,
    /// 同源持有者共享一次行动的免死及生命恢复比例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub death_guards: std::collections::BTreeMap<String, f64>,
    /// 先治疗再驱散负面的免死状态。其余免死状态先驱散再治疗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub heal_first_death_guards: std::collections::BTreeSet<String>,
    /// 按实例 ID 指定攻击白值，缺省使用入场面板 Stats.attack。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_attack: std::collections::BTreeMap<UnitId, f64>,
    /// 单位自身的生命白值。忆灵仅填独立部分，不含从主人继承的生命。
    /// 只有 BaseHpRatio 需要此输入。纯继承的忆灵显式填零。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_hp: std::collections::BTreeMap<UnitId, f64>,
    /// 速度增幅的计算基数。入场速度仍使用 Stats.speed。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_speed: std::collections::BTreeMap<UnitId, f64>,
    /// Unmodified base defense by unit ID for in-battle defense ratio changes.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_defense: std::collections::BTreeMap<UnitId, f64>,
    /// 施放者按目标实例登记的有限非负选敌分数。缺项时由选择规则决定是否参加抽取。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub target_scores: std::collections::BTreeMap<UnitId, std::collections::BTreeMap<UnitId, f64>>,
    /// Explicit initial actor variables; missing runtime reads are errors.
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub dynamic_values: std::collections::BTreeMap<
        UnitId,
        std::collections::BTreeMap<crate::variables::ValueKey, f64>,
    >,
    /// 各实例的私有变量布局。初值统一取自 dynamic_values，同一键的初值和局部槽共享数值。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub(crate) variable_keys: BTreeMap<UnitId, crate::variables::VariableLayout>,
    /// Empty uses one cycle of max_av. Otherwise their sum must equal max_av.
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub cycles: Vec<f64>,
    #[cfg_attr(feature = "diagnostics", serde(default = "one"))]
    /// 我方直接伤害的可选乘数，默认 1，取有限非负值。每次命中结算一次。
    pub ally_damage_factor: f64,
    /// 按 allies 顺序给出各角色的伤害百分比。空表表示全员使用原伤害。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub ally_damage_percent: Vec<DamagePercent>,
    /// 按 allies 顺序传入开战面板。空表关闭货币战争专属乘区。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub currency_wars: Vec<CurrencyWarsPanel>,
    /// 在开场效果前将货币战争复活单位绑定到现有轮次轴 `$countdown`。
    ///
    /// [Revival] 提供每人可用次数、生命恢复比例和每次请求扣除的 AV。
    /// 规则应用于初始参战队员，敌人和忆灵沿用各自配置。显式个人规则优先。
    /// 保命成功保留次数。死亡监听结算后仍无法战斗时才复活，再派发 [BattleEvent::Revive]。
    ///
    /// 同刻多人复活按结算顺序逐人扣减，最多用完本轮余额。实际时间、行动距离
    /// 及轮次暂停时间均保持不变。累计实际罚时见 [BattleResult::penalty_av]。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub currency_wars_revival: Option<Revival>,
    /// 与 allies 对齐，省略时按面板行内的出场顺序连续排列。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub ally_positions: Vec<BattlePosition>,
    /// 不参战的成员保留原阵容下标和面板，仅贡献运营已计入的羁绊。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub roster_only: std::collections::BTreeSet<usize>,
    /// 按我方单位 ID 列出以友方为主目标的招式 ID。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub ally_target_actions: std::collections::BTreeMap<UnitId, std::collections::BTreeSet<String>>,
    /// Basic and Skill actions reserved for explicit requests.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub request_only_actions: BTreeMap<UnitId, std::collections::BTreeSet<String>>,
    /// 允许手动选择所有可选友方，自动操作按施放者与招式读取偏好。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub ally_preferences: BTreeMap<UnitId, BTreeMap<String, AllyPreference>>,
    /// 施放者实例和动作对应的额外选友规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub ally_action_rules: BTreeMap<UnitId, BTreeMap<String, AllyActionRule>>,
    /// 玩家会话按单位和动作标识限制施放期间的终结技登记。未配置时沿用装配规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub action_input_permissions: BTreeMap<UnitId, BTreeMap<String, InputPermission>>,
    /// 指定前台队员的招式。按施放者、招式、队员配置自动权重，同分优先攻击力高者。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub ally_target_weights: BTreeMap<UnitId, BTreeMap<String, BTreeMap<UnitId, f64>>>,
    /// 优先选择首领和精英，同级优先持有指定状态的目标。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub strong_enemy_targets: BTreeMap<UnitId, BTreeMap<String, String>>,
    /// 按队员与动作登记自动选敌的属性和评分权重，仅在省略主目标时使用。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub break_blast_targets: BTreeMap<UnitId, BTreeMap<String, BlastScoring>>,
    /// 按施放者和动作登记的分段选敌评分。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub enemy_scores: BTreeMap<UnitId, BTreeMap<String, EnemyScore>>,
    /// 按施放者和动作限制敌方主目标，要求目标持有施放者本人给予的状态。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub required_enemy_marks: BTreeMap<UnitId, BTreeMap<String, String>>,
    /// 未指定主目标时，按我方单位 ID 和招式 ID 优先选择持有指定状态的敌人。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub enemy_target_modifiers:
        std::collections::BTreeMap<UnitId, std::collections::BTreeMap<String, String>>,
    /// 不参加自然回合，仍可响应插入请求和施放终结技。
    /// 停用的敌人和忆灵可声明零速度及零基础速度。零速敌人跳过随机入场延迟。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub inactive_turns: std::collections::BTreeSet<UnitId>,
    /// 生成观测时读取。未配置时使用自动显示。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub axis_visibility: Vec<AxisDisplay>,
    /// 这些单位的终结技由效果请求施放，手动与自动选招均跳过。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub trigger_only_ultimates: std::collections::BTreeSet<UnitId>,
    /// 这些单位的额外回合优先取得操作权。已指定动作时，先执行排在它之前的终结技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub uninterruptible_extra_turns: std::collections::BTreeSet<UnitId>,
    /// 指定执行者行动结束时也扣自身回合。同名动作和关联召唤物各自计时。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub turn_ticks_on_actor: std::collections::BTreeSet<UnitId>,
    /// 这些单位在我方行动期间暂缓自动终结技，保留手动插入窗口。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub auto_wait_for_team_action: std::collections::BTreeSet<UnitId>,
    /// 自动选招时，持有指定状态的队员跳过对应招式。手动操作仍可刷新。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub auto_skip_with_modifier: BTreeMap<UnitId, BTreeMap<String, String>>,
    /// 限制同单位、同动作的状态跳过规则。战技点低于阈值时才跳过，达到阈值时可刷新。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub auto_skip_below_sp: BTreeMap<UnitId, BTreeMap<String, u8>>,
    /// 按施放者和群攻动作登记自动评分，手动选招与额外施放不读取该表。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub auto_marked_attacks: BTreeMap<UnitId, BTreeMap<String, AutoMarkedAttack>>,
    /// 按施放者和动作登记扩散战技的自动选招规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub auto_blast_attacks: BTreeMap<UnitId, BTreeMap<String, AutoBlastAttack>>,
    /// 以当前最低生命比例为依据，按施放者与动作分别配置自动治疗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub auto_healing: BTreeMap<UnitId, BTreeMap<String, AutoHeal>>,
    /// 按施放者和动作名登记的自动选招与目标选项，建场时绑定到对应动作槽。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub automatic_actions: BTreeMap<UnitId, BTreeMap<String, AutoActionRule>>,
    /// 按单位和动作指定所需状态。true 要求持有，false 要求未持有。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub action_modifier_requirements: BTreeMap<UnitId, BTreeMap<String, (String, bool)>>,
    /// 这些队员在外部决策模式下也自动行动和插入终结技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub automatic_allies: std::collections::BTreeSet<UnitId>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 默认优先级（零）的监听器，按登记顺序执行。
    pub triggers: Vec<Trigger>,
    /// 同一事件内的非零优先级。用 [Mechanics::register_trigger_at] 登记。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub priority_triggers: BTreeMap<i32, Vec<Trigger>>,
    /// 插入能力的执行次序，按执行者和能力 ID 查找。与终结技选招、额外回合排序分开。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub insert_abilities: BTreeMap<UnitId, BTreeMap<String, InsertAbilityRule>>,
    /// 按执行者声明的插入行动顺序。未指定的终结技和额外回合使用普通优先级。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub insert_action_priorities: BTreeMap<UnitId, Vec<InsertActionRule>>,
    /// 参战队员在战场结算后持续检查的条件。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub persistent_listeners: Vec<PersistentListener>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 单位当前韧性或按单位关联的初始韧性。
    pub toughness: std::collections::BTreeMap<UnitId, f64>,
    /// 按单位 ID 组装的击破公式用最大韧性，与其 `stance_unit` 同单位。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub max_toughness: std::collections::BTreeMap<UnitId, f64>,
    /// 同一阶段内连续的主韧性条数，默认一条。每条共用 max_toughness。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub toughness_bars: std::collections::BTreeMap<UnitId, u8>,
    /// 精英及首领使用对应的裂伤比例和风化层数。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub elite_enemies: std::collections::BTreeSet<UnitId>,
    /// 明确标记的首领，包含没有阶段切换的首领。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub boss_enemies: std::collections::BTreeSet<UnitId>,
    /// Enemies that restore their main gauge during a natural turn opening.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub toughness_recovery: std::collections::BTreeSet<UnitId>,
    /// 按实例 ID 绑定终结技资源。每个持有者共用一份余额，所有终结技的普通能量费用须为零。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub resources: std::collections::BTreeMap<UnitId, ResourceDefinition>,
    /// 指定变身前的终结技门槛，变身后替换普攻并停用战技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    #[cfg_attr(feature = "diagnostics", serde(rename = "ultimate_forms"))]
    pub resource_forms: std::collections::BTreeMap<UnitId, UltimateForm>,
    /// 按角色实例登记额外容量所需的修饰与生效时的终结技资源上限。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub resource_overflow: BTreeMap<UnitId, (String, f64)>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 按单位 ID 关联的终结技优先级。
    pub ultimate_priority: std::collections::BTreeMap<UnitId, i32>,
    /// Explicit tie policy pending game observation; never inferred from numeric values.
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub larger_priority_first: bool,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 是否先处理同刻的单位行动及即时插入。
    pub unit_before_cycle: bool,
}

impl Mechanics {
    pub(crate) fn input_permission(&self, owner: UnitId, action: &Action) -> InputPermission {
        self.action_input_permissions
            .get(&owner)
            .and_then(|actions| actions.get(&action.id))
            .copied()
            .unwrap_or_else(|| self.characters.input_permission(owner, action.kind))
    }

    /// 用指定的基础抗性补齐单位缺少的七元素抗性，保留已有抗性和增伤。
    ///
    /// 当配装约定各元素共用普通抗性时，在完成静态面板后传入
    /// [`Stats::resistance`]。需要复制主人面板的忆灵应在此后装配。
    /// 手写场景可按需调用，战斗结算仍逐元素检查面板。
    ///
    /// ```
    /// use battle_core::{elements::Element, model::{Mechanics, UnitId}};
    ///
    /// let mut rules = Mechanics::default();
    /// let id = UnitId(0);
    /// rules.fill_missing_element_resistances(id, 0.1);
    /// rules.fill_missing_element_resistances(id, 0.3);
    /// let panel = &rules.element_profiles[&id];
    /// assert_eq!(panel.resistance[&Element::Ice], 0.1);
    /// assert_eq!(panel.resistance.len(), 7);
    /// assert!(panel.damage_bonus.is_empty());
    /// ```
    pub fn fill_missing_element_resistances(&mut self, id: UnitId, base: f64) {
        use crate::elements::{Element, ElementProfile};

        let panel = self
            .element_profiles
            .entry(id)
            .or_insert_with(|| ElementProfile {
                damage_bonus: BTreeMap::new(),
                resistance: BTreeMap::new(),
            });
        for element in Element::ALL {
            panel.resistance.entry(element).or_insert(base);
        }
    }

    pub(crate) fn modifier_id_in_use(&self, id: &str) -> bool {
        self.modifier_definitions.contains_key(id) || self.status_rules.contains_key(id)
    }

    /// 定义与可选的状态规则共用一个 ID。重名时保留原配置，由调用方报告冲突。
    pub(crate) fn register_modifier<'a>(
        &mut self,
        id: &'a str,
        definition: crate::modifiers::ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<(), &'a str> {
        if self.modifier_id_in_use(id) {
            return Err(id);
        }
        self.modifier_definitions.insert(id.into(), definition);
        if let Some(rule) = status {
            self.status_rules.insert(id.into(), rule);
        }
        Ok(())
    }
}

#[cfg(feature = "diagnostics")]
/// 返回诊断文件中伤害系数的默认值一。
fn one() -> f64 {
    1.0
}

/// 终结技资源的初值、写入上限和施放条件。
///
/// 激活仅补足门槛，保留超额部分。普通施放在行动开始前扣费一次。
/// 资源增减按点数结算，独立于普通能量回复效率。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ResourceDefinition {
    /// 独立余额的入场值，范围为零至普通上限。绑定动态变量时填零，初值取该变量。
    pub initial: f64,
    /// 普通写入上限，须为有限正数。
    pub maximum: f64,
    /// 受欢愉提拔时使用的写入上限，须大于或等于普通上限。
    pub promoted_maximum: Option<f64>,
    /// 施放所需余额，须为正数且不超过普通上限。
    pub threshold: f64,
    /// 施放时支付的点数，须为正数且不超过门槛。无费用时免费施放仍须达到门槛。
    pub cost: Option<f64>,
    /// 绑定持有者已声明的动态变量。变量初值须在零至普通上限之间。
    /// 绑定时 `cost` 须为 `None`，扣减由角色效果结算，所有读写共用该变量。
    pub dynamic_key: Option<crate::variables::ValueKey>,
}

impl ResourceDefinition {
    /// 固定费用的独立余额。达到门槛后施放，实际支付同样的点数。
    pub fn paid(initial: f64, maximum: f64, cost: f64) -> Self {
        Self {
            initial,
            maximum,
            threshold: cost,
            cost: Some(cost),
            promoted_maximum: None,
            dynamic_key: None,
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct UltimateForm {
    pub modifier: String,
    /// 变身前所需余额，变身后按 ResourceDefinition.threshold 判断。两种形态实付相同。
    pub initial_threshold: f64,
    pub enhanced_basic: String,
}

impl Scenario {
    pub(crate) fn validate_basic_enhancements(&self) -> Result<(), String> {
        for (owner, rule) in &self.mechanics.basic_enhancements {
            if !self
                .allies
                .get(owner.index())
                .is_some_and(|unit| rule.valid_for(&unit.actions))
            {
                return Err(format!("invalid basic enhancement for {owner:?}"));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_ultimate_resources(&self) -> Result<(), String> {
        for (id, rule) in &self.mechanics.resources {
            if !rule.maximum.is_finite()
                || !(0.0..=rule.maximum).contains(&rule.initial)
                || !(rule.threshold > 0. && rule.threshold <= rule.maximum)
                || rule
                    .cost
                    .is_some_and(|cost| !(cost > 0. && cost <= rule.threshold))
                || rule
                    .promoted_maximum
                    .is_some_and(|max| !max.is_finite() || max < rule.maximum)
            {
                return Err(format!("invalid ultimate resource for {id:?}"));
            }
            if let Some(key) = &rule.dynamic_key {
                if key.is_empty()
                    || rule.initial != 0.
                    || rule.cost.is_some()
                    || !self
                        .mechanics
                        .dynamic_values
                        .get(id)
                        .and_then(|values| values.get(key))
                        .is_some_and(|value| (0.0..=rule.maximum).contains(value))
                {
                    return Err(format!(
                        "invalid dynamic ultimate threshold for {id:?} ({key:?})"
                    ));
                }
            }
        }
        for (id, (modifier, maximum)) in &self.mechanics.resource_overflow {
            if !maximum.is_finite()
                || !self
                    .mechanics
                    .resources
                    .get(id)
                    .is_some_and(|r| *maximum > r.maximum)
                || !self.mechanics.modifier_definitions.contains_key(modifier)
            {
                return Err(format!("invalid ultimate resource overflow for {id:?}"));
            }
        }
        for (id, form) in &self.mechanics.resource_forms {
            if form.modifier.trim().is_empty()
                || form.enhanced_basic.trim().is_empty()
                || !self
                    .mechanics
                    .resources
                    .get(id)
                    .is_some_and(|r| (r.threshold..=r.maximum).contains(&form.initial_threshold))
                || !self.allies.get(id.index()).is_some_and(|u| {
                    u.actions
                        .iter()
                        .any(|a| a.kind == ActionKind::Basic && a.id == form.enhanced_basic)
                })
            {
                return Err(format!("invalid ultimate form for {id:?}"));
            }
        }
        for id in self.mechanics.resources.keys() {
            let Some(unit) = self.allies.get(id.index()).or_else(|| {
                self.waves
                    .iter()
                    .flatten()
                    .chain(self.mechanics.memosprites.iter().map(|s| &s.unit))
                    .find(|u| u.id == *id)
            }) else {
                return Err(format!("ultimate resource needs a unique unit {id:?}"));
            };
            let mut ultimates = unit
                .actions
                .iter()
                .filter(|a| a.kind == ActionKind::Ultimate)
                .peekable();
            // 后续阶段可以替换整张动作表，其费用由 validate_enemy_phases 按阶段校验。
            if ultimates.peek().is_none()
                && !self
                    .mechanics
                    .enemy_phases
                    .get(id)
                    .into_iter()
                    .flatten()
                    .filter_map(|phase| phase.actions.as_ref())
                    .flatten()
                    .any(|a| a.kind == ActionKind::Ultimate)
            {
                return Err(format!("ultimate resource for {id:?} requires an ultimate"));
            }
            if let Some(action) = ultimates.find(|a| a.energy_cost != 0.0) {
                return Err(format!(
                    "ultimate resource for {id:?} requires zero energy_cost on {:?}",
                    action.id
                ));
            }
        }
        Ok(())
    }
}

/// 替换常规治疗与护盾发放，倍率按加成后的理论量计算。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct SupportCost {
    pub ratio: f64,
    pub max_hp_fraction: f64,
    /// 以当前生命上限为准，同时增加转化率和易伤。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hp_steps: Option<HpStepBonus>,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct HpStepBonus {
    pub threshold: f64,
    pub step: f64,
    pub bonus: f64,
}

impl SupportCost {
    pub(crate) fn is_valid(&self) -> bool {
        self.ratio.is_finite()
            && self.ratio > 0.0
            && self.max_hp_fraction > 0.0
            && self.max_hp_fraction <= 1.0
            && self.hp_steps.is_none_or(|s| {
                s.threshold.is_finite()
                    && s.threshold >= 0.0
                    && s.step.is_finite()
                    && s.step > 0.0
                    && s.bonus.is_finite()
                    && s.bonus >= 0.0
            })
    }

    pub(crate) fn extra(&self, max_hp: f64) -> f64 {
        self.hp_steps.map_or(0.0, |s| {
            ((max_hp - s.threshold).max(0.0) / s.step).floor() * s.bonus
        })
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct HpOccupation {
    pub owner: UnitId,
    pub loss_ratio: f64,
    pub minimum: f64,
    pub phase_retention: f64,
    pub phase_limit: f64,

    /// 禁止占据生命的目标，包括仍由共享生命主单位承受损血的从属单位。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub excluded: std::collections::BTreeSet<UnitId>,
}

impl HpOccupation {
    pub(crate) fn validate(&self, scene: &Scenario) -> Result<(), String> {
        if !scene.is_participant(self.owner.index())
            || !(0.0..=1.0).contains(&self.loss_ratio)
            || !(0.0..=1.0).contains(&self.phase_retention)
            || !(0.0..1.0).contains(&self.phase_limit)
            || !(0.0..=self.phase_limit).contains(&self.minimum)
        {
            return Err("invalid HP occupation rule".into());
        }

        for &id in &self.excluded {
            if scene.enemy(id).is_none() {
                return Err(format!("unknown enemy {id} in hp_occupation.excluded"));
            }
        }
        Ok(())
    }
}

impl Default for Mechanics {
    /// 创建所属类型的默认配置或空运行集合。
    fn default() -> Self {
        Self {
            queue_capacity: None,
            enemy_reserves: Default::default(),
            shared_hp_reserves: Default::default(),
            detached_formations: Default::default(),
            enemy_phases: Default::default(),
            mind_control: None,
            control_actions: Default::default(),
            control_by_holder: Default::default(),
            control_basics: Default::default(),
            action_replacements: Default::default(),
            scheduled_events: vec![],
            mind_control_resistant: Default::default(),
            mind_control_fallback: Default::default(),
            mind_control_hits: Default::default(),
            mind_control_excluded: Default::default(),
            skill_point_substitutes: Default::default(),
            free_skill_modifiers: Default::default(),
            basic_enhancements: Default::default(),
            trait_status: Vec::new(),
            battle_profiles: Default::default(),
            charge_sequences: BTreeMap::new(),
            combo_sequences: BTreeMap::new(),
            challenge_weights: Default::default(),
            challenge_reduction: None,
            controlled_summons: Default::default(),
            transformations: Default::default(),
            self_target_actions: Default::default(),
            support_costs: Default::default(),
            opening_enemy_hp_loss_percent: 0,
            opening_ally_shield_percent: Vec::new(),
            shield_bonuses: Default::default(),
            enemy_spawn_delay_ratios: Vec::new(),
            memosprites: vec![],
            supply_only_memosprites: Default::default(),
            memosprite_lethal_guards: Default::default(),
            front_lethal_guards: Default::default(),
            breath_sequences: Default::default(),
            memosprite_status_links: vec![],
            memosprite_inheritance: Default::default(),
            traditional_summons: vec![],
            opening_battle_event: None,
            starskiff: None,
            aha_moment: None,
            elation_skills: BTreeMap::new(),
            banger_guards: BTreeMap::new(),
            finale: None,
            characters: crate::InstalledRules::default(),
            hp_occupation: None,
            reporter_photos: Default::default(),
            natural_weaknesses: Default::default(),
            modifier_weaknesses: Default::default(),
            element_profiles: Default::default(),
            modifier_definitions: Default::default(),
            status_rules: Default::default(),
            shared_phases: Default::default(),
            phase_members: Default::default(),
            modifier_triggers: Default::default(),
            modifier_target_triggers: Default::default(),
            modifier_damage_snapshots: Default::default(),
            damage_shares: Default::default(),
            attack_damage_shares: Default::default(),
            team_damage_shares: Default::default(),
            control_resists: Default::default(),
            death_guards: Default::default(),
            heal_first_death_guards: Default::default(),
            base_attack: Default::default(),
            base_hp: Default::default(),
            base_speed: Default::default(),
            base_defense: Default::default(),
            target_scores: Default::default(),
            dynamic_values: Default::default(),
            variable_keys: Default::default(),
            cycles: vec![],
            ally_damage_factor: 1.0,
            ally_damage_percent: Vec::new(),
            currency_wars: Vec::new(),
            currency_wars_revival: None,
            ally_positions: Vec::new(),
            roster_only: Default::default(),
            ally_target_actions: Default::default(),
            request_only_actions: Default::default(),
            ally_target_weights: Default::default(),
            ally_preferences: Default::default(),
            ally_action_rules: Default::default(),
            action_input_permissions: Default::default(),
            strong_enemy_targets: Default::default(),
            break_blast_targets: Default::default(),
            enemy_scores: Default::default(),
            required_enemy_marks: Default::default(),
            enemy_target_modifiers: Default::default(),
            inactive_turns: Default::default(),
            axis_visibility: Vec::new(),
            trigger_only_ultimates: Default::default(),
            uninterruptible_extra_turns: Default::default(),
            turn_ticks_on_actor: Default::default(),
            auto_wait_for_team_action: Default::default(),
            auto_skip_with_modifier: Default::default(),
            auto_skip_below_sp: Default::default(),
            auto_marked_attacks: Default::default(),
            auto_blast_attacks: Default::default(),
            auto_healing: Default::default(),
            automatic_actions: Default::default(),
            action_modifier_requirements: Default::default(),
            assist_skills: Default::default(),
            automatic_allies: Default::default(),
            triggers: vec![],
            priority_triggers: BTreeMap::new(),
            insert_abilities: BTreeMap::new(),
            insert_action_priorities: BTreeMap::new(),
            persistent_listeners: vec![],
            toughness: Default::default(),
            max_toughness: Default::default(),
            toughness_bars: Default::default(),
            elite_enemies: Default::default(),
            boss_enemies: Default::default(),
            toughness_recovery: Default::default(),
            resources: Default::default(),
            resource_forms: Default::default(),
            resource_overflow: Default::default(),
            ultimate_priority: Default::default(),
            larger_priority_first: false,
            unit_before_cycle: false,
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 单次首波插入动作的独立来源。
pub struct OpeningBattleEvent {
    /// 本场唯一的来源 ID，用于事件和伤害归属。
    pub id: String,
    /// 已组装的伤害来源面板。
    pub stats: Stats,
    /// 以资源费用与收益均为零的 follow_up 动作承载顺序效果。
    pub action: Action,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// Assembled S2 fleet event inputs for the battle.
pub struct Starskiff {
    /// Unique event identity, normally the source-config ID.
    pub id: String,
    /// Effective panel, including the event's final speed.
    pub stats: Stats,
    /// 星槎的元素加成独立于场上单位。
    pub element_profile: crate::elements::ElementProfile,
    /// IDs of eligible starting allies. Their traditional summons also contribute.
    pub members: Vec<UnitId>,
    /// Assembled base damage per opponent for the Fire portion.
    pub fire_base_damage: f64,
    /// Raw fleet trait level. The extra split is enabled from level two.
    pub trait_level: u8,
    /// Fraction of the recorded damage used as the total of the extra split.
    pub true_damage_ratio: f64,
}

/// 同阵营成员共享的计数和阶段。每场战斗独立保存进度。
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct SharedPhase {
    /// 是否属于敌方。
    pub enemy: bool,
    /// 同阵营单位每次触发该事件累计一点。
    pub gain: BattleEvent,
    /// 达到该值时插入阶段切换。阈值为 1 到 10000，且不能超过进度状态的层数上限。
    pub threshold: u32,
    /// 成员发生此事件时提前退出。
    pub exit: Option<BattleEvent>,
    /// 独立倒计时的速度。省略时由成员退出结束阶段。
    pub speed: Option<f64>,
    /// 切换在插入能力队列中的优先级。
    pub priority: InsertAbilityPriority,
    /// 成员显示进度的状态。
    pub progress: String,
    /// 成员进入阶段时获得的状态。
    pub active: String,
}

/// 攻击期间可承接伤害的状态施加者。分摊比例登记在 [Mechanics::damage_shares]。
///
/// ```
/// use battle_core::model::{AttackShareRecipient, Mechanics};
/// let mut m = Mechanics::default();
/// m.damage_shares.insert("guard".into(), 1.);
/// m.attack_damage_shares.insert("guard".into(), AttackShareRecipient::AliveOrPendingZero);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AttackShareRecipient {
    /// 仅存活时承接。
    Alive,
    /// 已归零、仍在处理本次濒死的单位也可承接。完成退场后失效。
    AliveOrPendingZero,
}
