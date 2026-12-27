//! 记一位星神的陨落。
use crate::light_cones::support::*;

/// @cone 24000
pub(in crate::light_cones) fn stack_attack_on_hit(
    [attack_per_stack, stack_limit, damage_bonus, buff_turns]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let buff_turns = ticks(buff_turns)?;
    Some(vec![
        listen(
            E::AttackStart,
            None,
            layered(
                ticks(stack_limit)?,
                None,
                vec![constant(P::AttackAddedRatio, attack_per_stack)],
            ),
        ),
        on_break(move |register| {
            let id = define(
                register,
                "break",
                turns(buff_turns),
                vec![constant(P::DamageBonus, damage_bonus)],
            )?;
            Ok(vec![activate(id, SelfUnit)])
        }),
    ])
}
