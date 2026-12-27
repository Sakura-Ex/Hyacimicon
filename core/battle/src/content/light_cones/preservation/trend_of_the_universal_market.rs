//! 宇宙市场趋势。
use crate::light_cones::support::*;

/// @cone 21016
pub(in crate::light_cones) fn burn_attacker(
    [_, burn_chance, defense_ratio, duration_turns]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let life = duration(E::NormalTurnStartEnd, ticks(duration_turns)?);
    Some(vec![on(E::AfterBeingAttacked, move |register| {
        let id = negative(
            register,
            "burn",
            StackMode::ReplaceBySource,
            1,
            life,
            Some(burn_chance),
            vec![PropertyChange {
                property: P::FormulaDot(Element::Fire),
                value: scaled(total(Attribute::Defense), defense_ratio),
            }],
        )?;
        Ok(vec![when(
            Condition::EventSourceIsEnemy,
            vec![activate(id, EventSource)],
        )])
    })])
}
