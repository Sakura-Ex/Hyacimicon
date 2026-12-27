//! 谎言在风中飘扬。
use crate::light_cones::support::*;

/// @cone 23043
pub(in crate::light_cones) fn reduce_defense_by_speed(
    [_, base_chance, defense_reduction, duration_turns, extra_chance, extra_reduction, speed_threshold]: [f64; 7],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::AttackCompleted, move |register| {
        let bewildered = debuff(
            register,
            "bewildered",
            unique(LightConeId::LIES_DANCE_ON_THE_BREEZE),
            duration_turns,
            Some(base_chance),
            vec![defense_down(defense_reduction)],
        )?;
        let stolen = debuff(
            register,
            "stolen",
            StackMode::ReplaceGroup(group(LightConeId::LIES_DANCE_ON_THE_BREEZE) + 100_000),
            duration_turns,
            Some(extra_chance),
            vec![defense_down(extra_reduction)],
        )?;
        Ok(vec![
            activate(bewildered, AllEnemies),
            when(
                compare(
                    total(Attribute::Speed),
                    Comparison::GreaterEqual,
                    num(speed_threshold),
                ),
                vec![activate(stolen, AllEnemies)],
            ),
        ])
    })])
}
