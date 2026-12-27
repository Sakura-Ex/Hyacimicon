//! 游戏尘寰。
use crate::light_cones::support::*;

/// @cone 23021
pub(in crate::light_cones) fn grant_mask(
    [_, crit_damage, duration_turns, points_required, crit_rate, opening_turns]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    let mut window = Window::team(
        "cone.23021.left",
        vec![
            bonus(Attribute::CritRate, crit_rate),
            bonus(Attribute::CritDamage, crit_damage),
        ],
    );
    window.recipients = Recipients::Others;
    let duration_turns = ticks(duration_turns)?;
    let start = window.begin(ticks(opening_turns)?);
    let refresh = window.clone();
    Some(window.bind(vec![
        start,
        on(E::SkillPointsRestored, move |register| {
            Ok(at_count(
                "cone.23021.flames",
                event_value(EventValue::ResourceAmount),
                points_required,
                refresh.grant(register, duration_turns)?,
            ))
        }),
    ]))
}
