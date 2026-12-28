//! 重塑时光之忆。
use crate::light_cones::support::*;

/// @cone 23022
pub(in crate::light_cones) fn track_damage_over_time_types(
    [_, attack_per_stack, ignore_per_stack, stack_limit]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    Some(vec![on(E::BeforeDamage, move |register| {
        let id = layers(
            register,
            "prophet",
            stack_limit,
            None,
            vec![
                constant(P::AttackAddedRatio, attack_per_stack),
                pierce(HitFilter::Dot, ignore_per_stack),
            ],
        )?;
        let kinds = [
            (Element::Physical, "cone.23022.bleed"),
            (Element::Thunder, "cone.23022.shock"),
            (Element::Wind, "cone.23022.wind"),
            (Element::Fire, "cone.23022.burn"),
        ];
        Ok(kinds
            .into_iter()
            .map(|(element, key)| {
                when(
                    all(vec![
                        hostile(),
                        is(key, 0.),
                        Condition::HasDot {
                            target: EventTarget,
                            element,
                        },
                    ]),
                    vec![put(key, 1.), activate(id.clone(), SelfUnit)],
                )
            })
            .collect())
    })])
}
