//! 唯有香如故。
use crate::light_cones::support::*;

/// @cone 23032
pub(in crate::light_cones) fn apply_woefree(
    [_, base_vulnerability, break_threshold, extra_vulnerability, duration_turns]: [f64; 5],
) -> Option<Vec<ConeEffect>> {
    let duration_turns = ticks(duration_turns)?;
    Some(vec![after_targets(kind(Act::Ultimate), move |register| {
        let qualified = test(
            total(Attribute::BreakEffect),
            Comparison::GreaterEqual,
            num(break_threshold),
        );
        let id = debuff(
            register,
            "forget",
            StackMode::ReplaceBySource,
            duration_turns,
            None,
            vec![change(
                P::Vulnerability,
                sum(
                    num(base_vulnerability),
                    scaled(qualified, extra_vulnerability),
                ),
            )],
        )?;
        Ok(vec![activate(id, ContextTarget)])
    })])
}
