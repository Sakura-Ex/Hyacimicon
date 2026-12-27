//! 在世界尽头相会吧！。
use crate::light_cones::support::*;

/// @cone 22009
pub(in crate::light_cones) fn count_elation_allies(
    [crit_per_ally, aha_bonus]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    Some(vec![on(E::BattleStart, move |register| {
        let steady = define(
            register,
            "path",
            None,
            vec![change(
                P::Bonus(Attribute::CritDamage),
                scaled(elation_count(), crit_per_ally),
            )],
        )?;
        let special = define(
            register,
            "aha",
            None,
            vec![bonus(Attribute::CritDamage, aha_bonus)],
        )?;
        Ok(vec![
            activate(steady, SelfUnit),
            team(vec![when(
                all(vec![
                    Condition::IsCharacter {
                        target: ContextTarget,
                    },
                    Condition::CharacterIs {
                        target: ContextTarget,
                        character: 1511,
                    },
                ]),
                vec![activate(special, SelfUnit)],
            )]),
        ])
    })])
}
