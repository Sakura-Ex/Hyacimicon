//! 如泥酣眠。
use crate::light_cones::support::*;

/// @cone 23012
pub(in crate::light_cones) fn reward_noncritical_hit(
    [_, crit_rate, duration_turns, cooldown_turns]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    let cd = ticks(cooldown_turns)?;
    Some(vec![on(E::Hit, move |register| {
        let id = define(
            register,
            "sleep",
            turns(duration_turns),
            vec![bonus(Attribute::CritRate, crit_rate)],
        )?;
        let proc = cooldown(register, cd, vec![activate(id, SelfUnit)])?;
        Ok(vec![when(
            all(vec![
                basic_skill(),
                direct(),
                hit(AttackType::Direct),
                not(flag(EventFlag::Critical)),
            ]),
            vec![proc],
        )])
    })])
}
