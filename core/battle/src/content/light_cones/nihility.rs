//! 虚无光锥。
use crate::light_cones::support::*;

pub mod incessant_rain;
pub mod never_forget_her_flame;
pub mod patience_is_all_you_need;
pub mod reforged_in_hellfire;
pub mod reforged_remembrance;
pub mod those_many_springs;
pub mod why_does_the_ocean_sing;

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
