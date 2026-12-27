//! 爱如此刻永恒。
use crate::light_cones::support::*;

/// @cone 23052
pub(in crate::light_cones) fn combine_sprite_bonuses(
    [_, crit_damage, vulnerability, combined_bonus]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    const VERSE: &str = "cone.23052.verse";
    const BLANK: &str = "cone.23052.blank";
    // 先设置当前的诗行或空白，再同时刷新两个光环。加成始终按原数值计算。
    let combined = move |base: f64, key: &'static str| {
        sum(num(base), scaled(value(key), base * combined_bonus))
    };
    let verse = move |register: &mut Register<'_>| {
        define(
            register,
            "verse",
            None,
            separate(vec![change(
                P::Bonus(Attribute::CritDamage),
                combined(crit_damage, BLANK),
            )]),
        )
    };
    let blank = move |register: &mut Register<'_>| {
        define(
            register,
            "blank",
            None,
            vec![change(P::Vulnerability, combined(vulnerability, VERSE))],
        )
    };
    let clear = move |register: &mut Register<'_>| -> Steps {
        Ok(vec![
            put(VERSE, 0.),
            put(BLANK, 0.),
            revoke(verse(register)?),
            revoke(blank(register)?),
        ])
    };
    Some(vec![
        sprite_event(E::BeforeSkillUse, move |register| {
            let single = any(vec![
                single_friend(),
                Condition::Audience {
                    audience: SkillAudience::Caster,
                },
            ]);
            Ok(vec![when(
                cast(Act::Skill),
                vec![
                    when(single, vec![put(BLANK, 1.)]),
                    when(
                        Condition::Audience {
                            audience: SkillAudience::Opponent,
                        },
                        vec![put(VERSE, 1.)],
                    ),
                    when(
                        is(VERSE, 1.),
                        vec![activate(verse(register)?, TeamAuraRecipients)],
                    ),
                    when(
                        is(BLANK, 1.),
                        vec![activate(blank(register)?, EnemyAuraRecipients)],
                    ),
                ],
            )])
        }),
        watch(E::MemospriteEnter, move |register| {
            Ok(vec![when(
                all(vec![Condition::EventTargetInTeam, is(VERSE, 1.)]),
                vec![activate(verse(register)?, EventTarget)],
            )])
        }),
        watch(E::EnemyEntered, move |register| {
            Ok(vec![when(
                all(vec![hostile(), is(BLANK, 1.)]),
                vec![activate(blank(register)?, EventTarget)],
            )])
        }),
        sprite_event(E::MemospriteExit, clear),
        on(E::Death, clear),
    ])
}
