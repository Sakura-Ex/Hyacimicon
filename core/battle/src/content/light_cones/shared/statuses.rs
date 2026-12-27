use super::*;
// 同类规则使用稳定组号，状态 ID 仍由安装者分配。
pub(in crate::light_cones) fn group(id: LightConeId) -> u32 {
    0x4c43_0000 + u32::from(id.raw())
}
pub(in crate::light_cones) fn unique(id: LightConeId) -> StackMode {
    StackMode::ReplaceGroup(group(id))
}
pub(in crate::light_cones) fn grouped(id: LightConeId, target: Target) -> Condition {
    Condition::HasModifierGroup {
        group: group(id),
        target,
    }
}
pub(in crate::light_cones) fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
pub(in crate::light_cones) fn hit(attack_type: AttackType) -> Condition {
    Condition::HitAttackType { attack_type }
}
pub(in crate::light_cones) fn hostile() -> Condition {
    not(Condition::EventTargetInTeam)
}
pub(in crate::light_cones) fn active_skill() -> Condition {
    any(vec![
        cast(Act::Basic),
        cast(Act::Skill),
        cast(Act::Ultimate),
    ])
}
pub(in crate::light_cones) fn each_hit(effects: Vec<Effect>) -> Effect {
    Effect::ForEachAttackTarget { effects }
}
pub(in crate::light_cones) fn sum(left: Expression, right: Expression) -> Expression {
    Expression::Add {
        left: Box::new(left),
        right: Box::new(right),
    }
}
pub(in crate::light_cones) fn diff(left: Expression, right: Expression) -> Expression {
    Expression::Subtract {
        left: Box::new(left),
        right: Box::new(right),
    }
}
pub(in crate::light_cones) fn either(
    condition: Condition,
    then_effects: Vec<Effect>,
    else_effects: Vec<Effect>,
) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects,
    }
}
pub(in crate::light_cones) fn negative(
    reg: &mut Register<'_>,
    name: &str,
    mode: StackMode,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
    chance: Option<f64>,
    properties: Vec<PropertyChange>,
) -> Result<String, String> {
    reg(
        name,
        ModifierDefinition {
            stack_mode: mode,
            max_stacks,
            lifetime,
            properties,
        },
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: chance.map(Chance::Base),
        }),
    )
}
pub(in crate::light_cones) fn debuff(
    reg: &mut Register<'_>,
    name: &str,
    mode: StackMode,
    n: u32,
    chance: Option<f64>,
    changes: Vec<PropertyChange>,
) -> Result<String, String> {
    negative(reg, name, mode, 1, turns(n), chance, changes)
}
pub(in crate::light_cones) fn pierce(filter: HitFilter, value: f64) -> PropertyChange {
    hit_change(filter, HitCondition::Always, HitStat::DefenseIgnore, value)
}
pub(in crate::light_cones) fn vuln(n: f64) -> PropertyChange {
    constant(P::Vulnerability, n)
}
pub(in crate::light_cones) fn defense_down(n: f64) -> PropertyChange {
    constant(P::DefenseReductionTaken, n)
}
pub(in crate::light_cones) fn after_targets(
    condition: Option<Condition>,
    build: impl FnOnce(&mut Register<'_>) -> Steps + 'static,
) -> ConeEffect {
    ConeEffect {
        condition,
        ..on(E::AttackCompleted, move |reg| {
            Ok(vec![each_hit(build(reg)?)])
        })
    }
}
// 随机无放回遍历候选。跳过不合条件者，选中后即使施加失败也停止尝试。
pub(in crate::light_cones) fn pick_one(
    key: &'static str,
    mut selection: TargetSelection,
    condition: Condition,
    effect: Effect,
) -> Vec<Effect> {
    selection.order = TargetOrder::Random;
    vec![
        put(key, 0.),
        Effect::WithTargets {
            selection,
            effects: vec![when(
                all(vec![is(key, 0.), condition]),
                vec![put(key, 1.), effect],
            )],
        },
    ]
}
pub(in crate::light_cones) fn struck() -> TargetSelection {
    TargetSelection {
        area: TargetArea::AttackTargets,
        ..TargetSelection::new(TargetSide::Opposing)
    }
}

pub(in crate::light_cones) fn own_dot(target: Target) -> Condition {
    Condition::HasOwnDot { target }
}
pub(in crate::light_cones) fn stacks(id: &str, target: Target) -> Expression {
    Expression::ModifierStacks {
        id: id.into(),
        target,
    }
}
pub(in crate::light_cones) fn change(property: P, value: Expression) -> PropertyChange {
    PropertyChange { property, value }
}
pub(in crate::light_cones) fn add_stacks(id: String, target: Target, stacks: Expression) -> Effect {
    Effect::AddModifier { id, target, stacks }
}
pub(in crate::light_cones) fn mode_status(
    reg: &mut Register<'_>,
    name: &str,
    stack_mode: StackMode,
    lifetime: Option<Lifetime>,
    properties: Vec<PropertyChange>,
) -> Result<String, String> {
    reg(
        name,
        ModifierDefinition {
            stack_mode,
            max_stacks: 1,
            lifetime,
            properties,
        },
        None,
    )
}
