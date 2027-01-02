//! 编队格与战斗中的选中规则。格号从零开始，前后台各自编号。
use super::*;
use std::collections::BTreeMap;

/// 场景校验和运行时绑定使用同一个角色实例及动作名查找规则。
pub(crate) fn action_rule<'a, T>(
    owner: UnitId,
    id: &str,
    rules: &'a BTreeMap<UnitId, BTreeMap<String, T>>,
) -> Option<&'a T> {
    rules.get(&owner)?.get(id)
}

pub(super) fn unique_action<'a>(actions: &'a [Action], id: &str) -> Option<&'a Action> {
    let mut named = actions.iter().filter(|action| action.id == id);
    let action = named.next()?;
    named.next().is_none().then_some(action)
}

fn basic_or_skill(actions: &[Action], id: &str) -> bool {
    unique_action(actions, id).is_some_and(|a| a.kind.is_turn_action())
}

mod automatic;
pub use automatic::*;

/// 4.8 自动选敌的单攻评分来源。旧场景沿用以削韧为主的评分。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum SingleAttackScoring {
    /// BasePp_Sam_SingleAttack 按韧性和弱点评分。
    #[default]
    Toughness,
    /// 植入弱点的扩散攻击。综合敌人强度、弱点、锁韧、击破状态和可选邻位数。
    ImplantBlast,
    /// BasePp_Common_SingleAttack 按当前生命比例及敌人强度评分。
    Health,
    /// 沿用生命曲线，直接采用指定底分，适合与独立加分组合。
    HealthWithBase { fixed: u8 },
    /// 普通单攻评分叠加 Add01_Common_BuffDOT 的一半分值。
    HealthWithDotBonus,
    /// 目标弱点种类数达到下限时，给普通单攻评分加分。
    HealthWithWeaknessBonus {
        /// 天然和临时弱点去重后的最低种类数。
        minimum: u8,
        /// 达到下限后增加的固定分值。
        bonus: u8,
    },
    /// 生命比例越高分值越高，再乘敌人强度系数。
    HighHealth,
    /// 普通单攻评分另加一成强敌优先分。
    HealthWithStrength,
    /// 七成生命时得分最高，适用于终结技的单攻项。
    MidHealth,
    /// 七成生命曲线按敌人强度缩放，省去独立强敌项。
    MidHealthScaled,
    /// 七成生命时得分最高，乘强度系数后另加两成强敌优先分。
    MidHealthWithStrength,
    /// 单攻和弱点按百分比计，邻位直接乘第三项。强敌每档额外增加指定分值。
    HealthWithNeighborFactor { strength: u8 },
}

/// 自动治疗的选招依据。手动操作仍可指定任意合法目标。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum AutoHeal {
    /// 最低生命比例达到阈值或更低时施放。
    AtMost(f64),
    /// 指定排有可选单位的生命比例不高于阈值时施放。按当前格位判断，包含该排可选的忆灵。
    AtMostOnRow {
        /// 需要治疗的排。
        row: BattleRow,
        /// 闭区间 0 到 1 内的生命比例。
        limit: f64,
    },
    /// 以可选队友的最低生命比例在折线各点间插值。得分须为正，指定普攻可用时还须高于普攻最高分。
    CompareAttack {
        curve: Vec<(f64, f64)>,
        attack: String,
    },
}

/// 扩散与单攻共用的自动选敌评分。权重依次为单攻、弱点击破和邻位。
/// 默认按百分比计算，HealthWithNeighborFactor 直接读取邻位倍率。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BlastScoring {
    /// 攻击元素，用于匹配目标的天然与植入弱点。
    pub element: crate::elements::Element,
    /// 单攻项的算法，独立的强敌加分可以在单攻权重为零时生效。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub single: SingleAttackScoring,
    pub weights: [u8; 3],
    /// 后台默认选敌对当前生命最低者额外加一分。
    pub prefer_lowest_hp: bool,
}

impl BlastScoring {
    /// 大丽花与击破扩散选择器共用的单攻、邻位权重。
    pub(crate) const BREAK: [u8; 3] = [20, 0, 80];
    /// 翡翠的弱点击破、邻位权重，固定分占三成。
    pub const WEAK_BREAK: [u8; 3] = [0, 30, 40];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum BattlePosition {
    /// 己方按阵容编辑从左到右编号，拘束期间保留原格。
    Line { row: BattleRow, slot: usize },
    /// 后援可接受友方主动选择，不参与横排扩散。
    Support,
    /// 界外排除双方主动选择。
    Beyond,
}

/// 按槽号确定一排的两端。调用方根据观察方向绑定左右，两侧共用同一套坐标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum FormationEnd {
    /// 从小槽号向大槽号数。
    LowSlot,
    /// 从大槽号向小槽号数。
    HighSlot,
}

