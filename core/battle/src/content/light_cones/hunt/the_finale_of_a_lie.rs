//! 一场谎言的终幕。
use crate::light_cones::support::*;

/// @cone 23056
pub(in crate::light_cones) fn count_follow_ups(
    [_, follow_ups_required, duration_turns, attack_ratio, vulnerability]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    const FIRST: &str = "cone.23056.first";
    let mut aura = Window::team("cone.23056.left", vec![vuln(vulnerability)])
        .personal(vec![constant(P::AttackAddedRatio, attack_ratio)])
        .exclusive(LightConeId::THE_FINALE_OF_A_LIE);
    aura.recipients = Recipients::Opponents;
    let duration_turns = ticks(duration_turns)?;
    let start = aura.begin(duration_turns);
    let refresh = aura.clone();
    Some(aura.bind(vec![
        start,
        effect(E::AttackStart, None, put(FIRST, 1.)),
        on(E::BeforeDamage, move |register| {
            let mut effects = vec![put(FIRST, 0.)];
            effects.extend(at_count(
                "cone.23056.count",
                num(1.),
                follow_ups_required,
                refresh.grant(register, duration_turns)?,
            ));
            Ok(vec![when(
                all(vec![hit(AttackType::Insert), is(FIRST, 1.)]),
                effects,
            )])
        }),
    ]))
}
