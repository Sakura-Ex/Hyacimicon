//! 存护光锥。
use crate::light_cones::support::*;

pub mod inherently_unjust_destiny;
pub mod she_already_shut_her_eyes;
pub mod texture_of_memories;
pub mod this_is_me;
pub mod though_worlds_apart;
pub mod trend_of_the_universal_market;

/// 织造命运之线。
/// @cone 21039
pub(in crate::light_cones) fn convert_defense_to_damage(
    [_, defense_step, damage_per_step, damage_cap]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    Some(vec![passive(vec![live(
        Attribute::DamageBonus,
        cap(
            scaled(
                steps(total(Attribute::Defense), defense_step),
                damage_per_step,
            ),
            damage_cap,
        ),
    )])])
}

/// 两个人的演唱会。
/// @cone 21043
pub(in crate::light_cones) fn reward_shielded_allies(
    [_, damage_per_shielded_ally]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    Some(vec![passive(vec![live(
        Attribute::DamageBonus,
        scaled(
            field(FieldValue::ShieldedCharacters),
            damage_per_shielded_ally,
        ),
    )])])
}

/// 愿旅途永远坦然。
/// @cone 21053
pub(in crate::light_cones) fn empower_shielded_allies(
    [shield_bonus, damage_bonus]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    let mut list = aura(vec![held(
        Attribute::DamageBonus,
        scaled(shielded(), damage_bonus),
    )]);
    list.push(passive(vec![bonus(Attribute::ShieldBonus, shield_bonus)]));
    Some(list)
}

/// 制胜的瞬间。
/// @cone 23005
pub(in crate::light_cones) fn raise_defense_when_hit(
    [taunt_ratio, _, defense_ratio, _]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    Some(vec![
        passive(vec![constant(P::TauntRatio, taunt_ratio)]),
        listen(
            E::AfterBeingAttacked,
            None,
            status(
                "defense",
                SelfUnit,
                turns(1),
                constant(P::DefenseAddedRatio, defense_ratio),
            ),
        ),
    ])
}
