//! 编队格与战斗中的选中规则。格号从零开始，前后台各自编号。
use super::*;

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
    /// BasePp_Common_Weak，仅比较弱点属性。
    WeaknessOnly,
    /// 按可选邻位数量、弱点是否可击破及强度档位选择扩散中心。
    NeighborWeaknessStrength,
    /// 按可选邻位、强敌档位和弱点击破选敌。
    NeighborStrengthBreak,
    /// BasePp_Common_SingleAttack 按当前生命比例及敌人强度评分。
    Health,
    /// 固定 30 分，加单攻、弱点击破与敌方 DPT 相对值的十分之一。
    HealthWithEnemyDpt,
    /// 固定底分与单攻、弱点击破独立加权，不用权重余量补齐。
    HealthWithBase { fixed: u8 },
    /// 以单攻与弱点为底分，按邻位数和联动状态指定的敌人独立加分。
    HealthWithLinkedTarget {
        /// 固定底分，取代按权重计算的余量。
        fixed: u8,
        /// 零、一、两个可选邻位的加分。
        neighbors: [u8; 3],
        /// 对当前联动标记目标的加分。
        marked: u16,
        /// 标记命中时提升至 Player_Specified 组，先于常规目标分比较。
        player_priority: bool,
    },
    /// 单攻评分叠加当前动作登记的目标状态分，再与其他自动优先级合并。
    HealthWithMark { points: u16 },
    /// 普通单攻评分叠加 Add01_Common_BuffDOT 的一半分值。
    HealthWithDotBonus,
    /// 目标弱点种类数达到下限时，给普通单攻评分加分。
    HealthWithWeaknessBonus {
        /// 天然和临时弱点去重后的最低种类数。
        minimum: u8,
        /// 达到下限后增加的固定分值。
        bonus: u8,
    },
    /// 强度项按档位线性加分。裂伤、灼烧、触电、风化各自最多加一次。
    StrengthWithDotTypes {
        /// 与敌人状态无关的基础分。
        fixed: u8,
        /// 每种持续伤害的加分。
        per_type: u16,
    },
    /// 叠加敌人负面状态数与本人的九层标记。
    HealthWithDebuffs,
    /// 七成生命曲线叠加首层 50、九层 500 的标记分。
    MidHealthWithStacks,
    /// 匹配弱点且尚未击破时额外加 200 分。
    HealthWithIntactWeakness,
    /// 终结技按七成生命曲线、未击破和强敌等级加分。
    MidHealthWithIntactBonus,
    /// 终结技七成生命曲线乘二，强敌等级每档加 200 分。
    MidHealthStrong,
    /// 七成生命曲线与弱点击破同比缩放，强敌等级每档另加一百分。
    MidHealthStrongPriority,
    /// 七成生命曲线与强度分合计后再叠加目标标记分。
    MidHealthStrongMark { points: u16 },
    /// 终结技七成生命曲线按原始千分制计分。
    MidHealthRaw,
    /// 终结技按七成生命曲线原始千分制计分，强度每档另加一百分。
    MidHealthRawStrong,
    /// 生命比例越高分值越高，再乘敌人强度系数。
    HighHealth,
    /// 普通单攻评分另加一成强敌优先分。
    HealthWithStrength,
    /// 普通单攻评分另加五成强敌优先分。
    HealthWithStrongPriority,
    /// 强敌每档加 100 分，未带指定状态时加 30 分。
    StrengthWithoutMark,
    /// 按敌方增益数量和强度选敌，同分优先当前生命较高者。
    EnemyBuffs,
    /// 七成生命时得分最高，适用于终结技的单攻项。
    MidHealth,
    /// 强化普攻预检的七成生命曲线乘强度倍率，不叠加强敌分。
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
    /// 指定排有可选队友的生命比例不高于阈值时施放。该排无人可选时跳过治疗。
    AtMostOnRow {
        /// 按当前阵位筛选，包含该排可选的忆灵。
        row: BattleRow,
        /// 闭区间 0 到 1 内的生命比例。
        limit: f64,
    },
    /// 有人缺指定护盾时优先补盾。全员有盾时按战技点和星魂决定是否加固。
    ReinforceShield {
        key: u32,
        mute: bool,
        row: Option<BattleRow>,
    },
    /// 根据持续治疗剩余回合和队友生命判断刷新，按主目标与其邻位的缺血量选人。
    Adjacent { turns: crate::variables::VariableId },
    /// 召唤物即将耗尽、队友至多半血或战技点充足时刷新。
    RefreshSummon {
        remaining: crate::variables::VariableId,
    },
    /// 群体治疗按召唤状态、控制、全队最低生命比例和剩余战技点与普攻比较。
    SummonOrCleanse { attack: String },
    /// 以最低生命比例在折线各点间插值，与普通单攻的最高分比较。
    CompareAttack {
        curve: Vec<(f64, f64)>,
        attack: String,
    },
    /// 无在场忆灵时优先召唤，有忆灵时只比较它的治疗分和普攻最高分。
    SummonOrRestore {
        /// 生命比例到战技预检总分的折线。
        curve: Vec<(f64, f64)>,
        /// 比较用的普通攻击。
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum TargetSide {
    /// 与施放者同阵营。是否包含本人由 [`TargetSelection::exclude_self`] 控制。
    Friendly,
    /// 施放者的对方阵营。不能与只适用于友方的固定队员下标组合。
    Opposing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[derive(Default)]
pub enum TargetArea {
    /// 从该侧通常可选的目标中筛选。要覆盖暂时不可选的单位，显式选择包含它们的范围。
    #[default]
    All,
    /// 在场存活单位，包括临时不可选者。用于入场计数和光环，界外单位仍需单独指定。
    AllIncludingUnselectable,
    /// 指定前排或后排。与只选原始队员的 [`Self::RosterRow`] 区分。
    Row(BattleRow),
    /// 间接效果覆盖我方指定排的存活单位，含该排忆灵与暂时不可选者。
    RowIncludingUnselectable(BattleRow),
    /// 指定排的我方阵容角色，排除动态入场的忆灵。
    RosterRow(BattleRow),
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
    /// 敌方主目标及左右各一格。
    Blast,
    /// 仅敌方主目标左右各一格。
    Splash,
    /// 当前 ContextTarget 及其左右各一格。弹射内可跟随每段落点。
    ContextBlast,
    /// 仅当前 ContextTarget 左右各一格。
    ContextSplash,
    /// 事件目标左右相邻的敌人，中心归零时仍按其原格定位。
    EventSplash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[derive(Default)]
pub enum TargetOrder {
    /// 依阵位排序。配合数量限制时从排序结果的开头取人。
    #[default]
    Formation,
    /// 当前生命点数从低到高，适合比较绝对剩余生命。
    LowestHp,
    /// 当前生命占上限的比例从低到高，适合比较不同生命上限的队员。
    LowestHpRatio,
    /// Base_GridFight_SingleHeal 按生命比例分段计分，另加零至 0.1 的随机分。
    SingleHeal,
    /// 优先选无盾且生命值最低者，否则选总护盾最低者。平局时随机取一人。
    LowestShield,
    /// 按当前生命值的绝对点数从高到低排列。
    HighestHp,
    /// 先取最高敌人等级，再取当前生命最高者。同分时等概率抽取一人。
    StrongestRandom,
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
    /// 按存活、可行动单位的普通行动轴剩余行动值从小到大排序。相同时沿用阵位顺序。
    NextAction,
    /// 从候选中随机选择。是否允许同一人重复出现由 [`TargetSelection::repeat`] 指定。
    Random,
    /// 从施放者登记的目标分数中取最高分，平分时等概率抽一人。
    /// 无人有分数时按阵位取首人。
    HighestScore,
    /// 以实时前台强度乘目标分数，取最高分，平分时等概率抽一人。
    HighestFrontPowerScore,
    /// 按非负目标分数抽取一人，全部为零时等概率选择。
    WeightedScore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 指定一次选人的阵营、范围、顺序和数量。此处只描述选择规则，
/// 执行效果时引擎才根据当时的在场状态产生目标。
///
/// # 优先照顾生命比例最低的另一位队友
///
/// ```
/// use battle_core::model::{TargetOrder, TargetSelection, TargetSide};
/// let mut heal = TargetSelection::new(TargetSide::Friendly);
/// heal.exclude_self = true;
/// heal.order = TargetOrder::LowestHpRatio;
/// heal.count = Some(1);
/// assert!(!heal.repeat);
/// ```
///
/// # 有放回的随机抽取
///
/// `repeat` 需要随机顺序和正数次数。下例允许同一个敌人多次入选。
///
/// ```
/// use battle_core::model::{TargetArea, TargetOrder, TargetSelection, TargetSide};
/// let mut hits = TargetSelection::new(TargetSide::Opposing);
/// hits.order = TargetOrder::Random;
/// hits.count = Some(3);
/// hits.repeat = true;
/// assert_eq!(hits.area, TargetArea::All);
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
            || (self.order == TargetOrder::SingleHeal && (!friendly || self.count != Some(1)))
            || (matches!(self.order, TargetOrder::BreakBlast { .. })
                && (friendly || self.area != TargetArea::All || self.count != Some(1)))
            || (matches!(
                self.order,
                TargetOrder::HighestScore
                    | TargetOrder::HighestFrontPowerScore
                    | TargetOrder::WeightedScore
                    | TargetOrder::LowestShield
                    | TargetOrder::StrongestRandom
            ) && self.count != Some(1))
            || (self.repeat && (self.count.is_none() || self.order != TargetOrder::Random))
            || (friendly
                && matches!(
                    self.area,
                    TargetArea::AttackTargets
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
    fn validate_scores(&self) -> Result<(), &'static str> {
        if self.unmarked_percent.is_some_and(|n| n > 100) {
            return Err("invalid unmarked percentage");
        }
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
        for strength in self.strength {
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
        let mut actions = unit.actions.iter().filter(|a| a.id == id);
        let invalid = || format!("invalid enemy target action {owner:?}/{id:?}");
        let action = actions.next().ok_or_else(invalid)?;
        if id.is_empty()
            || actions.next().is_some()
            || self
                .self_target_actions
                .get(&owner)
                .is_some_and(|ids| ids.contains(id))
            || self
                .ally_target_actions
                .get(&owner)
                .is_some_and(|ids| ids.contains(id))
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
                let mut matching = actions.iter().filter(|a| a.id == *id);
                if id.trim().is_empty()
                    || !matching
                        .next()
                        .is_some_and(|a| matches!(a.kind, ActionKind::Basic | ActionKind::Skill))
                    || matching.next().is_some()
                    || self
                        .ally_target_actions
                        .get(&owner)
                        .is_some_and(|names| names.contains(id))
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
                if self
                    .enemy_scores
                    .get(owner)
                    .is_some_and(|m| m.contains_key(id))
                    || self
                        .break_blast_targets
                        .get(owner)
                        .is_some_and(|m| m.contains_key(id))
                    || self
                        .enemy_target_modifiers
                        .get(owner)
                        .is_some_and(|m| m.contains_key(id))
                    || self
                        .strong_enemy_targets
                        .get(owner)
                        .is_some_and(|m| m.contains_key(id))
                {
                    return Err(format!("conflicting enemy selection {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, actions) in &self.enemy_scores {
            let unit = self.target_owner(allies, *owner)?;
            for (id, rule) in actions {
                self.validate_enemy_binding(unit, id, &rule.modifier)?;
                rule.validate_scores()
                    .map_err(|error| format!("{error} for {owner:?}/{id:?}"))?;
            }
        }
        Ok(())
    }

    pub(crate) fn validate_action_targets(&self, allies: &[Unit]) -> Result<(), String> {
        self.validate_enemy_selection(allies)?;
        let resolve = |owner: UnitId| self.target_owner(allies, owner);
        for (owner, rule) in &self.assist_skills {
            let unit = resolve(*owner)?;
            let mut actions = unit.actions.iter().filter(|a| a.id == rule.action);
            if rule.action.is_empty()
                || !actions.next().is_some_and(|a| a.kind == ActionKind::Skill)
                || actions.next().is_some()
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
                let mut actions = unit.actions.iter().filter(|a| a.id == *id);
                if !actions
                    .next()
                    .is_some_and(|a| matches!(a.kind, ActionKind::Basic | ActionKind::Skill))
                    || actions.next().is_some()
                {
                    return Err(format!("invalid request-only action {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, ids) in &self.ally_target_actions {
            let unit = resolve(*owner)?;
            for id in ids {
                let mut actions = unit.actions.iter().filter(|a| a.id == *id);
                let action = actions
                    .next()
                    .ok_or_else(|| format!("unknown ally target action {owner:?}/{id:?}"))?;
                if actions.next().is_some()
                    || matches!(action.kind, ActionKind::FollowUp | ActionKind::Elation)
                {
                    return Err(format!(
                        "expected a unique selectable ally target action {owner:?}/{id:?}"
                    ));
                }
            }
        }
        for (owner, actions) in &self.ally_preferences {
            for (id, p) in actions {
                if !self
                    .ally_target_actions
                    .get(owner)
                    .is_some_and(|ids| ids.contains(id))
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
                if !self
                    .ally_target_actions
                    .get(owner)
                    .is_some_and(|ids| ids.contains(id))
                    || weights.values().any(|w| !w.is_finite())
                {
                    return Err(format!("invalid ally target weights {owner:?}/{id:?}"));
                }
            }
        }
        for (owner, actions) in &self.auto_healing {
            let unit = resolve(*owner)?;
            for (id, rule) in actions {
                if let AutoHeal::Adjacent { turns } | AutoHeal::RefreshSummon { remaining: turns } =
                    rule
                {
                    turns.registered_key(self.variable_keys.get(owner))?;
                }
                let (attack, curve) = match rule {
                    AutoHeal::AtMostOnRow { limit, .. } if !(0.0..=1.0).contains(limit) => {
                        return Err(format!("invalid automatic heal threshold {owner:?}/{id:?}"));
                    }
                    AutoHeal::SummonOrCleanse { attack } => (attack, None),
                    AutoHeal::SummonOrRestore { attack, curve } => (attack, Some(curve)),
                    _ => continue,
                };
                if !self.memosprites.iter().any(|s| s.owner == *owner)
                    || !unit
                        .actions
                        .iter()
                        .any(|a| a.id == *id && a.kind == ActionKind::Skill)
                    || !unit
                        .actions
                        .iter()
                        .any(|a| a.id == *attack && a.kind == ActionKind::Basic)
                    || curve.is_some_and(|curve| {
                        curve.first().map(|p| p.0) != Some(0.)
                            || curve.last().map(|p| p.0) != Some(1.)
                            || curve.iter().any(|(x, y)| !x.is_finite() || !y.is_finite())
                            || curve.windows(2).any(|pair| pair[0].0 >= pair[1].0)
                    })
                {
                    return Err(format!(
                        "invalid automatic memosprite heal {owner:?}/{id:?}"
                    ));
                }
            }
        }
        // 变身实体有独立动作表。自动策略与正式评分均按施放者校验。
        let attacks = |owner| {
            if let Some(form) = self.transformations.values().find(|f| f.entity_id == owner) {
                Ok(form.entity_actions.as_slice())
            } else {
                resolve(owner).map(|unit| unit.actions.as_slice())
            }
        };
        if self
            .enemy_dpt_ratio
            .values()
            .any(|x| !(0.0..=1.0).contains(x))
        {
            return Err("invalid enemy DPT ratio".into());
        }
        for (owner, profile) in &self.auto_profiles {
            let available = attacks(*owner)?;
            if profile.energy_carry.values().any(|x| !x.is_finite()) {
                return Err(format!("invalid energy carry weight {owner:?}"));
            }
            if let Some(turns) = profile.reserve_expiry {
                turns.registered_key(self.variable_keys.get(owner))?;
            }
            for (id, bonuses) in &profile.enemy_bonuses {
                if !self
                    .break_blast_targets
                    .get(owner)
                    .is_some_and(|m| m.contains_key(id))
                    || self
                        .enemy_scores
                        .get(owner)
                        .is_some_and(|m| m.contains_key(id))
                {
                    return Err(format!("invalid automatic target bonus {owner:?}/{id:?}"));
                }
                let mark = self
                    .enemy_target_modifiers
                    .get(owner)
                    .and_then(|m| m.get(id));
                for check in bonuses.iter().flat_map(|b| &b.conditions) {
                    match check {
                        AutoTargetCheck::ActorBelow(key, _)
                        | AutoTargetCheck::ActorAtLeast(key, _) => {
                            key.registered_key(self.variable_keys.get(owner))?;
                        }
                        AutoTargetCheck::OwnMark if mark.is_none() => {
                            return Err(format!("missing automatic target mark {owner:?}/{id:?}"));
                        }
                        _ => {}
                    }
                }
            }
            if let Some(bonus) = profile.ally_score_bonus {
                if [bonus.own, bonus.other]
                    .iter()
                    .any(|&x| !x.is_finite() || x < 0.)
                {
                    return Err(format!("invalid automatic score bonus {owner:?}"));
                }
            }
            for id in profile
                .priority_attacks
                .iter()
                .chain(&profile.advance_enemies)
            {
                if available.iter().filter(|a| a.id == *id).count() != 1 {
                    return Err(format!(
                        "invalid automatic priority attack {owner:?}/{id:?}"
                    ));
                }
            }
            for id in &profile.checked_skills {
                let mut actions = available.iter().filter(|a| a.id == *id);
                if !actions.next().is_some_and(|a| a.kind == ActionKind::Skill)
                    || actions.next().is_some()
                {
                    return Err(format!("invalid automatic skill precheck {owner:?}/{id:?}"));
                }
            }
        }
        for key in self.auto_target_priorities.keys() {
            if !self.modifier_definitions.contains_key(key) {
                return Err(format!("unknown automatic target priority modifier {key}"));
            }
        }
        for (owner, thresholds) in &self.auto_skip_below_sp {
            let unit = resolve(*owner)?;
            for id in thresholds.keys() {
                let modifier = self
                    .auto_skip_with_modifier
                    .get(owner)
                    .and_then(|m| m.get(id));
                if unit.actions.iter().filter(|a| a.id == *id).count() != 1
                    || !modifier.is_some_and(|key| self.modifier_definitions.contains_key(key))
                {
                    return Err(format!("invalid automatic skip threshold {owner:?}/{id:?}"));
                }
            }
        }
        let validate_blast = |owner: UnitId, id: &str| -> Result<(), String> {
            let available = attacks(owner)?;
            if id.is_empty()
                || available.iter().filter(|a| a.id == id).count() != 1
                || self
                    .ally_target_actions
                    .get(&owner)
                    .is_some_and(|ids| ids.contains(id))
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
                    && !self
                        .auto_blast_attacks
                        .get(owner)
                        .is_some_and(|m| m.contains_key(id))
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
