use super::Effect;
use crate::expression::Expression;

/// 直接操作对本笔目标的结算结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EffectStatus {
    /// 操作成立，实际变化量可以为零。
    Applied,
    /// 目标抵抗了本次操作。
    Resisted,
    /// 规则阻止了本次操作。
    Blocked,
    /// 跳过本笔操作。
    Skipped,
    /// 结算途中中断。
    Interrupted,
}

/// [效果回执](Effect::WithResult)的读数。逐笔分支可读取当前记录及整批统计，完成分支可读取整批统计。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum OutcomeField {
    /// 本笔请求量。
    Requested,
    /// 本笔实际变化量。伤害取生命实扣，状态取新增层数。
    Actual,
    /// 本笔超出上限的量。伤害取扣盾后超过生命实扣的余量，包含非致死限制保留的部分。
    Overflow,
    /// 本笔低于下限的量。
    Underflow,
    /// 本笔护盾吸收量。
    Absorbed,
    /// 整批记录数。
    Count,
    /// 整批操作成立的记录数。
    SuccessCount,
    /// 整批请求量之和。
    TotalRequested,
    /// 整批实际变化量之和。
    TotalActual,
    /// 整批超出上限的量之和。
    TotalOverflow,
    /// 整批低于下限的量之和。
    TotalUnderflow,
    /// 整批护盾吸收量之和。
    TotalAbsorbed,
    /// 整批符合指定状态的记录数。
    StatusCount { status: EffectStatus },
}

impl OutcomeField {
    /// 构造读取当前回执的表达式。
    ///
    /// 能量从 94 增至上限 100，逐笔记录实际增加的 6 点，完成时记录整批溢出的 8 点。
    ///
    /// ```
    /// use battle_core::{engine::simulate, expression::Expression, model::*};
    /// # let unit = |id: battle_core::model::UnitId, speed: f64| Unit {
    /// #     id, initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
    /// #     stats: Stats {
    /// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
    /// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
    /// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0.,
    /// #         vulnerability: 0., damage_reduction: 0., independent_multiplier: 1.,
    /// #         toughness_broken: true, healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
    /// #     },
    /// #     actions: vec![Action {
    /// #         id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
    /// #         energy_cost: 0., energy_gain: 0., preselection: None, effects: vec![],
    /// #     }],
    /// # };
    /// # let mut scene = Scenario {
    /// #     mechanics: Mechanics::default(), max_av: 125., max_actions: 10,
    /// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     allies: vec![unit(battle_core::model::UnitId(0), 100.)], waves: vec![vec![unit(battle_core::model::UnitId(1), 50.)]],
    /// # };
    /// scene.allies[0].initial_energy = 94.;
    /// scene.max_actions = 1;
    /// let energy = Resource::Target { target: Target::SelfUnit, kind: UnitResource::Energy };
    /// scene.allies[0].actions[0].effects = vec![Effect::WithResult {
    ///     effect: Box::new(Effect::ChangeResource {
    ///         resource: energy,
    ///         operation: ResourceOperation::Add,
    ///         amount: Expression::Constant { value: 14. },
    ///         on_result: vec![],
    ///     }),
    ///     on_each: vec![Effect::SetDynamicValue {
    ///         target: Target::ContextTarget, key: "credited".into(),
    ///         value: OutcomeField::Actual.read(),
    ///     }],
    ///     on_complete: vec![Effect::SetDynamicValue {
    ///         target: Target::SelfUnit, key: "excess".into(),
    ///         value: OutcomeField::TotalOverflow.read(),
    ///     }],
    /// }];
    /// let result = simulate(&scene, 7).unwrap();
    /// let hero = result.units.iter().find(|u| u.id == UnitId(0)).unwrap();
    /// assert_eq!(hero.dynamic_values[&"credited".into()], 6.);
    /// assert_eq!(hero.dynamic_values[&"excess".into()], 8.);
    /// ```
    pub fn read(self) -> Expression {
        Expression::Outcome { field: self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutcomeKind {
    Resource,
    Modifier,
    Dispel,
    Heal,
    Shield,
    Damage,
}

impl Effect {
    /// 回执与原操作共用执行节点，监听、选人和调度读取同一个操作。
    pub(crate) fn direct_operation(&self) -> &Self {
        match self {
            Self::WithResult { effect, .. } | Self::WithCommittedHit { effect, .. } => effect,
            _ => self,
        }
    }

    pub(crate) fn outcome_kind(&self) -> Option<OutcomeKind> {
        use Effect::*;
        Some(match self {
            ChangeResource { .. } => OutcomeKind::Resource,
            ApplyModifier { .. } | AddModifier { .. } => OutcomeKind::Modifier,
            Dispel { .. } | DispelLatest { .. } | DispelMatching { .. } | DispelWith { .. } => {
                OutcomeKind::Dispel
            }
            Heal { .. } | DynamicHeal { .. } | HealBy { .. } => OutcomeKind::Heal,
            Shield { .. } | LayeredShield { .. } | TeamShield { .. } => OutcomeKind::Shield,
            Damage { .. }
            | DynamicDamage { .. }
            | DynamicElementalDamage { .. }
            | ElementalDamage { .. }
            | ElementalDamageBy { .. }
            | FormulaDamage { .. } => OutcomeKind::Damage,
            _ => return None,
        })
    }
}
