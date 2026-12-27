//! 虚无光锥。
use crate::light_cones::support::*;

pub mod hidden_shadow;
pub mod incessant_rain;
pub mod its_showtime;
pub mod lies_dance_on_the_breeze;
pub mod never_forget_her_flame;
pub mod patience_is_all_you_need;
pub mod reforged_in_hellfire;
pub mod reforged_remembrance;
pub mod resolution_shines_as_pearls_of_sweat;
pub mod those_many_springs;
pub mod why_does_the_ocean_sing;

/// 后会有期。
/// @cone 21029
pub(in crate::light_cones) fn strike_random_target(
    [additional_damage_ratio]: [f64; 1],
) -> Option<Vec<ConeEffect>> {
    Some(vec![effect(
        E::AttackCompleted,
        Some(basic_skill()),
        random_hit(vec![extra(
            SelfUnit,
            additional_damage_ratio,
            num(0.),
            ContextTarget,
        )]),
    )])
}

/// 行于流逝的岸。
/// @cone 23024
pub(in crate::light_cones) fn apply_mirage(
    [_, mirage_damage, ultimate_damage]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    let cond = Expression::Hit {
        field: HitValue::MarkedByAttacker(group(LightConeId::ALONG_THE_PASSING_SHORE)),
    };
    Some(vec![
        passive(vec![
            hit_change(HitFilter::Any, cond.clone(), HitStat::Damage, mirage_damage),
            hit_change(ULTIMATE, cond, HitStat::Damage, ultimate_damage),
        ]),
        on(E::BeforeAttackHit, move |register| {
            let id = debuff(
                register,
                "mirage",
                unique(LightConeId::ALONG_THE_PASSING_SHORE),
                1,
                None,
                vec![],
            )?;
            Ok(vec![activate(id, EventTarget)])
        }),
    ])
}

/// 长路终有归途。
/// @cone 23035
pub(in crate::light_cones) fn apply_charring(
    [_, base_chance, break_vulnerability, duration_turns, stack_limit]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let lifetime = turns(ticks(duration_turns)?);
    let stack_limit = ticks(stack_limit)?;
    Some(vec![watch(E::BeforeBreak, move |register| {
        let id = negative(
            register,
            "burn",
            StackMode::AddBySource,
            stack_limit,
            lifetime,
            Some(base_chance),
            vec![constant(P::BreakVulnerability, break_vulnerability)],
        )?;
        Ok(vec![when(hostile(), vec![activate(id, EventTarget)])])
    })])
}

/// 孤独的疗愈。
/// @cone 24003
pub(in crate::light_cones) fn reward_defeated_dot_targets(
    [_, dot_bonus, duration_turns, restored_energy]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        timed(
            E::BeforeSkillUse,
            kind(Act::Ultimate),
            "dot",
            SelfUnit,
            ticks(duration_turns)?,
            vec![constant(P::DotDamageBonus, dot_bonus)],
        ),
        watch(E::EnemyDefeated, move |_| {
            Ok(vec![when(
                own_dot(EventTarget),
                vec![energy(restored_energy)],
            )])
        }),
    ])
}
