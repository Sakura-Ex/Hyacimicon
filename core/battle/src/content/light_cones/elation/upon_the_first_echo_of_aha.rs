//! 当第一声「阿哈」响起。
use crate::light_cones::support::*;

/// @cone 23065
pub(in crate::light_cones) fn reward_single_ally_skill(
    [_, punchlines, duration_turns, defense_ignore]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    let rule = move |register: &mut Register<'_>| {
        mode_status(
            register,
            "pierce",
            unique(LightConeId::UPON_THE_FIRST_ECHO_OF_AHA),
            None,
            vec![
                bonus(Attribute::DefenseIgnore, defense_ignore),
                constant(P::ExcludeFromInheritance, 1.),
            ],
        )
    };
    Some(vec![
        on(E::BeforeSkillUse, move |register| {
            let id = rule(register)?;
            let grant = cooldown(
                register,
                duration_turns,
                vec![points(punchlines), activate(id, TeamAuraRecipients)],
            )?;
            Ok(vec![when(
                all(vec![
                    cast(Act::Skill),
                    single_friend(),
                    not(flag(EventFlag::TargetIsSelf)),
                ]),
                vec![grant],
            )])
        }),
        watch(E::MemospriteEnter, move |register| {
            let id = rule(register)?;
            Ok(vec![when(
                all(vec![Condition::EventTargetInTeam, has(&id, SelfUnit)]),
                vec![activate(id, EventTarget)],
            )])
        }),
    ])
}
