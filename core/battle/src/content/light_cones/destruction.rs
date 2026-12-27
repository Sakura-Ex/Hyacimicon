//! 毁灭光锥。
use crate::light_cones::support::*;

pub mod flame_of_blood_blaze_my_path;
pub mod flames_afar;
pub mod i_am_as_you_behold;
pub mod i_shall_be_my_own_sword;
pub mod no_shifts_on_rainy_days;
pub mod on_the_fall_of_an_aeon;

/// 鼹鼠党欢迎你。
/// @cone 21005
pub(in crate::light_cones) fn collect_skill_marks(
    [additional_mark_attack]: [f64; 1],
) -> Option<Vec<ConeEffect>> {
    let amount = additional_mark_attack;
    Some(
        [
            (Act::Basic, "mark_Basic"),
            (Act::Skill, "mark_Skill"),
            (Act::Ultimate, "mark_Ultimate"),
        ]
        .map(|(kind, local)| {
            listen(
                E::AttackCompleted,
                Some(all(vec![cast(kind), Condition::TeamAttackHitEnemy])),
                status(local, SelfUnit, None, constant(P::AttackAddedRatio, amount)),
            )
        })
        .into(),
    )
}
