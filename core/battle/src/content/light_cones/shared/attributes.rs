use super::*;
pub(in crate::light_cones) fn field(field: FieldValue) -> Expression {
    Expression::Field { field }
}
pub(in crate::light_cones) fn total(stat: Attribute) -> Expression {
    Expression::Attribute {
        stat,
        read: Read::Total,
    }
}
pub(in crate::light_cones) fn test(
    left: Expression,
    comparison: Comparison,
    right: Expression,
) -> Expression {
    Expression::Test {
        left: Box::new(left),
        comparison,
        right: Box::new(right),
    }
}
pub(in crate::light_cones) fn times(left: Expression, right: Expression) -> Expression {
    Expression::Multiply {
        left: Box::new(left),
        right: Box::new(right),
    }
}
pub(in crate::light_cones) fn cap(left: Expression, limit: f64) -> Expression {
    Expression::Minimum {
        left: Box::new(left),
        right: Box::new(num(limit)),
    }
}
pub(in crate::light_cones) fn steps(value: Expression, step: f64) -> Expression {
    Expression::Floor {
        value: Box::new(Expression::Divide {
            left: Box::new(value),
            right: Box::new(num(step)),
        }),
    }
}
pub(in crate::light_cones) fn live(stat: Attribute, value: Expression) -> PropertyChange {
    PropertyChange {
        property: P::conversion(stat),
        value,
    }
}
pub(in crate::light_cones) fn at_hp(op: Comparison, threshold: f64) -> Expression {
    test(
        hp(SelfUnit, TargetHealthField::Hp),
        op,
        scaled(Expression::MaxHp, threshold),
    )
}
pub(in crate::light_cones) fn range(
    check: Expression,
    stat: Attribute,
    base: Option<FieldValue>,
    amount: f64,
) -> Vec<ConeEffect> {
    let value = scaled(check, amount);
    vec![passive(vec![live(
        stat,
        match base {
            None => value,
            Some(base) => times(field(base), value),
        },
    )])]
}
pub(in crate::light_cones) fn range_hp(
    op: Comparison,
    threshold: f64,
    stat: Attribute,
    base: Option<FieldValue>,
    amount: f64,
) -> Vec<ConeEffect> {
    range(at_hp(op, threshold), stat, base, amount)
}
pub(in crate::light_cones) fn range_points(
    op: Comparison,
    threshold: f64,
    stat: Attribute,
    base: Option<FieldValue>,
    amount: f64,
) -> Vec<ConeEffect> {
    range(
        test(field(FieldValue::Punchlines), op, num(threshold)),
        stat,
        base,
        amount,
    )
}

pub(in crate::light_cones) fn held(stat: Attribute, value: Expression) -> PropertyChange {
    PropertyChange {
        property: P::HolderConversion(stat),
        value,
    }
}
pub(in crate::light_cones) fn shielded() -> Expression {
    test(
        hp(SelfUnit, TargetHealthField::Shield),
        Comparison::Greater,
        num(0.),
    )
}
pub(in crate::light_cones) fn revoke(id: String) -> Effect {
    Effect::RevokeModifier { id }
}

// 团队属性逐人读取。晚入场的忆灵同样取得，持有者复活时重新铺设。
pub(in crate::light_cones) fn range_moment(amount: f64) -> Vec<ConeEffect> {
    vec![passive(vec![live(
        Attribute::Elation,
        scaled(field(FieldValue::InMoment), amount),
    )])]
}

pub(in crate::light_cones) fn aura(properties: Vec<PropertyChange>) -> Vec<ConeEffect> {
    aura_with(None, properties)
}
pub(in crate::light_cones) fn unique_aura(
    id: LightConeId,
    property: PropertyChange,
) -> Vec<ConeEffect> {
    aura_with(Some(id), vec![property])
}

pub(in crate::light_cones) fn aura_with(
    group: Option<LightConeId>,
    mut properties: Vec<PropertyChange>,
) -> Vec<ConeEffect> {
    properties.push(constant(P::ExcludeFromInheritance, 1.));
    let mode = group.map_or(StackMode::ReplaceBySource, unique);
    let rule =
        move |reg: &mut Register<'_>| mode_status(reg, "aura", mode, None, properties.clone());
    let apply = move |id: String| match group {
        Some(group) => when(
            not(grouped(group, SelfUnit)),
            vec![activate(id, TeamAuraRecipients)],
        ),
        None => activate(id, TeamAuraRecipients),
    };
    let start = rule.clone();
    let enter = rule.clone();
    let death = rule.clone();
    let revive = rule.clone();
    let mut listeners = vec![
        ConeEffect {
            priority: -80,
            ..on(E::BattleStart, move |reg| Ok(vec![apply(start(reg)?)]))
        },
        watch(E::MemospriteEnter, move |reg| {
            let id = enter(reg)?;
            let available = group.map_or(Condition::EventTargetInTeam, |_| {
                all(vec![Condition::EventTargetInTeam, has(&id, SelfUnit)])
            });
            Ok(vec![when(available, vec![activate(id, EventTarget)])])
        }),
        on(E::Death, move |reg| Ok(vec![revoke(death(reg)?)])),
        on(E::Revive, move |reg| Ok(vec![apply(revive(reg)?)])),
    ];
    if group.is_some() {
        // 先清掉旧来源的状态，再由仍在场的同组装备接替。
        listeners.push(ConeEffect {
            priority: 80,
            ..watch(E::Death, move |reg| {
                Ok(vec![when(
                    all(vec![
                        Condition::EventTargetInTeam,
                        not(flag(EventFlag::TargetIsSelf)),
                    ]),
                    vec![apply(rule(reg)?)],
                )])
            })
        });
    }
    listeners
}
pub(in crate::light_cones) fn layers(
    reg: &mut Register<'_>,
    name: &str,
    limit: u32,
    lifetime: Option<Lifetime>,
    properties: Vec<PropertyChange>,
) -> Result<String, String> {
    reg(
        name,
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: limit,
            lifetime,
            properties,
        },
        None,
    )
}
pub(in crate::light_cones) fn cooldown(
    reg: &mut Register<'_>,
    turns_left: u32,
    mut effects: Vec<Effect>,
) -> Result<Effect, String> {
    let id = define(reg, "lock", turns(turns_left), vec![])?;
    effects.insert(0, activate(id.clone(), SelfUnit));
    Ok(when(missing(&id, SelfUnit), effects))
}

/// 开场和后入场成员共享装备者属性对应的元素增伤。
pub(in crate::light_cones) fn element_aura(
    element: Element,
    matching_damage: f64,
) -> [ConeEffect; 4] {
    let rule = move |register: &mut Register<'_>| {
        define(
            register,
            element.name(),
            None,
            vec![
                hit_change(
                    HitFilter::Element(element),
                    num(1.),
                    HitStat::Damage,
                    matching_damage,
                ),
                constant(P::ExcludeFromInheritance, 1.),
            ],
        )
    };
    let equip = move |register: &mut Register<'_>| {
        Ok(vec![when(
            Condition::CombatElement {
                target: SelfUnit,
                element,
            },
            vec![activate(rule(register)?, TeamAuraRecipients)],
        )])
    };
    [
        ConeEffect {
            priority: -80,
            ..on(E::BattleStart, equip)
        },
        watch(E::MemospriteEnter, move |register| {
            let id = rule(register)?;
            Ok(vec![when(
                all(vec![has(&id, SelfUnit), Condition::EventTargetInTeam]),
                vec![activate(id, EventTarget)],
            )])
        }),
        on(E::Death, move |register| Ok(vec![revoke(rule(register)?)])),
        on(E::Revive, equip),
    ]
}
