//! Explicit property-modifier storage. No raw Config defaults are inferred.
use crate::mechanics::attributes::{Attribute, Layer};
use crate::{
    expression::Expression,
    model::{BattleEvent, MemospriteStatusLink, Stats, StatusLinkMode},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 当前状态系统支持贡献的属性。
pub enum Property {
    Restrict(crate::model::Permission),
    Immunity(crate::model::StatusKind),
    EffectHit,
    /// 按持有者攻击白值加算的比例。
    AttackAddedRatio,
    /// 持有者实时效果命中达到指定百分比时，按其攻击白值增加攻击。
    AttackBonusIfEffectHit {
        threshold_percent: u16,
    },
    EffectRes,
    ControlRes,
    /// 主动削韧时的弱点击破效率加成，0.5 表示提高 50%。
    BreakEfficiency,
    /// 每层按来源攻击力结算的技能持续伤害，支持物理、火、雷、风。
    Dot(crate::elements::Element),
    /// 裂伤每层按目标当前生命上限的指定百分比结算，属性值为来源攻击力快照的倍率上限。
    CappedBleed {
        /// 目标生命上限百分数，10 表示 10%。
        max_hp_percent: u16,
    },
    /// 按状态实例结算一次，伤害倍率不乘状态层数。
    UnscaledDot(crate::elements::Element),
    /// 技能持续伤害的增伤，与普通增伤加算。
    DotDamageBonus,
    /// 持有者在场时为同阵营的技能与击破持续伤害提供独立增幅，按伤害结算时的层数加算。
    IndependentDotBonus,
    /// 持有者受到的持续伤害易伤，含击破持续伤害。
    DotVulnerability,
    /// 每个实例首层额外贡献的持续伤害易伤。
    DotVulnerabilityOnce,
    /// 为持有者的属性削韧段提供额外的超击破转化倍率。
    SuperBreak,
    /// 技能提供的超击破。按攻击组和目标合并符合条件的削韧段，先于行迹结算。
    SkillSuperBreak,
    /// 行迹提供的超击破。每组攻击结束时对各目标独立结算，段首转化条件同普通超击破。
    AttackSuperBreak,
    /// 仅在削韧段开始时目标已击破才提供的独立倍率，结界无法提前启用这一项。
    SuperBreakBrokenOnly,
    /// 施加者或目标持有正值时，未破韧的有效削韧段也能转为超击破，倍率由技能和状态提供。
    SuperBreakBeforeBreak,
    /// 正值锁定持有者的韧性。实际扣韧为零，结界仍可按匹配弱点或无视弱点的削韧量转化。
    ToughnessLock,
    /// 持有者造成的超击破伤害提高，同类加算。
    SuperBreakBonus,
    /// 对入场生命上限的加算比例，负值表示降低。
    MaxHpRatio,
    /// 对加算后的生命上限整体放大，同类比例相加，随其他生命增益实时更新。
    MaxHpMultiplier,
    /// 覆盖最终防御力为零，优先于固定值和百分比加成。
    ZeroDefense,
    /// 仅接管回合选招和选敌，保留终结技插入窗口的操作权。
    AutomaticTurn,
    /// 持有者当前速度严格超过阈值时生效。
    MaxHpRatioAboveSpeed {
        threshold: u16,
    },
    /// 治疗生命值不超过上限一半的目标时，加入治疗加成。
    HealingBonusBelowHalf,
    /// 受治疗者当前生命不超过上限的 30% 时，计入施加者的治疗加成。
    HealingBonusBelowThirtyPercent,
    /// 按施加时的表达式保存每层基础治疗，持有者自然回合开始时结算。
    PeriodicHealing,
    /// 每次完整受击后按施加时的治疗面板回复一次，持续至状态移除。
    HealingOnHit,
    /// 有次数限制的受击治疗。状态移除时，满血持有者获得指定固定能量。
    LimitedHealingOnHit {
        hits: u8,
        full_hp_energy: u8,
    },
    /// 按受治疗者当前已损生命比例增加施加者治疗加成。
    HealingBonusPerMissingHpRatio,
    /// 按层加算持有者造成的非真实伤害降低比例。
    Fatigue,
    /// 生命上限的固定增减量。
    MaxHpFlat,
    /// 将己方阵容角色未转化的生命上限总和按比例加给持有者。
    TeamMaxHpConversion,
    /// 按入场生命上限计算的可回复上限扣减比例。
    RecoverableHpReduction,
    /// 普通加成在施加时读取来源，写入基本区。
    Bonus(Attribute),
    /// 每层按持有者基础速度增加，0.12 表示 12%。
    SpeedAddedRatio,
    /// 按施加时在场的各传统召唤轴自身基础速度加算，寿命跟随主人状态。
    SummonSpeedAddedRatio,
    /// 传统召唤物出手时，在主人无视防御的基础上额外加算。
    SummonDefenseIgnore,
    /// 正值使整条状态退出忆灵的动态继承与召唤快照，独立施加的状态仍生效。
    ExcludeFromInheritance,
    /// 持有者被推离行动点时移除本状态，正常开始行动的清理由回合计时负责。
    RemoveOnDelay,
    /// 基本区暴击率超过 100% 的部分按此倍率转到暴伤额外区，每个实例只转一次。
    OverflowCritDamage,
    /// 每层按持有者入场仇恨值加算，5.0 表示提高 500%。
    TauntRatio,
    /// 正值使持有者的主动单体选敌优先锁定状态来源。
    ForcedTaunt,
    /// 转化在读取属性时求值，默认写入额外区。
    Conversion {
        target: Attribute,
        #[cfg_attr(feature = "diagnostics", serde(default))]
        layer: Layer,
    },
    /// 按施加时的来源属性计算一次，默认写入额外区。
    Snapshot {
        target: Attribute,
        #[cfg_attr(feature = "diagnostics", serde(default))]
        layer: Layer,
    },
    /// 对暴击伤害加成作加法贡献。
    CritDamage,
    /// 暴击命中持有者时，与攻击者的暴击伤害加算。
    CritDamageTaken,
    /// 追加攻击命中时额外计入暴击伤害。
    InsertCritDamage,
    /// 战技直接命中的暴击伤害加成。
    SkillCritDamage,
    /// 普攻直接命中时额外计入增伤。
    BasicDamageBonus,
    /// 追加攻击命中时额外计入增伤。
    InsertDamageBonus,
    /// 终结技命中时额外计入增伤。
    UltimateDamageBonus,
    /// 终结技或追加攻击命中时额外无视目标防御；同一命中兼具两类时仅计入一次。
    UltimateOrInsertDefenseIgnore,
    UltimateVulnerability,
    UltimateResistancePenetration,
    CritRateAgainstDebuffed,
    /// 正值使终结技命中同时视为追加攻击。
    UltimateAsFollowUp,
    /// 按普通装备件数选取基础伤害增幅。三件及以上统一读取第三档，忆灵读主人件数。
    EquipmentDamageBonus {
        pieces: u8,
    },
    /// 持有者受击时，与攻击者提供的减防比例加算。
    DefenseReductionTaken,
    /// 当前生命不超过上限一半时额外计入易伤。
    VulnerabilityBelowHalf,
    /// 对伤害提高池作加法贡献。
    DamageBonus,
    /// 逐个受击者结算对精英和首领的增伤。
    DamageBonusAgainstElite,
    /// 按受击者当前携带的持续伤害属性增伤，同属性多个来源只判定一次。
    DamageBonusAgainstDot(crate::elements::Element),
    /// Add a ratio of the owner's base defense to its assembled defense.
    DefenseAddedRatio,
    /// Add to the holder's assembled damage taken ratio.
    Vulnerability,
    /// 每个实例首层额外贡献的通用易伤。
    VulnerabilityOnce,
    /// 每满一组层数增加一次易伤，余数留到后续叠层。
    VulnerabilityPerGroup {
        size: std::num::NonZeroU32,
    },
    /// 命中持有者时为伤害来源提供增伤，每个实例贡献一次。
    DamageBonusTaken,
    /// 持有者受到的击破易伤，与通用易伤加算。
    BreakVulnerability,
    /// Independently reduce incoming damage by this fraction per stack.
    DamageReduction,
    /// 正值停用承伤减免，保留属性供读取和转化。
    DisableDamageReduction,
    /// 货币战争专属乘区，按当前层数贡献。
    CurrencyWars(CurrencyWarsProperty),
    /// 仅在结算指定元素的伤害时加到通用抗性穿透上。
    ElementResistancePenetration(crate::elements::Element),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 每层增幅用小数表示，0.2 表示增加 20%。
pub enum CurrencyWarsProperty {
    FrontStrengthPerTenSpeed,
    BackStrengthPerTenSpeed,
    FrontStrengthBonus,
    BackStrengthBonus,
    DamageBonus,
    BasicBonus,
    DotBonus,
    BreakBonus,
    LuckyHitRate,
    LuckyHitDamage,
    /// 货币战争中，各来源的每层独立增幅与开场独立增幅相加。
    IndependentBonus,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 按表达式计算的一项每层属性贡献。
pub struct PropertyChange {
    /// 当前贡献修改的属性。
    pub property: Property,
    /// 每层贡献。Conversion 随来源属性变化，其余在施加或刷新时求值。
    pub value: Expression,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 同名状态按来源叠加或替换的方式。
pub enum StackMode {
    /// 同 ID 同来源替换，不同来源共存。
    ReplaceBySource,
    /// 同 ID 同来源叠层并刷新，不同来源共存。
    AddBySource,
    /// 同源重复施加时延长一个计时单位，保留原先的面板和剩余次数。
    ExtendBySource,
    /// 同 ID 跨来源替换。
    ReplaceGlobal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 有限寿命匹配事件主体的归属对象。
pub enum TickUnit {
    /// 跟随状态持有者的事件计时。
    Owner,
    /// 跟随状态施加者的事件计时。
    Source,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 状态按指定事件和单位扣减寿命的规则。
pub struct Lifetime {
    /// 监听或寿命计时匹配的规则事件。
    pub event: BattleEvent,
    /// 寿命跟随持有者或来源单位。
    pub unit: TickUnit,
    /// Positive initial expiry count. Omit the lifetime for a persistent modifier.
    pub ticks: u32,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 属性状态的叠层、寿命和每层贡献定义。
pub struct ModifierDefinition {
    /// 同 ID 状态的来源匹配及叠层方式。
    pub stack_mode: StackMode,
    /// 每个状态实例的层数上限。
    pub max_stacks: u32,
    /// 可选的有限寿命配置。
    pub lifetime: Option<Lifetime>,
    /// 每层属性贡献表达式。
    pub properties: Vec<PropertyChange>,
}

impl Property {
    pub(crate) fn attribute(self) -> Option<Attribute> {
        match self {
            Self::Bonus(target)
            | Self::Conversion { target, .. }
            | Self::Snapshot { target, .. } => Some(target),
            Self::SpeedAddedRatio => Some(Attribute::Speed),
            Self::TauntRatio => Some(Attribute::Taunt),
            Self::DefenseAddedRatio | Self::ZeroDefense => Some(Attribute::Defense),
            Self::EffectHit => Some(Attribute::EffectHit),
            Self::AttackAddedRatio | Self::AttackBonusIfEffectHit { .. } => Some(Attribute::Attack),
            Self::EffectRes => Some(Attribute::EffectRes),
            Self::ControlRes => Some(Attribute::ControlRes),
            Self::BreakEfficiency => Some(Attribute::BreakEfficiency),
            Self::SuperBreakBonus => Some(Attribute::SuperBreakBonus),
            Self::Vulnerability | Self::VulnerabilityOnce | Self::VulnerabilityPerGroup { .. } => {
                Some(Attribute::Vulnerability)
            }
            Self::BreakVulnerability => Some(Attribute::BreakVulnerability),
            Self::DamageBonus => Some(Attribute::DamageBonus),
            Self::CritDamage | Self::OverflowCritDamage => Some(Attribute::CritDamage),
            _ => None,
        }
    }

    pub fn conversion(target: Attribute) -> Self {
        Self::Conversion {
            target,
            layer: Layer::default(),
        }
    }

    pub fn snapshot(target: Attribute) -> Self {
        Self::Snapshot {
            target,
            layer: Layer::default(),
        }
    }
}

impl ModifierDefinition {
    pub(crate) fn dot_spec(
        &self,
        id: &str,
    ) -> Result<Option<(crate::elements::Element, &Expression)>, String> {
        let mut dot = None;
        for change in &self.properties {
            let element = match change.property {
                Property::Dot(element) | Property::UnscaledDot(element) => element,
                Property::CappedBleed { .. } => crate::elements::Element::Physical,
                _ => continue,
            };
            element.validate_dot()?;
            if dot.replace((element, &change.value)).is_some() {
                return Err(format!("multiple periodic damage definitions in {id}"));
            }
        }
        if dot.is_some() {
            if !self.lifetime.as_ref().is_some_and(|life| {
                life.event == BattleEvent::NormalTurnStartEnd
                    && life.unit == crate::modifiers::TickUnit::Owner
                    && life.ticks > 0
            }) {
                return Err("DOT requires a positive owner normal_turn_start_end lifetime".into());
            }
            if self.max_stacks == 0 {
                return Err("DOT requires a positive stack cap".into());
            }
        }
        Ok(dot)
    }

    pub(crate) fn tracks_hp(&self) -> bool {
        self.properties.iter().any(|p| {
            matches!(
                p.property,
                Property::MaxHpRatio
                    | Property::MaxHpMultiplier
                    | Property::MaxHpRatioAboveSpeed { .. }
                    | Property::MaxHpFlat
                    | Property::TeamMaxHpConversion
                    | Property::RecoverableHpReduction
            )
        })
    }

    pub(crate) fn uses_base_speed(&self) -> bool {
        self.properties
            .iter()
            .any(|change| change.property == Property::SpeedAddedRatio)
    }

    pub(crate) fn tracks_speed(&self) -> bool {
        self.properties.iter().any(|p| {
            p.property.attribute() == Some(Attribute::Speed)
                || matches!(p.property, Property::MaxHpRatioAboveSpeed { .. })
                || matches!(
                    p.property,
                    Property::CurrencyWars(
                        CurrencyWarsProperty::FrontStrengthPerTenSpeed
                            | CurrencyWarsProperty::BackStrengthPerTenSpeed
                    )
                )
        })
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
/// 活动属性状态的来源、层数与剩余寿命。
pub struct ModifierState {
    /// 所属对象的稳定标识。
    pub id: String,
    /// 施加该状态的单位 ID。
    pub source: String,
    /// 本次施加或当前持有的状态层数。
    pub stacks: u32,
    /// 剩余寿命事件次数，None 表示无有限计时。
    pub remaining_ticks: Option<u32>,
}

/// 单场战斗内的状态种类编号。来源、传递链接与周期伤害序号独立区分实例。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ModifierId(pub(crate) usize);

/// 活动状态仅保留编号和来源名称的借用，导出时再生成外部状态。
#[derive(Clone, Copy)]
pub(crate) struct ActiveModifier<'a> {
    pub(crate) id: ModifierId,
    pub(crate) source: &'a str,
    pub(crate) stacks: u32,
    pub(crate) remaining_ticks: Option<u32>,
}

/// 状态定义与施加或刷新时求值的属性快照。
#[derive(Clone)]
pub(crate) struct ModifierInstance<'a> {
    /// 所属对象的当前运行状态。
    pub state: ActiveModifier<'a>,
    /// 独立区分本地状态和不同传递规则的同名状态。
    pub(crate) link: Option<&'a MemospriteStatusLink>,
    /// Exact applying instance for recipient event lifetimes.
    pub(crate) source_index: usize,
    /// 借用施加时选定的共享规则。
    pub definition: &'a ModifierDefinition,
    // Values are evaluated at application/stack time and replaced on refresh.
    /// 施加或刷新时求值的每层属性贡献快照。
    pub values: Vec<(Property, f64)>,
    /// Frozen outgoing damage inputs for a scheduled Dot.
    pub dot: Option<Box<ActiveDot>>,
    /// 持续治疗保留施放时的来源面板，受治疗者属性在每跳读取。
    pub(crate) healing: Option<Box<ActiveHealing>>,
    /// 击破附带状态的元素和每层基础伤害快照。
    pub(crate) break_tick: Option<Box<BreakTick>>,
}

impl ModifierInstance<'_> {
    /// 击破状态中仅持续伤害参与属性查询、延期和引爆。
    pub(crate) fn dot_element(&self) -> Option<crate::elements::Element> {
        self.dot
            .as_ref()
            .map(|dot| dot.snapshot.element)
            .or_else(|| {
                self.break_tick
                    .as_ref()
                    .map(|tick| tick.element)
                    .filter(|element| element.supports_dot())
            })
    }

    pub(crate) fn ticks_on(
        &self,
        event: BattleEvent,
        subject: Option<usize>,
        owner_is_subject: bool,
    ) -> bool {
        self.definition.lifetime.as_ref().is_some_and(|lifetime| {
            lifetime.event == event
                && !self.shared()
                && (event.is_global()
                    || match lifetime.unit {
                        TickUnit::Owner => owner_is_subject,
                        TickUnit::Source => subject == Some(self.source_index),
                    })
        })
    }

    pub(crate) fn shared(&self) -> bool {
        self.link
            .is_some_and(|rule| rule.mode == StatusLinkMode::Shared)
    }

    fn has_currency_wars(&self) -> bool {
        self.values
            .iter()
            .any(|(property, _)| matches!(property, Property::CurrencyWars(_)))
    }
}

/// 记录本次击破的来源动作，结算过的状态才会扣除寿命。
#[derive(Clone)]
pub(crate) struct BreakTick {
    pub element: crate::elements::Element,
    pub per_stack: f64,
    pub action: u32,
    pub ticked: bool,
    pub serial: u64,
}

/// 治疗状态共用来源快照，按自然回合或整次受击分别结算。
#[derive(Clone)]
pub(crate) struct ActiveHealing {
    pub snapshot: HealingSnapshot,
    pub trigger: HealingTrigger,
}

/// 受击次数独立于剩余回合。自然回合开始后新挂的持续治疗从下回合才开始扣减寿命。
#[derive(Clone, Copy)]
pub(crate) enum HealingTrigger {
    Turn {
        ticked: bool,
    },
    Hit {
        remaining: Option<u8>,
        full_hp_energy: u8,
    },
}

impl ModifierInstance<'_> {
    /// 返回移除时按持有者满血条件发放的能量值。
    pub(crate) fn full_hp_energy(&self) -> u8 {
        match self.healing.as_ref().map(|heal| heal.trigger) {
            Some(HealingTrigger::Hit { full_hp_energy, .. }) => full_hp_energy,
            _ => 0,
        }
    }
}

/// 同一次治疗使用的来源面板。低血加成在每次结算时按目标生命判断。
#[derive(Clone, Copy)]
pub(crate) struct HealingSnapshot {
    pub base: f64,
    pub outgoing: f64,
    pub below_half: f64,
    pub below_thirty: f64,
    pub per_missing: f64,
}

/// The snapshot and timer state of an applied Dot.
#[derive(Clone)]
pub(crate) struct ActiveDot {
    /// Identity per owner that survives refresh but changes after removal.
    pub serial: u64,
    /// A resolved tick can spend its current lifetime at the end of the phase.
    pub ticked: bool,
    /// Frozen damage inputs supplied by the first application.
    pub snapshot: DotSnapshot,
}

#[derive(Clone)]
/// Source inputs captured by the runtime instance that first applies a Dot.
pub(crate) struct DotSnapshot {
    /// Runtime index, retained even if the applying unit later dies.
    pub source: usize,
    /// Base damage before the current stack count and live target multipliers.
    pub base_per_stack: f64,
    pub element: crate::elements::Element,
    /// Effective source damage panel as of application.
    pub attacker: Stats,
}

/// 继承跟随入场实例，独立于可移除的属性状态。
#[derive(Clone)]
pub(crate) enum InheritedValue {
    Snapshot(f64),
    Dynamic { owner: usize, ratio: f64 },
}

/// 同一次遍历分开收集逐段倍率和攻击组倍率，逐段来源保留实例顺序。
#[derive(Default)]
pub(crate) struct SuperBreakGrants {
    pub(crate) segment: Vec<f64>,
    pub(crate) skill: f64,
    pub(crate) trace: f64,
}

#[derive(Clone, Default)]
/// 单个单位拥有的全部活动属性状态。
pub(crate) struct ModifierBook<'a> {
    /// 当前所有活动状态实例。
    pub instances: Vec<ModifierInstance<'a>>,
    next_periodic_serial: u64,
    /// 曾有正值的行动或追击限制。结算到调度边界时合并同批刷新与移除。
    follow_up_blocked: bool,
    /// 行动轴每次推进都要检查暂停。未装过暂停状态的单位可跳过实例遍历。
    tracks_timeline: bool,
    // 状态移除后保留位，读取时只计入本实例的继承值与活动状态。
    touched: u32,
    /// 曾安装按装备件数增伤的状态。和属性标记一样，移除后按当前实例求值。
    pub(crate) tracks_equipment_damage: bool,
    inherited_mask: u32,
    inherited: Box<[InheritedValue]>,
    pub(crate) base_speed: f64,
    pub(crate) speed_dirty: bool,
    live_speed: bool,
    pub(crate) speed_steps: f64,
    current_speed: f64,
    /// 只有专属增幅变化时才需要重新计算该角色的倍率。
    pub(crate) currency_wars_revision: u64,
}

impl<'a> ModifierBook<'a> {
    pub(crate) fn needs_speed_update(&self) -> bool {
        self.speed_dirty || self.live_speed
    }

    /// 返回速度变化是否改变了生命上限加成。
    pub(crate) fn update_speed_steps(&mut self, speed: f64) -> bool {
        self.speed_dirty = false;
        let steps = (speed / 10.0).floor();
        if self.speed_steps != steps {
            self.speed_steps = steps;
            self.currency_wars_revision += 1;
        }
        let previous = std::mem::replace(&mut self.current_speed, speed);
        previous != speed
            && self.instances.iter().any(|m| {
                m.values.iter().any(|&(property, _)| match property {
                    Property::MaxHpRatioAboveSpeed { threshold } => {
                        (previous > f64::from(threshold)) != (speed > f64::from(threshold))
                    }
                    _ => false,
                })
            })
    }

    pub(crate) fn touches(&self, stat: Attribute) -> bool {
        self.touched & (1 << stat as u8) != 0
            && (!self.instances.is_empty() || self.inherited_mask != 0)
    }

    pub(crate) fn set_inheritance(&mut self, mut values: Vec<(Attribute, InheritedValue)>) {
        values.sort_unstable_by_key(|(stat, _)| *stat as u8);
        for (stat, value) in &values {
            self.inherited_mask |= 1 << *stat as u8;
            if *stat == Attribute::Speed {
                self.speed_dirty = true;
                self.live_speed = matches!(value, InheritedValue::Dynamic { .. });
            }
        }
        self.touched |= self.inherited_mask;
        self.inherited = values.into_iter().map(|(_, value)| value).collect();
    }

    fn inherited_index(&self, stat: Attribute) -> Option<usize> {
        let bit = 1 << stat as u8;
        if self.inherited_mask & bit == 0 {
            return None;
        }
        // 入场按属性编号排序，低位中置位的个数即该属性在紧凑数组中的位置。
        let index = (self.inherited_mask & (bit - 1)).count_ones();
        Some(index as usize)
    }

    pub(crate) fn inherited(&self, stat: Attribute) -> Option<&InheritedValue> {
        Some(&self.inherited[self.inherited_index(stat)?])
    }

    pub(crate) fn freeze_inheritance(&mut self, stat: Attribute, value: f64) {
        if let Some(index) = self.inherited_index(stat) {
            self.inherited[index] = InheritedValue::Snapshot(value);
        }
    }

    /// 按 ID、来源和叠层规则施加状态，返回本次写入的实例以绑定持续效果。
    pub fn apply(
        &mut self,
        id: ModifierId,
        source: (usize, &'a str),
        stacks: u32,
        definition: &'a ModifierDefinition,
        values: Vec<(Property, f64)>,
        dot: Option<DotSnapshot>,
    ) -> &mut ModifierInstance<'a> {
        let (source_index, source) = source;
        let position = self.instances.iter().position(|m| {
            m.state.id == id
                && m.link.is_none()
                && (definition.stack_mode == StackMode::ReplaceGlobal
                    || m.source_index == source_index)
        });
        let stacks = position
            .filter(|_| definition.stack_mode == StackMode::AddBySource)
            .map_or(stacks, |i| {
                self.instances[i].state.stacks.saturating_add(stacks)
            })
            .min(definition.max_stacks);
        let dot = dot.map(|snapshot| {
            let prior = position
                .and_then(|index| self.instances[index].dot.as_deref())
                .filter(|dot| dot.snapshot.source == snapshot.source);
            let serial = match prior {
                Some(dot) => dot.serial,
                None => {
                    self.next_periodic_serial += 1;
                    self.next_periodic_serial
                }
            };
            Box::new(ActiveDot {
                serial,
                ticked: false,
                snapshot,
            })
        });
        let instance = ModifierInstance {
            link: None,
            state: ActiveModifier {
                id,
                source,
                stacks,
                remaining_ticks: definition.lifetime.as_ref().map(|l| l.ticks),
            },
            source_index,
            definition,
            values,
            dot,
            healing: None,
            break_tick: None,
        };
        let index = position.unwrap_or(self.instances.len());
        self.install(position, instance);
        &mut self.instances[index]
    }

    pub(crate) fn install(&mut self, position: Option<usize>, instance: ModifierInstance<'a>) {
        use crate::model::Permission;
        self.follow_up_blocked |= instance.values.iter().any(|&(property, value)| {
            matches!(
                property,
                Property::Restrict(
                    Permission::Action | Permission::Timeline | Permission::FollowUp
                )
            ) && value > 0.
        });
        for change in &instance.definition.properties {
            self.tracks_timeline |= change.property == Property::Restrict(Permission::Timeline);
            self.tracks_equipment_damage |=
                matches!(change.property, Property::EquipmentDamageBonus { .. });
            if let Some(stat) = change.property.attribute() {
                self.touched |= 1 << stat as u8;
                if stat == Attribute::Speed
                    && matches!(change.property, Property::Conversion { .. })
                {
                    self.live_speed = true;
                }
            }
        }
        if instance.has_currency_wars() {
            self.currency_wars_revision += 1;
        }
        if let Some(i) = position {
            self.instances[i] = instance;
        } else {
            self.instances.push(instance);
        }
    }

    /// 直接接收源实例的已结算层数和剩余时间，避免重复叠层或重新求值。
    pub(crate) fn receive(
        &mut self,
        rule: &'a MemospriteStatusLink,
        source: &ModifierInstance<'a>,
    ) {
        let position = self.instances.iter().position(|m| {
            m.link.is_some_and(|link| std::ptr::eq(link, rule))
                && (source.definition.stack_mode == StackMode::ReplaceGlobal
                    || m.source_index == source.source_index)
        });
        self.install(
            position,
            ModifierInstance {
                link: Some(rule),
                state: source.state,
                source_index: source.source_index,
                definition: source.definition,
                values: source.values.clone(),
                dot: None,
                healing: source.healing.clone(),
                break_tick: None,
            },
        );
    }

    /// 共享状态只在原持有者处扣减寿命。断开链接时清理全部对应实例。
    pub(crate) fn sync_shared(
        &mut self,
        rule: &MemospriteStatusLink,
        source: Option<&Self>,
    ) -> bool {
        let before = self.instances.len();
        self.instances.retain_mut(|m| {
            if !m.link.is_some_and(|link| std::ptr::eq(link, rule)) {
                return true;
            }
            if let Some(original) = source.and_then(|book| {
                book.instances.iter().find(|other| {
                    other.link.is_none()
                        && other.state.id == m.state.id
                        && other.source_index == m.source_index
                })
            }) {
                m.state.remaining_ticks = original.state.remaining_ticks;
                return true;
            }
            self.speed_dirty |= m.definition.tracks_speed();
            if m.has_currency_wars() {
                self.currency_wars_revision += 1;
            }
            false
        });
        self.instances.len() != before
    }

    pub(crate) fn attach_break_tick(
        &mut self,
        id: ModifierId,
        source: usize,
        element: crate::elements::Element,
        per_stack: f64,
        action: u32,
    ) -> Result<(), String> {
        let instance = self
            .instances
            .iter_mut()
            .find(|m| m.state.id == id && m.source_index == source)
            .ok_or("missing break status")?;
        self.next_periodic_serial += 1;
        instance.break_tick = Some(Box::new(BreakTick {
            element,
            per_stack,
            action,
            ticked: false,
            serial: self.next_periodic_serial,
        }));
        Ok(())
    }

    /// 按状态编号和施加者实例查找持续伤害快照。
    pub fn dot_snapshot(&self, id: ModifierId, source: usize) -> Option<&DotSnapshot> {
        self.instances
            .iter()
            .filter(|instance| instance.state.id == id)
            .filter_map(|instance| instance.dot.as_deref().map(|dot| &dot.snapshot))
            .find(|snapshot| snapshot.source == source)
    }

    /// Resolve an opening-phase entry if the same application is still active.
    pub fn active_dot(&self, serial: u64) -> Option<(usize, u32, &DotSnapshot)> {
        self.instances
            .iter()
            .enumerate()
            .find_map(|(index, instance)| {
                let dot = instance.dot.as_deref().filter(|dot| dot.serial == serial)?;
                let fixed = instance
                    .definition
                    .properties
                    .iter()
                    .any(|p| matches!(p.property, Property::UnscaledDot(_)));
                let stacks = if fixed { 1 } else { instance.state.stacks };
                Some((index, stacks, &dot.snapshot))
            })
    }

    /// 此实体是否持有该来源可单独撤销的状态。
    pub(crate) fn has_source(&self, id: ModifierId, source: usize) -> bool {
        self.instances
            .iter()
            .any(|m| m.state.id == id && !m.shared() && m.source_index == source)
    }

    /// 按 ID 和可选来源移除状态，返回移除数量和是否需要刷新生命上限。
    pub fn remove(&mut self, id: ModifierId, source: Option<usize>) -> (usize, bool) {
        let before = self.instances.len();
        let mut tracks_hp = false;
        self.instances.retain(|m| {
            if m.state.id != id || m.shared() || source.is_some_and(|index| m.source_index != index)
            {
                return true;
            }
            self.speed_dirty |= m.definition.tracks_speed();
            tracks_hp |= m.definition.tracks_hp();
            if m.has_currency_wars() {
                self.currency_wars_revision += 1;
            }
            false
        });
        (before - self.instances.len(), tracks_hp)
    }

    /// 按事件和主体扣减寿命，移除到期状态并按顺序报告其 ID。
    pub fn tick(
        &mut self,
        event: BattleEvent,
        subject: Option<usize>,
        owner_is_subject: bool,
        mut on_expire: impl FnMut(ModifierId, u8),
    ) {
        self.instances.retain_mut(|m| {
            if m.ticks_on(event, subject, owner_is_subject) {
                if m.dot
                    .as_mut()
                    .is_some_and(|dot| !std::mem::take(&mut dot.ticked))
                    || m.break_tick
                        .as_mut()
                        .is_some_and(|tick| !std::mem::take(&mut tick.ticked))
                    || m.healing
                        .as_mut()
                        .is_some_and(|heal| match &mut heal.trigger {
                            HealingTrigger::Turn { ticked } => !std::mem::take(ticked),
                            HealingTrigger::Hit { .. } => false,
                        })
                {
                    return true;
                }
                let left = m
                    .state
                    .remaining_ticks
                    .as_mut()
                    .expect("有限寿命在状态施加时初始化");
                *left -= 1;
                if *left == 0 {
                    self.speed_dirty |= m.definition.tracks_speed();
                    if m.has_currency_wars() {
                        self.currency_wars_revision += 1;
                    }
                    on_expire(m.state.id, m.full_hp_energy());
                    return false;
                }
            }
            true
        });
    }

    /// 统一覆盖驱散、自然到期与替换。暂时没有合法目标时继续等待。
    pub(crate) fn follow_up_recovered(&self) -> bool {
        use crate::model::Permission;
        self.follow_up_blocked
            && !self.restricted(Permission::Action)
            && !self.restricted(Permission::FollowUp)
    }

    pub(crate) fn acknowledge_follow_up_recovery(&mut self) {
        self.follow_up_blocked = false;
    }

    /// 任一有效来源均可限制权限。
    /// 强制执行本人的回合招式时，助战无法代替该招式，终结技仍沿用原控制权。
    pub(crate) fn automatic_turn(&self) -> bool {
        self.instances.iter().any(|m| {
            m.values
                .iter()
                .any(|&(p, v)| p == Property::AutomaticTurn && v > 0.)
        })
    }

    pub(crate) fn restricted(&self, permission: crate::model::Permission) -> bool {
        use crate::model::Permission;
        if permission == Permission::Timeline && !self.tracks_timeline {
            return false;
        }
        self.instances.iter().any(|m| {
            m.values.iter().any(|&(p, v)| {
                v > 0.
                    && (p == Property::Restrict(permission)
                        || (permission == Permission::Action
                            && p == Property::Restrict(Permission::Timeline)))
            })
        })
    }

    pub(crate) fn immune(&self, kind: crate::model::StatusKind) -> bool {
        self.instances.iter().any(|m| {
            m.values
                .iter()
                .any(|&(p, v)| matches!(p,Property::Immunity(k) if k.includes(kind)) && v > 0.0)
        })
    }

    pub(crate) fn has_dot(&self, element: crate::elements::Element) -> bool {
        self.instances
            .iter()
            .any(|m| m.dot_element() == Some(element))
    }

    /// 结算时读取目标状态，普通攻击与持续伤害共用。
    pub(crate) fn bonus_against_dot(&self, target: &ModifierBook<'_>) -> Result<f64, String> {
        self.sum_matching(|p| matches!(p, Property::DamageBonusAgainstDot(e) if target.has_dot(e)))
    }

    /// 合计指定属性的逐层贡献和首层贡献，非有限合计返回错误。
    pub fn delta(&self, property: Property) -> Result<f64, String> {
        self.sum_matching(|p| {
            p == property
                || (property == Property::DotVulnerability && p == Property::DotVulnerabilityOnce)
                || matches!((property, p),
                    (Property::MaxHpRatio, Property::MaxHpRatioAboveSpeed { threshold })
                        if self.current_speed > f64::from(threshold))
        })
    }

    fn sum_matching(&self, active: impl Fn(Property) -> bool + Copy) -> Result<f64, String> {
        let value: f64 = self
            .instances
            .iter()
            .flat_map(|m| {
                m.values
                    .iter()
                    .filter(move |&&(p, _)| active(p))
                    .map(move |&(p, v)| match p {
                        Property::DotVulnerabilityOnce | Property::DamageBonusTaken => v,
                        _ => v * f64::from(m.state.stacks),
                    })
            })
            .sum();
        if !value.is_finite() {
            return Err("nonfinite modifier property sum".into());
        }
        Ok(value)
    }

    /// 按实例顺序收集本段适用的转化倍率。broken 表示段首实际破韧状态，独立于结界。
    pub(crate) fn super_break_grants(&self, broken: bool) -> Result<SuperBreakGrants, String> {
        let mut grants = SuperBreakGrants::default();
        for instance in &self.instances {
            for &(property, value) in &instance.values {
                let grouped = match property {
                    Property::SuperBreak => None,
                    Property::SuperBreakBrokenOnly if broken => None,
                    Property::SkillSuperBreak => Some(&mut grants.skill),
                    Property::AttackSuperBreak => Some(&mut grants.trace),
                    _ => continue,
                };
                let ratio = value * f64::from(instance.state.stacks);
                if !ratio.is_finite() || ratio < 0. {
                    return Err("invalid super break multiplier".into());
                }
                if let Some(total) = grouped {
                    *total += ratio;
                } else if ratio > 0. {
                    grants.segment.push(ratio);
                }
            }
        }
        Ok(grants)
    }

    pub(crate) fn reduction_disabled(&self) -> bool {
        self.instances.iter().any(|m| {
            m.state.stacks > 0
                && m.values
                    .iter()
                    .any(|&(p, v)| p == Property::DisableDamageReduction && v > 0.0)
        })
    }

    pub(crate) fn stack_retention(&self) -> f64 {
        let mut retained = 1.0;
        for instance in &self.instances {
            for (property, value) in &instance.values {
                if *property != Property::DamageReduction {
                    continue;
                }
                retained *= (1.0 - value).powf(f64::from(instance.state.stacks));
            }
        }
        retained
    }

    /// 合并面板和活动状态的承伤倍率。
    pub fn damage_retention(&self, base: f64) -> Result<f64, String> {
        Ok(crate::math::damage_retention(base)? * self.stack_retention())
    }

    /// 按种类查询任一来源的活动状态。
    pub(crate) fn contains(&self, id: ModifierId) -> bool {
        self.instances.iter().any(|m| m.state.id == id)
    }
}
