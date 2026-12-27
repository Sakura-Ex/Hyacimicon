//! 毁灭光锥。
use crate::light_cones::support::*;

pub mod a_thankless_coronation;
pub mod dance_at_sunset;
pub mod flame_of_blood_blaze_my_path;
pub mod flames_afar;
pub mod i_am_as_you_behold;
pub mod i_shall_be_my_own_sword;
pub mod no_shifts_on_rainy_days;
pub mod on_the_fall_of_an_aeon;
pub mod something_irreplaceable;

/// 鼹鼠党欢迎你。
/// @cone 21005
pub(in crate::light_cones) fn collect_skill_marks(
    [additional_mark_attack]: [f64; 1],
) -> Option<Vec<ConeEffect>> {
    let amount = additional_mark_attack;
    Some(
        [
            (Act::Basic, "mark_Basic"),
            (Act::Skill, "mark_Skill"),
            (Act::Ultimate, "mark_Ultimate"),
        ]
        .map(|(kind, local)| {
            listen(
                E::AttackCompleted,
                Some(all(vec![cast(kind), Condition::TeamAttackHitEnemy])),
                status(local, SelfUnit, None, constant(P::AttackAddedRatio, amount)),
            )
        })
        .into(),
    )
}

/// 梦应归于何处。
/// @cone 23025
pub(in crate::light_cones) fn slow_broken_targets(
    [_, break_vulnerability, speed_reduction, duration_turns]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![on(E::BeforeDamage, move |register| {
        let id = debuff(
            register,
            "routed",
            unique(LightConeId::WHEREABOUTS_SHOULD_DREAMS_REST),
            duration_turns,
            None,
            vec![
                constant(P::BreakVulnerabilityFromSource, break_vulnerability),
                constant(P::SpeedAddedRatio, -speed_reduction),
            ],
        )?;
        Ok(vec![when(
            all(vec![hostile(), flag(EventFlag::BreakDamage)]),
            vec![activate(id, EventTarget)],
        )])
    })])
}

/// 黎明恰如此燃烧。
/// @cone 23044
pub(in crate::light_cones) fn grant_sunlight(
    [_, defense_ignore, damage_bonus]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        passive(vec![bonus(Attribute::DefenseIgnore, defense_ignore)]),
        listen(
            E::ActionEnd,
            kind(Act::Ultimate),
            status(
                "sun",
                SelfUnit,
                duration(E::TurnStart, 1),
                constant(P::DamageBonus, damage_bonus),
            ),
        ),
    ])
}
