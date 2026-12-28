//! 欢迎来到银河城。
use crate::light_cones::support::*;

/// @cone 23057
pub(in crate::light_cones) fn reset_after_basics(
    [_, defense_ignore, punchlines, basic_limit]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    const LOCK: &str = "cone.23057.lock";
    const N: &str = "cone.23057.count";
    Some(vec![
        passive(vec![pierce(HitFilter::Elation, defense_ignore)]),
        on(E::BeforeSkillUse, move |_| {
            Ok(vec![when(
                all(vec![
                    cast(Act::Ultimate),
                    is(LOCK, 0.),
                    any(vec![
                        Condition::Audience {
                            audience: SkillAudience::Caster,
                        },
                        all(vec![single_friend(), flag(EventFlag::TargetIsSelf)]),
                    ]),
                ]),
                vec![put(LOCK, 1.), put(N, 0.), points(punchlines)],
            )])
        }),
        on(E::ActionEnd, move |_| {
            Ok(vec![when(
                all(vec![cast(Act::Basic), is(LOCK, 1.)]),
                at_count(N, num(1.), basic_limit, vec![put(LOCK, 0.)]),
            )])
        }),
    ])
}
