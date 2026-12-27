//! 巡猎光锥。
use crate::light_cones::support::*;

pub mod baptism_of_pure_thought;
pub mod i_venture_forth_to_hunt;
pub mod swordplay;
pub mod the_finale_of_a_lie;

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
