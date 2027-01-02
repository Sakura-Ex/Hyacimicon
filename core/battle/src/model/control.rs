//! 状态类别、权限和概率参数。
use super::UnitId;

/// 施放期间队伍面板允许登记终结技的范围。登记后的动作等待当前施放结束。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InputPermission {
    /// 允许所有满足施放条件的单位登记。
    Open,
    /// 当前技能占用操作面板。
    Exclusive,
    /// 隐藏其他队友面板，保留指定队友的登记权限。
    HideCustom {
        /// 可登记的队友。该队友未参战时为空。
        registrant: Option<UnitId>,
    },
}

impl InputPermission {
    /// 按组装时绑定的参战者身份筛选可登记者。资源和行动权限由引擎另行检查。
    pub fn allows_registration(self, actor: UnitId) -> bool {
        match self {
            Self::Open => true,
            Self::Exclusive => false,
            Self::HideCustom { registrant } => registrant == Some(actor),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Permission {
    Action,
    /// 限制期间禁止行动并暂停本人的自然行动条。召唤物轴和关联计时条继续推进。
    Timeline,
    /// 暂停本人的自然行动条，保留终结技等插入动作。
    NaturalTurn,
    /// 同时暂停自然计时并拒绝行动提前。状态按施加来源分别登记，最后一项移除后从原距离继续。
    /// 保留场上响应与附伤。有限寿命可按施加者回合或其他仍会发生的事件计时。
    ///
    /// # 撤销一个来源后仍暂停
    ///
    /// ```
    /// use battle_core::{engine::simulate, model::*};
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
    /// use battle_core::{expression::Expression, modifiers::{ModifierDefinition, Property, PropertyChange, StackMode}};
    /// scene.allies[1].initial_hp = 500.;
    /// scene.mechanics.modifier_definitions.insert("pause".into(), ModifierDefinition {
    ///     stack_mode: StackMode::AddBySource, max_stacks: 1, lifetime: None,
    ///     properties: vec![PropertyChange { property: Property::Restrict(Permission::ActionBar),
    ///         value: Expression::Constant { value: 1. } }],
    /// });
    /// for source in [UnitId(0), UnitId(1)] {
    ///     scene.mechanics.register_trigger(Trigger::new(source, BattleEvent::BattleStart, vec![
    ///         Effect::apply_modifier("pause", Target::AllyLowestHp, Default::default()),
    ///     ]));
    /// }
    /// scene.allies[0].actions[0].effects = vec![Effect::RevokeModifier { id: "pause".into() }];
    /// let r = simulate(&scene, 1)?;
    /// assert_eq!(r.units[1].modifiers.len(), 1);
    /// assert_eq!(r.units[1].remaining_distance, 10_000.);
    /// # Ok::<(), String>(())
    /// ```
    ActionBar,
    /// 禁止持有者与其召唤物拉动其他友方的行动条，仍可拉动自身。
    AdvanceOthers,
    /// 接受行动提前和立即就绪。自然计时和行动延后独立结算。
    ReceiveAdvance,
    /// 拒绝其他单位造成的行动提前与立即就绪，保留本人提前。
    ExternalAdvance,
    /// 拒绝行动延后，包括击破和状态附带的推迟。自然计时保持原速。
    ReceiveDelay,
    Skill,
    Ultimate,
    FollowUp,
    /// 限制期间命中持有者的伤害无法暴击。每个受击者独立判断。
    ReceiveCritical,
    /// 禁止接受治疗。被阻止的治疗不产生治疗量、溢出或治疗事件。
    ReceiveHealing,
    Target,
    /// 禁止敌方普攻、战技和终结技主动选为主目标。随机命中和范围波及仍然有效。
    PrimaryTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum StatusKind {
    Buff,
    Debuff,
    Control,
}

impl StatusKind {
    /// 负面效果包含控制类。
    pub(crate) fn includes(self, kind: Self) -> bool {
        self == kind || (self == Self::Debuff && kind == Self::Control)
    }
}

/// [`super::Effect::DispelWith`] 的候选类别。调用方按已确认的规则显式选择。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum DispelCategory {
    /// 使用状态规则和击破类别。负面效果包含控制。
    Status(StatusKind),
    /// 仅匹配 [`super::Mechanics::other_status_dispellable`] 登记的修饰器。
    Other,
}

/// [`super::Effect::DispelWith`] 在每个目标上固定候选时采用的规则。
///
/// 先检查持有者，再对每个非共享实例检查类别、驱散保护、来源和附加条件。
/// 默认沿用 [`super::Effect::DispelMatching`] 的保护和选人规则。
/// 静音与视觉选项保留声明值，`None` 表示未指定。两者对游戏内通知的影响待核实，
/// 模拟中照常结算链接、返能、移除事件及计数。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(default, deny_unknown_fields))]
pub struct DispelOptions {
    /// 允许清理生命归零的已绑定单体，群体或随机选择器会报错。
    pub include_defeated: bool,
    /// 允许移除类别匹配但标为不可驱散的实例。共享镜像仍随原件更新。
    pub include_protected: bool,
    /// 以持有者为基准，逐实例检查施加者的阵营。省略时接受所有来源，指定时排除独立开场事件。
    pub source_side: Option<super::TargetSide>,
    /// 持有者带有任一指定修饰器时跳过该目标。检查范围包含共享镜像，未登记的名称视为未持有。
    pub unless_holder_has: Vec<String>,
    /// 保留本次驱散的静音请求。
    pub silent: Option<bool>,
    /// 是否请求隐藏本次驱散的全部视觉效果。
    pub mute_all_visual_effects: Option<bool>,
}

/// [`super::Effect::DispelMatching`] 与 [`super::Effect::DispelWith`] 对单个实例检查的附加条件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum DispelFilter {
    /// 控制类状态，包含被归为控制的击破效果。
    Control,
    /// 实例当前提供的正值限制。暂停行动轴也禁止行动。
    Restricts(Permission),
    /// 由弱点击破施加的状态。移除状态后保留韧性和已发生的行动推迟。
    WeaknessBreak,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum Chance<T = f64> {
    /// 固定概率，范围 0 至 1。
    Fixed(T),
    /// 基础概率可超过 100%，按效果命中和抵抗调整。
    Base(T),
}

impl Chance {
    pub(crate) fn validate(self) -> Result<(), String> {
        match self {
            Self::Fixed(p) if (0.0..=1.0).contains(&p) => Ok(()),
            Self::Base(p) if p.is_finite() && p >= 0.0 => Ok(()),
            _ => Err(format!("invalid effect probability {self:?}")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct StatusRule {
    pub kind: StatusKind,
    pub dispellable: bool,
    /// 省略表示直接施加，仍检查免疫。
    pub chance: Option<Chance>,
}
