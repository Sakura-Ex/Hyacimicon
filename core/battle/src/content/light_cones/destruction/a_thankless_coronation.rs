//! 没有回报的加冕。
use crate::light_cones::support::*;

/// @cone 23045
pub(in crate::light_cones) fn crown_ultimate(
    [_,attack_ratio,energy_threshold,attack_duration,energy_refund_ratio,extra_attack_ratio]:[f64;6],
) -> Option<Vec<ConeEffect>> {
    let max_energy = Expression::TargetMaxEnergy { target: SelfUnit };
    let qualified = Some(all(vec![
        cast(Act::Ultimate),
        compare(
            max_energy.clone(),
            Comparison::GreaterEqual,
            num(energy_threshold),
        ),
    ]));
    Some(vec![
        listen(
            E::BeforeSkillUse,
            kind(Act::Ultimate),
            status(
                "attack",
                SelfUnit,
                duration(E::TurnEnd, ticks(attack_duration)?),
                constant(P::AttackAddedRatio, attack_ratio),
            ),
        ),
        listen(
            E::BeforeSkillUse,
            qualified.clone(),
            ConeTask::Immediate(Effect::DynamicEnergy {
                amount: scaled(max_energy, energy_refund_ratio),
                target: SelfUnit,
            }),
        ),
        listen(
            E::BeforeSkillUse,
            qualified,
            status(
                "extra_attack",
                SelfUnit,
                duration(E::TurnEnd, ticks(attack_duration)?),
                constant(P::AttackAddedRatio, extra_attack_ratio),
            ),
        ),
    ])
}
