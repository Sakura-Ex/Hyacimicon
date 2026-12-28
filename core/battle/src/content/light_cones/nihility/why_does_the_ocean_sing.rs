//! 海洋为何而歌。
use crate::light_cones::support::*;

/// @cone 23047
pub(in crate::light_cones) fn count_own_debuffs(
    [_, base_chance, duration_turns, damage_per_debuff, debuff_limit, speed_ratio, speed_turns]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    const BUSY: &str = "cone.23047.adding";
    let duration_turns = ticks(duration_turns)?;
    let speed_turns = ticks(speed_turns)?;
    let cap = ticks(debuff_limit)?.try_into().ok()?;
    let rule = move |register: &mut Register<'_>| {
        debuff(
            register,
            "trance",
            unique(LightConeId::WHY_DOES_THE_OCEAN_SING),
            duration_turns,
            Some(base_chance),
            vec![constant(
                P::DotVulnerabilityPerDebuff { cap },
                damage_per_debuff,
            )],
        )
    };
    Some(vec![
        watch(E::DebuffApplied, move |register| {
            let id = rule(register)?;
            Ok(vec![when(
                all(vec![is(BUSY, 0.), flag(EventFlag::SourceIsSelf), hostile()]),
                vec![put(BUSY, 1.), activate(id, EventTarget), put(BUSY, 0.)],
            )])
        }),
        watch(E::BeforeAttackHit, move |register| {
            let id = rule(register)?;
            let buff = define(
                register,
                "speed",
                turns(speed_turns),
                vec![constant(P::SpeedAddedRatio, speed_ratio)],
            )?;
            Ok(vec![when(
                all(vec![
                    Condition::EventSourceInTeam,
                    hostile(),
                    has(&id, EventTarget),
                ]),
                vec![activate(buff, EventSource)],
            )])
        }),
        on(E::Death, move |register| Ok(vec![revoke(rule(register)?)])),
    ])
}
