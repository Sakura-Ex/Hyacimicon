//! 回到大地的飞行。
use crate::light_cones::support::*;

fn targeted() -> Condition {
    all(vec![skill_or_ultimate(), single_character()])
}

/// @cone 23034
pub(in crate::light_cones) fn reward_single_target_casts(
    [restored_energy, damage_per_stack, stack_limit, duration_turns, casts_required]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::ActionEnd, move |register| {
        let id = layers(
            register,
            "hymn",
            stack_limit,
            turns(duration_turns),
            vec![constant(P::DamageBonus, damage_per_stack)],
        )?;
        let mut effects = vec![
            activate(id.clone(), EventTarget),
            when(
                Condition::CharacterIs {
                    target: SelfUnit,
                    character: 1313,
                },
                vec![activate(id, AbilityTargetMemosprite)],
            ),
            energy(restored_energy),
        ];
        effects.extend(at_count(
            "cone.23034.times",
            num(1.),
            casts_required,
            vec![sp(1.)],
        ));
        Ok(vec![when(targeted(), effects)])
    })])
}
