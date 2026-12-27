//! 偏偏希望无价。
use crate::light_cones::support::*;

/// @cone 23028
pub(in crate::light_cones) fn convert_crit_damage(
    [_, crit_threshold, crit_step, damage_per_stack, stack_limit, defense_ignore, duration_turns]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    let cond = HitCondition::CritDamageSteps {
        base: ticks((crit_threshold * 100.).round())?.try_into().ok()?,
        step: std::num::NonZeroU16::new(ticks((crit_step * 100.).round())?.try_into().ok()?)?,
        cap: ticks(stack_limit)?.try_into().ok()?,
    };
    let add = move |event, condition| {
        timed(
            event,
            condition,
            "ignore",
            SelfUnit,
            duration_turns,
            vec![pierce(HitFilter::UltimateOrInsert, defense_ignore)],
        )
    };
    Some(vec![
        passive(vec![hit_change(
            HitFilter::Insert,
            cond,
            HitStat::Damage,
            damage_per_stack,
        )]),
        add(E::BattleStart, None),
        add(E::ActionEnd, kind(Act::Basic)),
    ])
}
