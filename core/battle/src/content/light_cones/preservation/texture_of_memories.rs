//! 记忆的质料。
use crate::light_cones::support::*;

fn shield_missing() -> Condition {
    compare(
        hp(SelfUnit, TargetHealthField::Shield),
        Comparison::Equal,
        num(0.),
    )
}

/// @cone 24002
pub(in crate::light_cones) fn shield_when_attacked(
    [_, shield_ratio, shield_turns, cooldown_turns, damage_reduction]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = u16::try_from(ticks(shield_turns)?).ok()?;
    let cooldown_turns = ticks(cooldown_turns)?;
    Some(vec![
        passive(vec![live(
            Attribute::DamageReduction,
            scaled(shielded(), damage_reduction),
        )]),
        on(E::AfterBeingAttacked, move |register| {
            let shield = Effect::LayeredShield {
                key: group(LightConeId::TEXTURE_OF_MEMORIES),
                mode: ShieldMode::Replace,
                amount: scaled(Expression::MaxHp, shield_ratio),
                max_total: num(f64::MAX),
                duration_turns,
                target: SelfUnit,
            };
            Ok(vec![when(
                shield_missing(),
                vec![cooldown(register, cooldown_turns, vec![shield])?],
            )])
        }),
    ])
}
