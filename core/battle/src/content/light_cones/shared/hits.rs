//! 将光锥的命中条件展开为引擎在每个受击目标上求值的表达式。
use super::*;
use crate::expression::HitValue;

pub(in crate::light_cones) const ULTIMATE: HitFilter = attacks_filter(false, false, true, false);
pub(in crate::light_cones) const INSERT: HitFilter = attacks_filter(false, false, false, true);
pub(in crate::light_cones) const BASIC_OR_SKILL: HitFilter =
    attacks_filter(true, true, false, false);
pub(in crate::light_cones) const BASIC_OR_ULTIMATE: HitFilter =
    attacks_filter(true, false, true, false);
pub(in crate::light_cones) const ULTIMATE_OR_INSERT: HitFilter =
    attacks_filter(false, false, true, true);

const fn attacks_filter(basic: bool, skill: bool, ultimate: bool, insert: bool) -> HitFilter {
    HitFilter::Attacks {
        basic,
        skill,
        ultimate,
        insert,
    }
}

pub(in crate::light_cones) fn attack_damage(
    basic: bool,
    skill: bool,
    ultimate: bool,
    insert: bool,
) -> Property {
    Property::HitBonus {
        filter: attacks_filter(basic, skill, ultimate, insert),
        stat: HitStat::Damage,
    }
}

pub(in crate::light_cones) fn hit_change(
    filter: HitFilter,
    factor: Expression,
    stat: HitStat,
    value: f64,
) -> PropertyChange {
    let amount = match factor {
        Expression::Constant { value: n } => num(n * value),
        factor => scaled(factor, value),
    };
    change(Property::HitBonus { filter, stat }, amount)
}

pub(in crate::light_cones) fn on_hit_if(condition: Condition) -> Expression {
    Expression::When {
        condition: Box::new(condition),
        value: Box::new(num(1.)),
    }
}
pub(in crate::light_cones) fn hit_count_at_least(
    field: HitValue,
    minimum: impl Into<f64>,
) -> Expression {
    on_hit_if(compare(
        Expression::Hit { field },
        Comparison::GreaterEqual,
        num(minimum.into()),
    ))
}
pub(in crate::light_cones) fn debuffs(limit: u8) -> Expression {
    cap(
        Expression::Hit {
            field: HitValue::DebuffCount,
        },
        f64::from(limit),
    )
}
pub(in crate::light_cones) fn hit_hp(comparison: Comparison, percent: u8) -> Expression {
    on_hit_if(compare(
        hp(ContextTarget, TargetHealthField::Hp),
        comparison,
        scaled(
            hp(ContextTarget, TargetHealthField::MaxHp),
            f64::from(percent) / 100.,
        ),
    ))
}
pub(in crate::light_cones) fn hp_at_least_attacker() -> Expression {
    let ratio = |target| Expression::Divide {
        left: Box::new(hp(target, TargetHealthField::Hp)),
        right: Box::new(hp(target, TargetHealthField::MaxHp)),
    };
    on_hit_if(compare(
        ratio(ContextTarget),
        Comparison::GreaterEqual,
        ratio(SelfUnit),
    ))
}
pub(in crate::light_cones) fn full_energy() -> Expression {
    let max = Expression::TargetMaxEnergy { target: SelfUnit };
    on_hit_if(all(vec![
        compare(max.clone(), Comparison::Greater, num(0.)),
        compare(
            Expression::TargetEnergy { target: SelfUnit },
            Comparison::GreaterEqual,
            max,
        ),
    ]))
}
pub(in crate::light_cones) fn slowed_or_defense_down() -> Expression {
    on_hit_if(any(vec![
        Condition::Slowed {
            target: ContextTarget,
        },
        compare(
            Expression::Hit {
                field: HitValue::DefenseDown,
            },
            Comparison::Greater,
            num(0.),
        ),
    ]))
}
pub(in crate::light_cones) fn either_dot(a: Element, b: Element) -> Expression {
    let dot = |element| Condition::HasDot {
        target: ContextTarget,
        element,
    };
    on_hit_if(any(vec![dot(a), dot(b)]))
}