/// 偶数人时，调用方指定中间两人中谁满足 [TeamPosition::Middle]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EvenMiddle {
    /// 只承认奇数人时的唯一中位。
    Neither,
    /// 两人都符合。
    Both,
    /// 取靠近指定端的一人。
    Near(FormationEnd),
}

/// [Condition::AtTeamPosition] 在指定排内检查的阵位。
///
/// 实际槽和相邻关系保留空格。有序位置按 [TargetOrder::Formation] 的顺序数存活实例，
/// 包含暂时不可选者，同槽按入场先后排序。候选筛选和数量限制不改变整排的次序。
///
/// 绑定 4.8.0 阵位条件时，先确定目标、阵营、排和观察方向。已知绝对格用 [Self::Slot]，
/// 已知从哪端数第几人用 [Self::FromEnd]。左右半排与中位可在 [Condition::All] 中相交。
/// 例如从小槽号端起算，第二人对应 `FromEnd { end: FormationEnd::LowSlot, offset: 1 }`。
/// 取反时用 [Condition::Not] 包住完整的阵位条件。省略类型、方向和中位的游戏语义仍待核实。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(rename_all = "snake_case", deny_unknown_fields)
)]
pub enum TeamPosition {
    /// 与 [TargetArea::Slot] 相同的零基槽号。
    Slot(usize),
    /// 距指定端的有序位置。端点本身偏移为零，第二、三人偏移为一、二。
    FromEnd {
        /// 起算端。
        end: FormationEnd,
        /// 排在目标之前的人数，超出本排时无人匹配。
        offset: usize,
    },
    /// 靠近指定端的一半，奇数人时排除正中一人。
    Half(FormationEnd),
    /// 奇数人取正中一人，偶数人按指定规则判断。
    Middle {
        /// 两个中位的取舍。
        even: EvenMiddle,
    },
    /// 两边相邻的实际格都有人。可与半排组合，筛选靠某端且两侧有邻居的单位。
    Flanked,
}

/// 相对施放者选择阵营。固定按玩家方或敌方判断条件时用 [`Condition::OnBattleSide`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum TargetSide {
    /// 与施放者同阵营。是否包含本人由 [`TargetSelection::exclude_self`] 控制。
    Friendly,
    /// 施放者的对方阵营。不能与只适用于友方的固定队员下标组合。
    Opposing,
}

/// 用技能主目标声明单体或扩散，或直接覆盖一侧的全部普通候选。
///
/// 用 [`Self::with_effects`] 构造 [`Effect::WithTargets`]，子效果通过
/// [`Target::ContextTarget`] 读取本次接收者。扩散中心和邻位都执行子效果，
/// 边界外或空缺的格子跳过。可手动指定最左或最右的单位，见
/// [`crate::engine::BattleSession::submit_targeted`]。
///
/// 要限制人数或调整顺序，先调用 [`Self::selection`]。用 [`TargetSelection::pattern`]
/// 查询单个选区，用 [`Action::target_pattern`] 查询整招。群体只剩一个候选时仍为群体。
///
/// # 生成友方扩散选区
///
/// ```
/// use battle_core::model::{Effect, Target, TargetArea, TargetPattern, TargetSide};
///
/// let area = TargetPattern::Blast.selection(TargetSide::Friendly);
/// assert_eq!(area.area, TargetArea::AbilityBlast);
/// assert_eq!(area.pattern(), Some(TargetPattern::Blast));
/// let restore = TargetPattern::Blast.with_effects(
///     TargetSide::Friendly,
///     vec![Effect::Energy { target: Target::ContextTarget, amount: 5. }],
/// );
/// assert!(matches!(restore, Effect::WithTargets { selection, .. } if selection == area));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetPattern {
    /// 仅技能主目标。
    Single,
    /// 技能主目标及同排左右各一格。友方用 [`TargetArea::AbilityBlast`]，对方用 [`TargetArea::Blast`]。
    Blast,
    /// 指定阵营的全部普通候选。
    All,
}

impl TargetPattern {
    /// 生成可继续设置排序或交给 [`Effect::WithFilteredTargets`] 的选区。创建时不读取战场或使用随机数。
    pub fn selection(self, side: TargetSide) -> TargetSelection {
        let area = match (self, side) {
            (Self::Single, _) => TargetArea::Primary,
            (Self::Blast, TargetSide::Opposing) => TargetArea::Blast,
            (Self::Blast, TargetSide::Friendly) => TargetArea::AbilityBlast,
            (Self::All, _) => TargetArea::All,
        };
        TargetSelection {
            area,
            ..TargetSelection::new(side)
        }
    }

    /// 构造按选中顺序执行子效果的 [`Effect::WithTargets`]。
    /// 用 [`Target::ContextTarget`] 指向当前目标，用 [`crate::expression::TargetContextField::IsPrimary`]
    /// 区分扩散中心和邻位。单体和扩散会声明主目标的阵营，同一选人窗口声明两侧中心会使建场失败。
    pub fn with_effects(self, side: TargetSide, effects: Vec<Effect>) -> Effect {
        Effect::WithTargets {
            selection: self.selection(side),
            effects,
        }
    }
}

