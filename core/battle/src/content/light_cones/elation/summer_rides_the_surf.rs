//! 向浪花掷下盛夏。
use crate::light_cones::support::*;

/// @cone 23064
pub(in crate::light_cones) fn track_elation_skill(
    [_, speed_ratio, elation_bonus, cast_limit]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    const LAST: &str = "cone.23064.slot";
    Some(vec![
        on(E::WaveStart, move |_| Ok(vec![sp(1.)])),
        on(E::BeforeSkillUse, move |register| {
            let id = define(
                register,
                "wind",
                None,
                vec![constant(P::SpeedAddedRatio, speed_ratio)],
            )?;
            let more = define(
                register,
                "trend",
                None,
                vec![bonus(Attribute::Elation, elation_bonus)],
            )?;
            let slot = field(FieldValue::ActionIdentity);
            Ok(vec![when(
                cast(Act::Elation),
                vec![
                    activate(id, SelfUnit),
                    when(
                        all(vec![
                            not(is(LAST, 0.)),
                            compare(value(LAST), Comparison::NotEqual, slot.clone()),
                        ]),
                        vec![activate(more, SelfUnit)],
                    ),
                    save(LAST, slot),
                ],
            )])
        }),
        on(E::ActionEnd, move |_| {
            Ok(vec![when(
                cast(Act::Elation),
                at_count("cone.23064.count", num(1.), cast_limit, vec![sp(1.)]),
            )])
        }),
    ])
}
