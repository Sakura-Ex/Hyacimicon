//! 欢愉光锥。
use crate::light_cones::support::*;

pub mod colors_for_tomorrow;
pub mod dazzled_by_a_flowery_world;
pub mod see_you_at_the_worlds_end;
pub mod summer_rides_the_surf;
pub mod upon_the_first_echo_of_aha;
pub mod welcome_to_the_cosmic_city;
pub mod when_she_decided_to_see;

/// 邂逅于下一个花季。
/// @cone 23058
pub(in crate::light_cones) fn convert_max_energy(
    [_, vulnerability, duration_turns, base_regeneration, energy_threshold, regeneration_per_step, excess_limit]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    let excess = Expression::Maximum {
        left: Box::new(diff(
            Expression::TargetMaxEnergy { target: SelfUnit },
            num(energy_threshold),
        )),
        right: Box::new(num(0.)),
    };
    let additional = scaled(steps(cap(excess, excess_limit), 10.), regeneration_per_step);
    Some(vec![
        passive(vec![live(
            Attribute::EnergyRegenRate,
            sum(num(base_regeneration), additional),
        )]),
        on(E::BeforeSkillUse, move |register| {
            let exposed = debuff(
                register,
                "expose",
                unique(LightConeId::UNTIL_THE_FLOWERS_BLOOM_AGAIN),
                duration_turns,
                None,
                vec![vuln(vulnerability)],
            )?;
            Ok(vec![when(
                cast(Act::Elation),
                vec![activate(exposed, AllEnemies)],
            )])
        }),
    ])
}