/// 排序和抽取前的候选范围。可按技能主目标、当前选中的单位、阵位或命中记录定位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[derive(Default)]
pub enum TargetArea {
    /// 从该侧通常可选的目标中筛选。要覆盖暂时不可选的单位，显式选择包含它们的范围。
    #[default]
    All,
    /// 技能在指定阵营中绑定的主目标。与按阵位取第一个候选区分。
    Primary,
    /// 本次技能绑定的友方主目标及其左右相邻格。仅选邻位用 [`Self::AbilitySplash`]。
    AbilityBlast,
    /// 在场存活单位，包括临时不可选者。用于入场计数和光环，界外单位仍需单独指定。
    AllIncludingUnselectable,
    /// 在全体选区中纳入仍在场且等待死亡判定的单位。临时不可选者由调用方另行指定。
    /// 选中后可读取目标状态，继续造成伤害仍遵循 [`crate::model::Effect::DeferDeathSettlement`] 的范围。
    AllIncludingPendingDeath {
        /// 同 [`Self::AllIncludingUnselectable`]，保留阵营、后援和界外限制。
        include_unselectable: bool,
    },
    /// 指定前排或后排。与只选原始队员的 [`Self::RosterRow`] 区分。
    Row(BattleRow),
    /// 间接效果覆盖我方指定排的存活单位，含该排忆灵与暂时不可选者。
    RowIncludingUnselectable(BattleRow),
    /// 指定排的我方阵容角色，排除动态入场的忆灵。
    RosterRow(BattleRow),
    /// 当前参战角色，排除忆灵和战斗事件，包含代理原主的实体。
    Participants,
    /// 间接效果覆盖该排所有存活阵容角色，包含暂时不可选者，排除忆灵。
    RosterRowIncludingUnselectable(BattleRow),
    /// 指定阵位。每排从零编号，换位后跟随格子上的单位。
    Slot {
        row: BattleRow,
        slot: usize,
    },
    /// 按阵容队员的战斗身份指定友方，包括后援。
    Ally(UnitId),
    /// 按战斗身份对队员施加间接效果，可覆盖暂时不可选的队友和后援，排除界外单位。
    AllyIncludingUnselectable(UnitId),
    /// 指定队员及其同排左右各一格。选中后援时只作用于本人。
    AllyBlast(UnitId),
    /// 以当前选中的友方为中心，包含本人及同排左右各一格。
    ContextAllyBlast,
    Support,
    /// 明确指定界外单位的间接效果。
    Beyond,
    /// 自身左右各一格。
    Neighbors,
    /// 本次技能绑定的友方主目标左右相邻格。
    AbilitySplash,
    /// 本人或队友的直接 AfterAttack 回调中，本次攻击实际命中的可选敌人。
    AttackTargets,
    /// 排队时冻结的原主目标和副目标。使用时按指定阵营和在场资格过滤。
    InsertTargets,
    /// 复用本次施放的初选或最近一次 [Effect::CaptureSkillTargets] 的名单。
    /// 沿用原中心与邻位顺序，过滤退场和换命的实例，再应用本次筛选、排序和随机抽取。
    SkillTargets,
    /// 同 [`Self::AttackTargets`]，并保留命中名单内仍在场且等待死亡判定的单位。
    AttackTargetsIncludingPendingDeath,
    /// 敌方主目标及左右各一格。
    Blast,
    /// 仅敌方主目标左右各一格。
    Splash,
    /// 当前 ContextTarget 及其左右各一格。弹射内可跟随每段落点。
    ContextBlast,
    /// 仅当前 ContextTarget 左右各一格。归零邻位须在同一延迟死亡窗口中登记才能继续命中。
    /// 插入动作和独立监听使用自己的窗口。
    ContextSplash,
    /// 事件目标左右相邻的敌人，中心归零时仍按其原格定位。
    EventSplash,
}

impl TargetArea {
    /// 选区预判与执行共用的濒死可见性。施加效果时仍按效果自身的资格判定。
    pub(crate) fn includes_pending_death(self) -> bool {
        matches!(
            self,
            Self::AllIncludingPendingDeath { .. } | Self::AttackTargetsIncludingPendingDeath
        )
    }
}

