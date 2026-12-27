//! 春水初生。
use crate::light_cones::support::*;

/// @cone 21024
pub(in crate::light_cones) fn restore_bonus_after_damage(
    [speed_bonus, damage_bonus]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    let status = move |register: &mut Register<'_>| {
        define(
            register,
            "spring",
            None,
            vec![
                constant(P::SpeedAddedRatio, speed_bonus),
                constant(P::DamageBonus, damage_bonus),
            ],
        )
    };
    Some(vec![
        ConeEffect {
            priority: -80,
            ..on(E::BattleStart, move |register| {
                Ok(vec![activate(status(register)?, SelfUnit)])
            })
        },
        on(E::HpLost, move |register| {
            Ok(vec![when(
                not(flag(EventFlag::HpConsumption)),
                vec![remove(&status(register)?, SelfUnit)],
            )])
        }),
        on(E::TurnEnd, move |register| {
            let id = status(register)?;
            Ok(vec![when(
                missing(&id, SelfUnit),
                vec![activate(id, SelfUnit)],
            )])
        }),
    ])
}
