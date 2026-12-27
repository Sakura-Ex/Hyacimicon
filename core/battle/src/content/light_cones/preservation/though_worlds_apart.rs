//! 纵然山河万程。
use crate::light_cones::support::*;

/// @cone 23051
pub(in crate::light_cones) fn heal_and_guard_allies(
    [_, damage_bonus, extra_damage, buff_turns, team_healing, extra_healing]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    let buff_turns = ticks(buff_turns)?;
    Some(vec![on(E::BeforeSkillUse, move |register| {
        let id = define(
            register,
            "guard",
            turns(buff_turns),
            vec![constant(P::DamageBonus, damage_bonus)],
        )?;
        let more = define(
            register,
            "summoner",
            turns(buff_turns),
            vec![constant(P::DamageBonus, extra_damage)],
        )?;
        Ok(vec![when(
            cast(Act::Ultimate),
            vec![
                team(vec![
                    activate(id, ContextTarget),
                    when(
                        Condition::HasSummon {
                            target: ContextTarget,
                        },
                        vec![activate(more, ContextTarget)],
                    ),
                ]),
                Effect::Heal {
                    scale: Scale::Attack,
                    ratio: team_healing,
                    flat: 0.,
                    target: AllAllies,
                },
                Effect::WithTargets {
                    selection: TargetSelection {
                        order: TargetOrder::LowestHp,
                        count: Some(1),
                        ..TargetSelection::new(TargetSide::Friendly)
                    },
                    effects: vec![Effect::Heal {
                        scale: Scale::Attack,
                        ratio: extra_healing,
                        flat: 0.,
                        target: ContextTarget,
                    }],
                },
            ],
        )])
    })])
}