/// 候选通过筛选后使用的排序或抽取方式。用 [`TargetSelection::count`] 限制人数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[derive(Default)]
pub enum TargetOrder {
    /// 依阵位排序。包含中心的扩散先取中心，再按阵位取邻位。人数有限时从排序结果的开头取人。
    #[default]
    Formation,
    /// 当前生命点数从低到高，适合比较绝对剩余生命。
    LowestHp,
    /// 当前生命占上限的比例从低到高，适合比较不同生命上限的队员。
    LowestHpRatio,
    /// 优先选无盾且生命值最低者，否则选总护盾最低者。平局时随机取一人。
    LowestShield,
    /// 按当前生命值的绝对点数从高到低排列。
    HighestHp,
    /// 按当前生命占上限的比例从高到低排列，平局沿用阵位顺序。
    HighestHpRatio,
    /// 先取最高敌人等级，再取当前生命最高者。同分时等概率抽取一人。
    StrongestRandom,
    /// 选择当前增益实例最多的单位，同分时等概率抽取一人。
    HighestBuffCountRandom,
    /// 按生命上限从高到低排列，与已损失的生命无关。
    HighestMaxHp,
    /// 从可选敌人中选一个击破扩散中心。邻位占 0.8，属性削韧与敌人强度占 0.2。
    /// 开启后台偏好时，当前生命最低的首名候选额外加 1 分。
    BreakBlast {
        element: crate::elements::Element,
        prefer_lowest_hp: bool,
    },
    /// 攻击力由高到低。
    HighestAttack,
    /// 参战队员优先按开战者、其次按当前击破特攻从高到低。
    OpenerOrHighestBreak,
    /// 速度由高到低。
    Fastest,
    /// 按存活、可行动单位的普通行动轴剩余行动值从小到大排序。相同时沿用行动轴调度顺序。
    NextAction,
    /// 从候选中随机选择。是否允许同一人重复出现由 [`TargetSelection::repeat`] 指定。
    Random,
    /// 从施放者登记的目标分数中取最高分，平分时等概率抽一人。
    /// 无人有分数时按阵位取首人。
    HighestScore,
    /// 按当前前台强度乘登记分数选一名队友，平分时等概率抽取。需要目标的货币战争面板。
    HighestFrontPowerScore,
    /// 按非负目标分数抽取一人，全部为零时等概率选择。
    WeightedScore,
    /// 按 [Mechanics](crate::model::Mechanics::target_orders) 中指定编号的键依次比较，最后按阵位裁决。
    Stable(u16),
}

/// 稳定排序的一项。按声明顺序比较，只有前项相等时才比较下一项。
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum TargetSortKey {
    /// 指定状态在各来源的总层数降序。无状态按零层。
    MostStacks(String),
    /// 当前生命点数降序。
    HighestHp,
    /// 当前生命点数升序。
    LowestHp,
    /// 单位等级降序。
    HighestLevel,
    /// 敌人阶位降序，首领、精英、普通依次排列。
    HighestRank,
}

