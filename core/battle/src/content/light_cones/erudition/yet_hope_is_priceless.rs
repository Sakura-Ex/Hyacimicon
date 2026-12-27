//! 偏偏希望无价。
use crate::light_cones::support::*;

/// @cone 23028
pub(in crate::light_cones) fn convert_crit_damage(
    [_, crit_threshold, crit_step, damage_per_stack, stack_limit, defense_ignore, duration_turns]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    // 按百分点计算整档，抵消临界值乘以 100 时的浮点误差。
    let cond = Expression::Add {
        left: Box::new(scaled(total(Attribute::CritDamage), 100.)),
        right: Box::new(num(1e-10)),
    }
    .capped_steps(
        ticks((crit_threshold * 100.).round())?.try_into().ok()?,
        std::num::NonZeroU16::new(ticks((crit_step * 100.).round())?.try_into().ok()?)?,
        ticks(stack_limit)?.try_into().ok()?,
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
