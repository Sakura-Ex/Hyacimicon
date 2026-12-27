//! 决心如汗珠般闪耀。
use crate::light_cones::support::*;

/// @cone 21015
pub(in crate::light_cones) fn ensnare_unmarked_targets(
    [base_chance, defense_reduction, duration_turns]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::BeforeDamage, move |register| {
        let debuff = debuff(
            register,
            "ensnared",
            unique(LightConeId::RESOLUTION_SHINES_AS_PEARLS_OF_SWEAT),
            duration_turns,
            Some(base_chance),
            vec![defense_down(defense_reduction)],
        )?;
        Ok(vec![when(
            all(vec![
                hostile(),
                not(hit(AttackType::Dot)),
                not(flag(EventFlag::BreakDamage)),
                not(grouped(
                    LightConeId::RESOLUTION_SHINES_AS_PEARLS_OF_SWEAT,
                    EventTarget,
                )),
            ]),
            vec![activate(debuff, EventTarget)],
        )])
    })])
}
