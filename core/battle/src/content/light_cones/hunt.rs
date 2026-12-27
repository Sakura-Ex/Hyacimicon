//! 巡猎光锥。
use crate::light_cones::support::*;

pub mod baptism_of_pure_thought;
pub mod i_venture_forth_to_hunt;
pub mod in_the_night;
pub mod return_to_darkness;
pub mod river_flows_in_spring;
pub mod sleep_like_the_dead;
pub mod swordplay;
pub mod the_finale_of_a_lie;
pub mod the_hell_where_ideals_burn;

/// 烦恼着，幸福着。
/// @cone 23016
pub(in crate::light_cones) fn apply_tame(
    [_, follow_up_damage, crit_damage_per_stack, stack_limit]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let stack_limit = ticks(stack_limit)?;
    Some(vec![
        passive(vec![constant(P::InsertDamageBonus, follow_up_damage)]),
        after_targets(Some(Condition::AttackIncludesFollowUp), move |register| {
            let id = negative(
                register,
                "tame",
                StackMode::AddBySource,
                stack_limit,
                None,
                None,
                vec![constant(P::CritDamageTaken, crit_damage_per_stack)],
            )?;
            Ok(vec![activate(id, ContextTarget)])
        }),
    ])
}

/// 驶向第二次生命。
/// @cone 23027
pub(in crate::light_cones) fn convert_break_effect(
    [_, break_threshold, defense_ignore, speed_ratio]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let qualified = test(
        total(Attribute::BreakEffect),
        Comparison::GreaterEqual,
        num(break_threshold),
    );
    Some(vec![passive(vec![
        constant(P::BreakDefenseIgnore, defense_ignore),
        live(
            Attribute::Speed,
            times(scaled(field(FieldValue::BaseSpeed), speed_ratio), qualified),
        ),
    ])])
}