impl TargetOrder {
    /// 需要保留全部候选直至评分或抽取的顺序。并列者共享实际抽取的机会。
    pub(crate) fn may_draw(self) -> bool {
        matches!(
            self,
            Self::Random
                | Self::HighestScore
                | Self::HighestFrontPowerScore
                | Self::WeightedScore
                | Self::LowestShield
                | Self::StrongestRandom
                | Self::HighestBuffCountRandom
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 指定一次选人的阵营、范围、顺序和数量。
///
/// 执行 [`Effect::WithTargets`] 时，先按 `side` 和 `area` 产生候选，再排序和抽取。
/// [`Effect::WithFilteredTargets`] 在排序前逐人检查条件。最终名单保留重复项，
/// 执行期间跳过失效位置，其余位置的序号和分摊份额保持不变。用 [`crate::expression::TargetContextField::SelectionCount`]
/// 读取名单长度，用 [`EventValue::TargetCount`] 读取本次攻击实际命中的不同单位数。
///
/// # 优先照顾生命比例最低的另一位队友
///
/// ```
/// use battle_core::model::{TargetOrder, TargetSelection, TargetSide};
/// let mut heal = TargetSelection::new(TargetSide::Friendly);
/// heal.exclude_self = true;
/// heal.order = TargetOrder::LowestHpRatio;
/// heal.count = Some(1);
/// assert_eq!(heal.pattern(), None); // 选出一人，目标由当时的生命比例决定。
/// ```
///
/// # 有放回的随机抽取
///
/// `repeat` 要求 [`TargetOrder::Random`] 和正数次数。下面只有一名敌人，
/// 两次都选中它。用 [`crate::expression::TargetContextField::TargetIndex`] 区分两次入选。
/// 攻击力为 10，第一击造成 10 点伤害，第二击造成 20 点。
/// 队友在每次命中结束时按本击伤害回能，第二笔只剩 5 点可用容量。
///
/// ```
/// use battle_core::{
///     engine::simulate,
///     expression::{Expression, TargetContextField},
///     model::*,
/// };
/// # let unit = |id, speed| Unit {
/// #     id: UnitId(id), initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
/// #     stats: Stats {
/// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
/// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
/// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
/// #         damage_reduction: 0., independent_multiplier: 1., toughness_broken: true,
/// #         healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// #     },
/// #     actions: vec![Action {
/// #         id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
/// #         energy_cost: 0., energy_gain: 0., preselection: None, effects: vec![],
/// #     }],
/// # };
/// # let mut scene = Scenario {
/// #     mechanics: Mechanics::default(), max_av: 500., max_actions: 1,
/// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     allies: vec![unit(0, 100.), unit(1, 50.)],
/// #     waves: vec![vec![unit(2, 50.)]],
/// # };
/// let hits = TargetSelection {
///     order: TargetOrder::Random, count: Some(2), repeat: true,
///     ..TargetSelection::new(TargetSide::Opposing)
/// };
/// scene.allies[0].actions[0].effects = vec![Effect::WithTargets {
///     selection: hits,
///     effects: vec![Effect::DynamicDamage {
///         target: Target::ContextTarget, hits: 1, can_crit: false, scale: Scale::Attack,
///         ratio: Expression::TargetContext { field: TargetContextField::TargetIndex },
///         flat: Expression::Constant { value: 0. },
///     }],
/// }];
///
/// scene.allies[1].initial_energy = 85.;
/// scene.mechanics.register_trigger(Trigger::new(UnitId(1), BattleEvent::Hit, vec![
///     Effect::AtHitEnd {
///         root: true,
///         effects: vec![Effect::DynamicEnergy {
///             target: Target::SelfUnit,
///             amount: Expression::Event { field: EventValue::Damage },
///         }],
///     },
/// ]));
/// // 记录最近一笔回能实际增加的点数和溢出量。
/// let record = |key: &str, field| Effect::SetDynamicValue {
///     key: key.into(), target: Target::SelfUnit, value: Expression::Event { field },
/// };
/// scene.mechanics.register_trigger(Trigger::new(UnitId(1), BattleEvent::EnergyChanged, vec![
///     record("delta", EventValue::EnergyDelta),
///     record("overflow", EventValue::EnergyOverflowAmount),
/// ]));
/// let result = simulate(&scene, 6)?;
/// let unit = |id| result.units.iter().find(|u| u.id == UnitId(id)).unwrap();
/// assert_eq!(unit(2).hp, 970.);
/// assert_eq!((unit(0).energy, unit(1).energy), (0., 100.));
/// assert_eq!(unit(1).dynamic_values[&"delta".into()], 5.);
/// assert_eq!(unit(1).dynamic_values[&"overflow".into()], 15.);
/// # Ok::<(), String>(())
/// ```
pub struct TargetSelection {
    /// 相对施放者的阵营。
    pub side: TargetSide,
    /// 排序前使用的候选范围。主目标扩散与当前命中目标扩散使用不同中心。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub area: TargetArea,
    /// 在友方候选中排除施放者。对敌方指定此项会使配置校验失败。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub exclude_self: bool,
    /// 决定多个候选人的先后顺序。默认沿用阵位顺序。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub order: TargetOrder,
    /// 缺省时不额外限制人数。`Some(0)` 无效，评分选一等模式要求显式传入 `Some(1)`。
    pub count: Option<u16>,
    /// 随机抽取后放回，必须指定次数。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub repeat: bool,
}

impl TargetSelection {
    /// 读取选区声明的范围。指定人数（含 `Some(1)`）或有放回抽取时返回 `None`。
    ///
    /// 固定队员和技能主目标算单体。含中心的扩散算扩散，只取邻位时返回 `None`。
    /// 覆盖一侧全体的选区即使纳入不可选或待死亡判定的单位，仍算群体。
    /// 排序和 `exclude_self` 保留范围。此查询不运行外层筛选条件，也不检查配置是否合法。
    pub fn pattern(self) -> Option<TargetPattern> {
        if self.repeat || self.count.is_some() {
            return None;
        }
        match self.area {
            TargetArea::Primary
            | TargetArea::Ally(_)
            | TargetArea::AllyIncludingUnselectable(_) => Some(TargetPattern::Single),
            TargetArea::Blast
            | TargetArea::AbilityBlast
            | TargetArea::AllyBlast(_)
            | TargetArea::ContextBlast
            | TargetArea::ContextAllyBlast => Some(TargetPattern::Blast),
            TargetArea::All
            | TargetArea::AllIncludingUnselectable
            | TargetArea::AllIncludingPendingDeath { .. } => Some(TargetPattern::All),
            _ => None,
        }
    }

    /// 选择指定阵营的全部普通候选，按阵位排序。友方默认包含符合条件的自己。
    pub fn new(side: TargetSide) -> Self {
        Self {
            side,
            area: TargetArea::All,
            exclude_self: false,
            order: TargetOrder::Formation,
            count: None,
            repeat: false,
        }
    }

    pub(crate) fn validate(self) -> Result<(), String> {
        let friendly = self.side == TargetSide::Friendly;
        if self.count == Some(0)
            || (self.order == TargetOrder::HighestFrontPowerScore && !friendly)
            || (matches!(self.order, TargetOrder::BreakBlast { .. })
                && (friendly || self.area != TargetArea::All || self.count != Some(1)))
            || (self.order.may_draw() && self.order != TargetOrder::Random && self.count != Some(1))
            || (self.repeat && (self.count.is_none() || self.order != TargetOrder::Random))
            || (friendly
                && matches!(
                    self.area,
                    TargetArea::AttackTargets
                        | TargetArea::AttackTargetsIncludingPendingDeath
                        | TargetArea::Blast
                        | TargetArea::Splash
                        | TargetArea::ContextBlast
                        | TargetArea::ContextSplash
                        | TargetArea::EventSplash
                ))
            || (!friendly
                && (self.exclude_self
                    || matches!(
                        self.area,
                        TargetArea::Ally(_)
                            | TargetArea::AllyIncludingUnselectable(_)
                            | TargetArea::RosterRow(_)
                            | TargetArea::RowIncludingUnselectable(_)
                            | TargetArea::RosterRowIncludingUnselectable(_)
                            | TargetArea::AllyBlast(_)
                            | TargetArea::ContextAllyBlast
                            | TargetArea::Neighbors
                            | TargetArea::AbilityBlast
                            | TargetArea::AbilitySplash
                            | TargetArea::Support
                            | TargetArea::Beyond
                    )))
        {
            return Err(format!("invalid target selection {self:?}"));
        }
        Ok(())
    }
}

impl Scenario {
    /// 完整阵容，包括已上阵但不参战的成员。下标与面板、站位和战果一致。
    pub fn roster(&self) -> impl Iterator<Item = (usize, &Unit)> {
        self.allies.iter().enumerate()
    }

    /// 初始阵容的参战资格，与战斗中的阵亡、复活和暂离无关。
    pub fn is_participant(&self, index: usize) -> bool {
        index < self.allies.len() && self.mechanics.participates(index)
    }

    /// 按原下标遍历参战队员，保留后援和界外单位。
    pub fn participants(&self) -> impl Iterator<Item = (usize, &Unit)> {
        self.mechanics.participants(&self.allies)
    }
}

impl EnemyScore {
    /// 分段允许留空、留间隔或共用端点。按下界检查交叠，保留输入的声明顺序。
    fn validate_scores(&self, unmarked_percent: Option<u8>) -> Result<(), &'static str> {
        let mut ranges = self.ranges.clone();
        ranges.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
        let mut previous = f64::NEG_INFINITY;
        for [lo, hi, start, end] in ranges {
            if ![lo, hi, start, end].into_iter().all(f64::is_finite)
                || lo >= hi
                || !(hi - lo).is_finite()
                || !((end - start) * (hi - lo)).is_finite()
            {
                return Err("invalid enemy score range");
            }
            if lo < previous {
                return Err("overlapping enemy score ranges");
            }
            previous = hi;
        }
        // 校验各档强度和邻位组合，防止有限分值相加后溢出。
        let scaled = unmarked_percent.into_iter().flat_map(|percent| {
            self.strength
                .map(|value| value * (f64::from(percent) / 100.))
        });
        for strength in self.strength.into_iter().chain(scaled) {
            for neighbors in self.neighbors {
                let base = strength + neighbors;
                if !base.is_finite()
                    || self.ranges.iter().any(|&[_, _, start, end]| {
                        !(base + start).is_finite() || !(base + end).is_finite()
                    })
                {
                    return Err("non-finite enemy score");
                }
            }
        }
        Ok(())
    }
}

impl Mechanics {
    pub(crate) fn participants<'a>(
        &'a self,
        allies: &'a [Unit],
    ) -> impl Iterator<Item = (usize, &'a Unit)> {
        allies
            .iter()
            .enumerate()
            .filter(move |&(i, _)| self.participates(i))
    }

    /// 调用方提供有效的阵容下标。
    pub(super) fn participates(&self, index: usize) -> bool {
        !self.roster_only.contains(&index)
    }

    /// 后援和界外不占前后台格。仅未显式站位时按面板确定排。
    pub(crate) fn line_row(&self, index: usize) -> Option<BattleRow> {
        if !self.participates(index) {
            return None;
        }
        match self.ally_positions.get(index) {
            Some(BattlePosition::Support | BattlePosition::Beyond) => None,
            _ => Some(self.ally_row(index)),
        }
    }

    pub(crate) fn ally_row(&self, index: usize) -> BattleRow {
        if let Some(BattlePosition::Line { row, .. }) = self.ally_positions.get(index) {
            *row
        } else {
            self.currency_wars
                .get(index)
                .map_or(BattleRow::Front, |p| p.row)
        }
    }

    /// 旧场景可显式登记选友动作。带友方主目标的选区沿用同一套权重与互斥规则。
    pub(super) fn targets_ally(&self, owner: UnitId, action: &Action) -> bool {
        self.ally_target_actions
            .get(&owner)
            .is_some_and(|keys| keys.contains(&action.id))
            || action.targets_friendly_primary()
    }

    /// 选敌与选友动作均须唯一归属于一名队员或忆灵。
    fn target_owner<'a>(&'a self, allies: &'a [Unit], owner: UnitId) -> Result<&'a Unit, String> {
        allies
            .get(owner.index())
            .or_else(|| {
                self.memosprites
                    .iter()
                    .map(|s| &s.unit)
                    .find(|u| u.id == owner)
            })
            .ok_or_else(|| format!("unknown ally target owner {owner:?}"))
    }

    /// 选敌偏好和强制标记共用同一套动作与状态引用检查。
    fn validate_enemy_binding<'a>(
        &self,
        unit: &'a Unit,
        id: &str,
        modifier: &str,
    ) -> Result<&'a Action, String> {
        let owner = unit.id;
        let invalid = || format!("invalid enemy target action {owner:?}/{id:?}");
        let action = unique_action(&unit.actions, id).ok_or_else(invalid)?;
        if id.is_empty()
            || self
                .self_target_actions
                .get(&owner)
                .is_some_and(|ids| ids.contains(id))
            || self.targets_ally(owner, action)
        {
            return Err(invalid());
        }
        if modifier.is_empty() || !self.modifier_definitions.contains_key(modifier) {
            return Err(format!("unknown enemy target modifier {modifier:?}"));
        }
        Ok(action)
    }

    /// 诊断文件读入和直接建场共用选敌规则检查。
    pub(crate) fn validate_enemy_selection(&self, allies: &[Unit]) -> Result<(), String> {
        for (&owner, ids) in &self.self_target_actions {
            let actions = match self.transformations.values().find(|f| f.entity_id == owner) {
                Some(form) => &form.entity_actions,
                None => &self.target_owner(allies, owner)?.actions,
            };
            for id in ids {
                if id.trim().is_empty()
                    || !unique_action(actions, id)
                        .is_some_and(|a| a.kind.is_turn_action() && !self.targets_ally(owner, a))
                {
                    return Err(format!("invalid self target action {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, bindings) in &self.required_enemy_marks {
            let unit = self.target_owner(allies, *owner)?;
            for (id, mark) in bindings {
                let action = self.validate_enemy_binding(unit, id, mark)?;
                if !action.binds_enemy_at_cast()
                    || self
                        .charge_sequences
                        .get(owner)
                        .is_some_and(|r| r.ultimate == *id)
                    || self
                        .combo_sequences
                        .get(owner)
                        .is_some_and(|r| r.ultimate == *id)
                    || self
                        .assist_skills
                        .get(owner)
                        .is_some_and(|r| r.action == *id)
                {
                    return Err(format!("invalid marked enemy action {owner:?}/{id:?}"));
                }
                // 强制标记动作直接绑定目标，独立的自动选敌配置会被跳过。
                if action_rule(*owner, id, &self.enemy_scores).is_some()
                    || action_rule(*owner, id, &self.break_blast_targets).is_some()
                    || action_rule(*owner, id, &self.enemy_target_modifiers).is_some()
                    || action_rule(*owner, id, &self.strong_enemy_targets).is_some()
                {
                    return Err(format!("conflicting enemy selection {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, actions) in &self.enemy_scores {
            let unit = self.target_owner(allies, *owner)?;
            for (id, rule) in actions {
                self.validate_enemy_binding(unit, id, &rule.modifier)?;
                let unmarked = action_rule(*owner, id, &self.automatic_actions)
                    .and_then(|r| r.unmarked_percent);
                rule.validate_scores(unmarked)
                    .map_err(|error| format!("{error} for {owner:?}/{id:?}"))?;
            }
        }
        self.validate_automatic_actions(allies)
    }

    pub(crate) fn validate_action_targets(&self, allies: &[Unit]) -> Result<(), String> {
        self.validate_enemy_selection(allies)?;
        let resolve = |owner: UnitId| self.target_owner(allies, owner);
        for (owner, actions) in &self.auto_healing {
            for (id, rule) in actions {
                if let AutoHeal::AtMostOnRow { limit, .. } = rule {
                    if !(0.0..=1.0).contains(limit) {
                        return Err(format!("invalid automatic heal threshold {owner:?}/{id:?}"));
                    }
                }
            }
        }
        for (owner, rule) in &self.assist_skills {
            let unit = resolve(*owner)?;
            if rule.action.is_empty()
                || !unique_action(&unit.actions, &rule.action)
                    .is_some_and(|a| a.kind == ActionKind::Skill)
                || !rule.user_energy.is_finite()
                || rule.user_energy < 0.
            {
                return Err(format!("invalid assist skill for {owner:?}"));
            }
            let keys = [
                &rule.charges,
                &rule.self_use,
                &rule.partner_index,
                &rule.flag_turns,
            ];
            for (i, key) in keys.iter().enumerate() {
                if key.is_empty() || keys[..i].contains(key) {
                    return Err(format!("invalid assist variable for {owner:?}"));
                }
            }
        }
        for (owner, ids) in &self.request_only_actions {
            let unit = resolve(*owner)?;
            for id in ids {
                if !basic_or_skill(&unit.actions, id) {
                    return Err(format!("invalid request-only action {owner:?}/{id:?}"));
                }
            }
        }
        let selectable = |a: &Action| !matches!(a.kind, ActionKind::FollowUp | ActionKind::Elation);
        for (owner, ids) in &self.ally_target_actions {
            let unit = resolve(*owner)?;
            for id in ids {
                let mut actions = unit.actions.iter().filter(|a| a.id == *id);
                let action = actions
                    .next()
                    .ok_or_else(|| format!("unknown ally target action {owner:?}/{id:?}"))?;
                if actions.next().is_some() || !selectable(action) {
                    return Err(format!(
                        "expected a unique selectable ally target action {owner:?}/{id:?}"
                    ));
                }
            }
        }
        let selectable_ally = |owner, id: &str| -> Result<bool, String> {
            Ok(unique_action(&resolve(owner)?.actions, id)
                .is_some_and(|a| selectable(a) && self.targets_ally(owner, a)))
        };
        for (owner, actions) in &self.ally_preferences {
            for (id, p) in actions {
                if !selectable_ally(*owner, id)?
                    || p.random_bonus
                        .is_some_and(|bonus| !bonus.is_finite() || p.promoted.is_some())
                    || p.weights
                        .values()
                        .any(|w| !(w + p.random_bonus.unwrap_or_default()).is_finite())
                    || p.promoted.as_ref().is_some_and(|(target, w)| {
                        !(p.weights.get(target).copied().unwrap_or_default() + w).is_finite()
                    })
                {
                    return Err(format!("invalid ally preference {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, actions) in &self.ally_target_weights {
            for (id, weights) in actions {
                if !selectable_ally(*owner, id)? || weights.values().any(|w| !w.is_finite()) {
                    return Err(format!("invalid ally target weights {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, thresholds) in &self.auto_skip_below_sp {
            let unit = resolve(*owner)?;
            for id in thresholds.keys() {
                let modifier = action_rule(*owner, id, &self.auto_skip_with_modifier);
                if unique_action(&unit.actions, id).is_none()
                    || !modifier.is_some_and(|key| self.modifier_definitions.contains_key(key))
                {
                    return Err(format!("invalid automatic skip threshold {owner:?}/{id:?}"));
                }
            }
        }
        let validate_blast = |owner: UnitId, id: &str| -> Result<(), String> {
            let unit = resolve(owner)?;
            if id.is_empty()
                || unique_action(&unit.actions, id).is_none_or(|a| self.targets_ally(owner, a))
            {
                return Err(format!("invalid break blast action {owner:?}/{id:?}"));
            }
            Ok(())
        };
        for (owner, actions) in &self.break_blast_targets {
            for (id, rule) in actions {
                validate_blast(*owner, id)?;
                // 独立加分项可以令扩散战技总权重超过一百，此时固定分为零。
                if rule.weights.into_iter().map(u16::from).sum::<u16>() > 100
                    && action_rule(*owner, id, &self.auto_blast_attacks).is_none()
                {
                    return Err(format!("invalid blast weights {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, actions) in &self.auto_blast_attacks {
            for (id, rule) in actions {
                if rule.by_sp.is_empty()
                    || rule.by_sp.iter().any(|v| !v.is_finite())
                    || !self.break_blast_targets.get(owner).is_some_and(|scores| {
                        scores.contains_key(id) && scores.contains_key(&rule.attack)
                    })
                {
                    return Err(format!("invalid automatic blast attack {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, bindings) in self
            .enemy_target_modifiers
            .iter()
            .chain(&self.strong_enemy_targets)
        {
            let unit = resolve(*owner)?;
            for (id, modifier) in bindings {
                self.validate_enemy_binding(unit, id, modifier)?;
            }
        }
        Ok(())
    }

    pub(crate) fn validate_positions(&self, allies: usize) -> Result<(), String> {
        if self
            .roster_only
            .iter()
            .any(|&i| i >= allies || self.ally_row(i) != BattleRow::Back)
        {
            return Err("invalid roster-only slot".into());
        }
        if self.ally_positions.is_empty() {
            return Ok(());
        }
        if self.ally_positions.len() != allies {
            return Err("ally_positions must match allies".into());
        }
        for (i, pos) in self.ally_positions.iter().enumerate() {
            if let BattlePosition::Line { row, .. } = pos {
                if self.ally_positions[..i].contains(pos)
                    || self.currency_wars.get(i).is_some_and(|p| p.row != *row)
                {
                    return Err(format!("duplicate or conflicting ally position at {i}"));
                }
            }
        }
        Ok(())
    }
}
