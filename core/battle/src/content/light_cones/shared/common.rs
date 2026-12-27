use super::*;
// 组合规则在装备登记时展开，战斗引擎只接收普通触发器、状态与表达式。

pub(in crate::light_cones) fn num(value: f64) -> Expression {
    Expression::Constant { value }
}
pub(in crate::light_cones) fn cast(kind: Act) -> Condition {
    Condition::ActionKind { kind }
}
pub(in crate::light_cones) fn flag(flag: EventFlag) -> Condition {
    Condition::EventFlag { flag }
}
pub(in crate::light_cones) fn compare(
    left: Expression,
    comparison: Comparison,
    right: Expression,
) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right,
    }
}
pub(in crate::light_cones) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
pub(in crate::light_cones) fn team(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects,
    }
}

pub(in crate::light_cones) fn team_energy(amount: f64, fixed: bool) -> Effect {
    // 共享能量的忆灵与主人合计只领一次。对阵容角色逐个派发。
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::RosterRow(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![if fixed {
            Effect::Energy {
                amount,
                target: ContextTarget,
            }
        } else {
            Effect::RegenerateEnergy {
                amount: num(amount),
                target: ContextTarget,
            }
        }],
    }
}
pub(in crate::light_cones) fn hp(target: Target, field: TargetHealthField) -> Expression {
    Expression::TargetHealth { target, field }
}
pub(in crate::light_cones) fn heal_target(ratio: f64, lost: bool) -> Effect {
    let max = hp(ContextTarget, TargetHealthField::MaxHp);
    let base = if lost {
        Expression::Subtract {
            left: Box::new(max),
            right: Box::new(hp(ContextTarget, TargetHealthField::Hp)),
        }
    } else {
        max
    };
    let amount = scaled(base, ratio);
    let heal = Effect::DynamicHeal {
        amount,
        target: ContextTarget,
    };
    if lost {
        when(
            compare(
                hp(ContextTarget, TargetHealthField::Hp),
                Comparison::Less,
                hp(ContextTarget, TargetHealthField::MaxHp),
            ),
            vec![heal],
        )
    } else {
        heal
    }
}
pub(in crate::light_cones) fn team_heal(ratio: f64, lost: bool) -> Effect {
    team(vec![heal_target(ratio, lost)])
}

pub(in crate::light_cones) type Steps = Result<Vec<Effect>, String>;
pub(in crate::light_cones) fn sequence(
    event: E,
    observe: bool,
    build: impl FnOnce(&mut Register<'_>) -> Steps + 'static,
) -> ConeEffect {
    listen(
        event,
        None,
        ConeTask::Sequence(Sequence {
            observe,
            build: Box::new(build),
        }),
    )
}
pub(in crate::light_cones) fn on(
    event: E,
    build: impl FnOnce(&mut Register<'_>) -> Steps + 'static,
) -> ConeEffect {
    sequence(event, false, build)
}
pub(in crate::light_cones) fn watch(
    event: E,
    build: impl FnOnce(&mut Register<'_>) -> Steps + 'static,
) -> ConeEffect {
    sequence(event, true, build)
}
pub(in crate::light_cones) fn opening(task: ConeTask) -> ConeEffect {
    ConeEffect {
        priority: -80,
        ..listen(E::WaveStart, None, task)
    }
}
pub(in crate::light_cones) fn passive(properties: Vec<PropertyChange>) -> ConeEffect {
    listen(
        E::BattleStart,
        None,
        status_group("passive", SelfUnit, None, properties),
    )
}
pub(in crate::light_cones) fn during(kind: Act, changes: Vec<PropertyChange>) -> ConeEffect {
    listen(
        E::BeforeSkillUse,
        Some(cast(kind)),
        status_group("skill", SelfUnit, duration(E::ActionEnd, 1), changes),
    )
}
pub(in crate::light_cones) fn bonus(stat: Attribute, amount: f64) -> PropertyChange {
    constant(P::Bonus(stat), amount)
}
pub(in crate::light_cones) fn turns(n: u32) -> Option<Lifetime> {
    duration(E::TurnEnd, n)
}
pub(in crate::light_cones) fn effect(
    event: E,
    condition: Option<Condition>,
    value: Effect,
) -> ConeEffect {
    listen(event, condition, ConeTask::Immediate(value))
}
pub(in crate::light_cones) fn activate(id: String, target: Target) -> Effect {
    Effect::AddModifier {
        id,
        target,
        stacks: num(1.),
    }
}
pub(in crate::light_cones) fn define(
    reg: &mut Register<'_>,
    name: &str,
    lifetime: Option<Lifetime>,
    properties: Vec<PropertyChange>,
) -> Result<String, String> {
    reg(
        name,
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime,
            properties,
        },
        None,
    )
}
