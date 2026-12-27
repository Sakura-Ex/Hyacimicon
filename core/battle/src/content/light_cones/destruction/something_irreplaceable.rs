//! 无可取代的东西。
use crate::light_cones::support::*;

/// @cone 23002
pub(in crate::light_cones) fn recover_on_kill_or_hit(
    [_, healing_ratio, damage_bonus]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    // 状态在取得后的下一次个人回合开始时标记，直到该回合结束才移除。
    const CLEAR: &str = "cone.23002.clear";
    let status = move |register: &mut Register<'_>| {
        define(
            register,
            "irreplaceable",
            None,
            vec![constant(P::DamageBonus, damage_bonus)],
        )
    };
    let apply = move |register: &mut Register<'_>| {
        let id = status(register)?;
        Ok(vec![when(
            missing(&id, SelfUnit),
            vec![
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: healing_ratio,
                    flat: 0.,
                    target: SelfUnit,
                },
                put(CLEAR, 0.),
                activate(id, SelfUnit),
            ],
        )])
    };
    Some(vec![
        on(E::Kill, apply),
        on(E::AfterBeingAttacked, apply),
        on(E::TurnStart, move |register| {
            Ok(vec![when(
                Condition::HasModifier {
                    id: status(register)?,
                    target: SelfUnit,
                },
                vec![put(CLEAR, 1.)],
            )])
        }),
        on(E::TurnEnd, move |register| {
            Ok(vec![when(
                is(CLEAR, 1.),
                vec![remove(&status(register)?, SelfUnit), put(CLEAR, 0.)],
            )])
        }),
    ])
}
