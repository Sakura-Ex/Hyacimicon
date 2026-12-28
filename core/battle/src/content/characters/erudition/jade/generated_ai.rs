// 由 battle-ai-codegen 生成。4.8 翡翠，后台=false。
// SHA-256 9e063dbc79df9d80a71dcbc93858aa8b70cb33652867d7f80595744a9368d505

use super::{
    priority, ActionKey, AllyScore, AutoScoreBonus, CharacterSetup, Element, SingleAttackScoring,
    BASIC, SKILL, ULTIMATE,
};
pub(super) const ULT: ActionKey = ULTIMATE;
pub(crate) const RANDOM_BONUS: f64 = 0.09999999;
pub(super) fn collector_score(input: &AllyScore) -> Option<f64> {
    let (weight, carry) = (input.max_skill_tag_weight, input.damage_carry);
    if !(0.0..=6.0).contains(&weight) || !(0.0..=2.0).contains(&carry) {
        return None;
    }
    let term: f64 = {
        let x = (weight).clamp(0.0, 6.0);
        if (0.0..=6.0).contains(&x) {
            10.0 + (600.0 - 10.0) * (x - 0.0) / (6.0 - 0.0)
        } else {
            return None;
        }
    };
    let part: f64 = term;
    let term: f64 = {
        let x = (carry).clamp(0.0, 2.0);
        if (0.0..=0.5).contains(&x) {
            0.01
        } else if (1.0..=2.0).contains(&x) {
            1.0
        } else {
            return None;
        }
    };
    let part: f64 = part * term;
    let score: f64 = part * 1.0;
    Some(score)
}
pub(super) fn adjust(score: f64, own: bool, e6: bool) -> f64 {
    if !own {
        score * 1.1
    } else if e6 {
        0.01
    } else {
        score * 0.0009999999
    }
}
pub(super) fn install(scene: &mut CharacterSetup<'_>, e6: bool) {
    scene
        .auto_precheck(&[SKILL], &[BASIC], true)
        .ally_score_bonus = Some(AutoScoreBonus {
        other: RANDOM_BONUS * 1.1,
        own: if e6 { 0. } else { RANDOM_BONUS * 0.0009999999 },
    });
    scene.register_blast(
        BASIC,
        Element::Quantum,
        [0, 30, 40],
        false,
        SingleAttackScoring::Toughness,
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
}
