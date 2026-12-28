//! 在火的远处。
use crate::light_cones::support::*;

/// @cone 21038
pub(in crate::light_cones) fn recover_after_hp_loss(
    [hp_loss_threshold, damage_bonus, healing_ratio, buff_turns, cooldown_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    const LOSS: &str = "cone.21038.loss";
    let cooldown_turns = ticks(cooldown_turns)?;
    let duration_turns = ticks(buff_turns)?;
    let trigger = move |register: &mut Register<'_>, amount_lost: Expression| -> Steps {
        let id = define(
            register,
            "flame",
            turns(duration_turns),
            vec![constant(P::DamageBonus, damage_bonus)],
        )?;
        let restore = Effect::Heal {
            scale: Scale::MaxHp,
            ratio: healing_ratio,
            flat: 0.,
            target: SelfUnit,
        };
        let proc = cooldown(
            register,
            cooldown_turns,
            vec![activate(id, SelfUnit), restore],
        )?;
        Ok(vec![when(
            compare(
                amount_lost,
                Comparison::Greater,
                scaled(Expression::MaxHp, hp_loss_threshold),
            ),
            vec![proc],
        )])
    };
    Some(vec![
        effect(E::BeforeBeingAttacked, None, put(LOSS, 0.)),
        effect(
            E::HpLost,
            Some(all(vec![
                not(flag(EventFlag::HpConsumption)),
                not(hit(AttackType::Dot)),
            ])),
            add(LOSS, event_value(EventValue::HpLoss)),
        ),
        on(E::AfterBeingAttacked, move |register| {
            trigger(register, value(LOSS))
        }),
        on(E::HpConsumed, move |register| {
            trigger(register, event_value(EventValue::HpConsumed))
        }),
    ])
}
