//! 夜色流光溢彩。
use crate::light_cones::support::*;

/// @cone 23026
pub(in crate::light_cones) fn consume_cantillation(
    [regeneration_per_stack, stack_limit, team_damage, attack_ratio, duration_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    let duration_turns = ticks(duration_turns)?;
    let group = Window::team(
        "cone.23026.left",
        vec![constant(P::DamageBonus, team_damage)],
    )
    .personal(vec![constant(P::AttackAddedRatio, attack_ratio)]);
    let refresh = group.clone();
    let song = move |register: &mut Register<'_>| {
        layers(
            register,
            "song",
            stack_limit,
            None,
            vec![bonus(Attribute::EnergyRegenRate, regeneration_per_stack)],
        )
    };
    Some(group.bind(vec![
        watch(E::AttackStart, move |register| {
            Ok(vec![when(
                all(vec![
                    Condition::EventSourceInTeam,
                    Condition::IsCharacter {
                        target: EventSource,
                    },
                ]),
                vec![activate(song(register)?, SelfUnit)],
            )])
        }),
        on(E::BeforeSkillUse, move |register| {
            let mut effects = vec![remove(&song(register)?, SelfUnit)];
            effects.extend(refresh.grant(register, duration_turns)?);
            Ok(vec![when(cast(Act::Ultimate), effects)])
        }),
    ]))
}
