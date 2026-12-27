//! 好戏开演。
use crate::light_cones::support::*;

/// @cone 21041
pub(in crate::light_cones) fn stack_tricks(
    [damage_per_stack, stack_limit, buff_turns, hit_rate_threshold, attack_ratio]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    let buff_turns = ticks(buff_turns)?;
    let layer = watch(E::DebuffApplied, move |register| {
        let id = layers(
            register,
            "layers",
            stack_limit,
            turns(buff_turns),
            vec![constant(P::DamageBonus, damage_per_stack)],
        )?;
        Ok(vec![when(
            all(vec![
                flag(EventFlag::SourceIsSelf),
                not(Condition::EventTargetInTeam),
            ]),
            vec![activate(id, SelfUnit)],
        )])
    });
    Some(vec![
        passive(vec![live(
            Attribute::Attack,
            times(
                field(FieldValue::BaseAttack),
                scaled(
                    test(
                        total(Attribute::EffectHit),
                        Comparison::GreaterEqual,
                        num(hit_rate_threshold),
                    ),
                    attack_ratio,
                ),
            ),
        )]),
        layer,
    ])
}
