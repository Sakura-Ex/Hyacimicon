//! 偏偏希望无价。
use crate::light_cones::support::*;

/// @cone 23028
pub(in crate::light_cones) fn convert_crit_damage(
    [_, crit_threshold, crit_step, damage_per_stack, stack_limit, defense_ignore, duration_turns]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    let base = u16::try_from(ticks((crit_threshold * 100.).round())?).ok()?;
    let step = u16::try_from(ticks((crit_step * 100.).round())?).ok()?;
    let excess = Expression::Subtract {
        left: Box::new(scaled(total(Attribute::CritDamage), 100.)),
        right: Box::new(num(f64::from(base))),
    };
    let steps = Expression::Divide {
        left: Box::new(excess),
        right: Box::new(num(f64::from(step))),
    };
    // 容差的单位是档数。先除以每档百分点，再校正临界值并向下取整。
    let whole = Expression::Floor {
        value: Box::new(Expression::Add {
            left: Box::new(steps),
            right: Box::new(num(1e-10)),
        }),
    };
    let cond = cap(
        Expression::Maximum {
            left: Box::new(whole),
            right: Box::new(num(0.)),
        },
        f64::from(count(stack_limit)?),
    );
    let add = move |event, condition| {
        timed(
            event,
            condition,
            "ignore",
            SelfUnit,
            duration_turns,
            vec![pierce(ULTIMATE_OR_INSERT, defense_ignore)],
        )
    };
    Some(vec![
        passive(vec![hit_change(
            INSERT,
            cond,
            HitStat::Damage,
            damage_per_stack,
        )]),
        add(E::BattleStart, None),
        add(E::ActionEnd, kind(Act::Basic)),
    ])
}
