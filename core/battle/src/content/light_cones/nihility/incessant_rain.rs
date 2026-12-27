//! 雨一直下。
use crate::light_cones::support::*;

/// @cone 23007
pub(in crate::light_cones) fn apply_aether_code(
    [_, base_chance, vulnerability, debuff_threshold, crit_rate]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let debuff_threshold = u8::try_from(ticks(debuff_threshold)?).ok()?;
    Some(vec![
        passive(vec![hit_change(
            HitFilter::Any,
            hit_count_at_least(HitValue::DebuffCount, debuff_threshold),
            HitStat::CritRate,
            crit_rate,
        )]),
        ConeEffect {
            condition: Some(active_skill()),
            ..on(E::AttackCompleted, move |register| {
                let id = debuff(
                    register,
                    "aether",
                    unique(LightConeId::INCESSANT_RAIN),
                    1,
                    Some(base_chance),
                    vec![vuln(vulnerability)],
                )?;
                Ok(pick_one(
                    "cone.23007.chosen",
                    struck(),
                    not(grouped(LightConeId::INCESSANT_RAIN, ContextTarget)),
                    activate(id, ContextTarget),
                ))
            })
        },
    ])
}
