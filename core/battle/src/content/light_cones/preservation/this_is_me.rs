//! 这就是我啦！。
use crate::light_cones::support::*;

/// @cone 21030
pub(in crate::light_cones) fn add_defense_damage(
    [_, defense_ratio]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    Some(vec![on(E::BeforeDamage, move |register| {
        let seen = define(
            register,
            "struck",
            Some(Lifetime {
                event: E::ActionEnd,
                unit: TickUnit::Source,
                ticks: 1,
            }),
            vec![],
        )?;
        let base = define(
            register,
            "impact",
            Some(Lifetime {
                event: E::DamageResolved,
                unit: TickUnit::Source,
                ticks: 1,
            }),
            vec![change(
                P::HitBaseFromSource,
                scaled(total(Attribute::Defense), defense_ratio),
            )],
        )?;
        Ok(vec![when(
            all(vec![
                direct(),
                cast(Act::Ultimate),
                hit(AttackType::Ultimate),
                missing(&seen, EventTarget),
            ]),
            vec![activate(seen, EventTarget), activate(base, EventTarget)],
        )])
    })])
}
