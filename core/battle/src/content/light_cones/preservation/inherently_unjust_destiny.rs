//! 命运从未公平。
use crate::light_cones::support::*;

/// @cone 23023
pub(in crate::light_cones) fn expose_on_follow_up(
    [_, crit_damage, crit_turns, base_chance, vulnerability, duration_turns]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    let crit_turns = ticks(crit_turns)?;
    Some(vec![
        watch(E::ShieldGained, move |register| {
            let id = define(
                register,
                "fortune",
                turns(crit_turns),
                vec![bonus(Attribute::CritDamage, crit_damage)],
            )?;
            Ok(vec![when(
                all(vec![
                    flag(EventFlag::SourceIsSelf),
                    Condition::EventTargetInTeam,
                ]),
                vec![activate(id, SelfUnit)],
            )])
        }),
        on(E::BeforeDamage, move |register| {
            let id = debuff(
                register,
                "exposed",
                StackMode::ReplaceBySource,
                duration_turns,
                Some(base_chance),
                vec![vuln(vulnerability)],
            )?;
            Ok(vec![when(
                all(vec![hostile(), hit(AttackType::Insert)]),
                vec![activate(id, EventTarget)],
            )])
        }),
    ])
}
