//! 飞向粉色的明天。
use crate::light_cones::support::*;

fn remembrance_trailblazer() -> Condition {
    any([8007, 8008]
        .map(|character| Condition::CharacterIs {
            target: SelfUnit,
            character,
        })
        .to_vec())
}

/// @cone 22006
pub(in crate::light_cones) fn empower_trailblazer(
    [_, team_damage, enhanced_basic_damage]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    let mut result = aura(vec![constant(P::DamageBonus, team_damage)]);
    for listener in &mut result {
        if listener.event != E::Death {
            listener.condition = Some(remembrance_trailblazer())
        }
    }
    result.push(on(E::BeforeSkillUse, move |register| {
        let id = define(
            register,
            "tomorrow",
            Some(Lifetime {
                event: E::ActionEnd,
                unit: TickUnit::Source,
                ticks: 1,
            }),
            separate(vec![constant(P::DamageBonus, enhanced_basic_damage)]),
        )?;
        Ok(vec![when(
            all(vec![remembrance_trailblazer(), Condition::EnhancedBasic]),
            both(id),
        )])
    }));
    Some(result)
}
