//! 纯粹思维的洗礼。
use crate::light_cones::support::*;

/// @cone 23020
pub(in crate::light_cones) fn start_debate(
    [_, crit_per_debuff, debuff_limit, damage_bonus, defense_ignore, duration_turns]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        passive(vec![hit_change(
            HitFilter::Any,
            HitCondition::Debuffs(u8::try_from(ticks(debuff_limit)?).ok()?),
            HitStat::CritDamage,
            crit_per_debuff,
        )]),
        timed(
            E::AttackStart,
            kind(Act::Ultimate),
            "disputation",
            SelfUnit,
            ticks(duration_turns)?,
            vec![
                constant(P::DamageBonus, damage_bonus),
                pierce(HitFilter::Insert, defense_ignore),
            ],
        ),
    ])
}
