use super::*;
// 变量按装备者分开存储。声明加入装备编号，避开角色、队友和其他装备的同名字段。
pub(in crate::light_cones) fn value(key: &'static str) -> Expression {
    Expression::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}
pub(in crate::light_cones) fn save(key: &'static str, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
pub(in crate::light_cones) fn put(key: &'static str, n: f64) -> Effect {
    save(key, num(n))
}
pub(in crate::light_cones) fn add(key: &'static str, delta: Expression) -> Effect {
    save(
        key,
        Expression::Add {
            left: Box::new(value(key)),
            right: Box::new(delta),
        },
    )
}
pub(in crate::light_cones) fn event_value(field: EventValue) -> Expression {
    Expression::Event { field }
}
pub(in crate::light_cones) fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
pub(in crate::light_cones) fn any(conditions: Vec<Condition>) -> Condition {
    Condition::Any { conditions }
}
pub(in crate::light_cones) fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}
pub(in crate::light_cones) fn is(key: &'static str, n: f64) -> Condition {
    compare(value(key), Comparison::Equal, num(n))
}
pub(in crate::light_cones) fn missing(id: &str, target: Target) -> Condition {
    not(Condition::HasModifier {
        id: id.into(),
        target,
    })
}
pub(in crate::light_cones) fn remove(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
pub(in crate::light_cones) fn once(
    id: LightConeId,
    scope: LimitScope,
    effects: Vec<Effect>,
) -> Effect {
    Effect::Limited {
        scope,
        key: group(id),
        max_uses: 1,
        effects,
    }
}
pub(in crate::light_cones) fn turn_limited(
    cone: LightConeId,
    event: E,
    condition: Option<Condition>,
    length: u32,
    bonus: PropertyChange,
) -> ConeEffect {
    ConeEffect {
        condition,
        ..on(event, move |reg| {
            let id = define(reg, "limited", turns(length), vec![bonus])?;
            Ok(vec![once(
                cone,
                LimitScope::OwnerTurn,
                vec![activate(id, SelfUnit)],
            )])
        })
    }
}
pub(in crate::light_cones) fn sp(n: f64) -> Effect {
    Effect::SkillPoints { amount: num(n) }
}
pub(in crate::light_cones) fn timed(
    event: E,
    condition: Option<Condition>,
    name: &'static str,
    target: Target,
    length: u32,
    changes: Vec<PropertyChange>,
) -> ConeEffect {
    listen(
        event,
        condition,
        status_group(name, target, turns(length), changes),
    )
}
