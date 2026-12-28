//! 让告别，更美一些。
use crate::light_cones::support::*;

/// @cone 23040
pub(in crate::light_cones) fn advance_after_sprite_exit(
    [_, defense_ignore, duration_turns, action_advance]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    const USED: &str = "cone.23040.used";
    const LEFT: &str = "cone.23040.left";
    let duration_turns = ticks(duration_turns)?;
    let rule = move |register: &mut Register<'_>| {
        define(
            register,
            "bloom",
            None,
            separate(vec![bonus(Attribute::DefenseIgnore, defense_ignore)]),
        )
    };
    let clear = move |register: &mut Register<'_>| -> Steps {
        Ok(vec![put(LEFT, 0.), revoke(rule(register)?)])
    };
    Some(vec![
        watch(E::UnitHpLost, move |register| {
            let mut effects = vec![put(LEFT, f64::from(duration_turns))];
            effects.extend(both(rule(register)?));
            Ok(vec![when(
                all(vec![
                    our_pair(EventTarget),
                    any(vec![
                        Condition::IsTurnOwner { target: SelfUnit },
                        Condition::IsTurnOwner {
                            target: OwnedMemosprite,
                        },
                    ]),
                ]),
                vec![once(
                    LightConeId::MAKE_FAREWELLS_MORE_BEAUTIFUL,
                    LimitScope::NaturalTurn,
                    effects,
                )],
            )])
        }),
        on(E::TurnEnd, move |register| {
            Ok(vec![when(
                compare(value(LEFT), Comparison::Greater, num(0.)),
                vec![add(LEFT, num(-1.)), when(is(LEFT, 0.), clear(register)?)],
            )])
        }),
        sprite_event(E::MemospriteEnter, move |register| {
            Ok(vec![when(
                compare(value(LEFT), Comparison::Greater, num(0.)),
                vec![activate(rule(register)?, EventTarget)],
            )])
        }),
        sprite_event(E::MemospriteExit, move |_| {
            Ok(vec![when(
                is(USED, 0.),
                vec![
                    put(USED, 1.),
                    Effect::Advance {
                        fraction: action_advance,
                        target: SelfUnit,
                    },
                ],
            )])
        }),
        effect(E::BeforeSkillUse, kind(Act::Ultimate), put(USED, 0.)),
        on(E::Death, clear),
    ])
}
