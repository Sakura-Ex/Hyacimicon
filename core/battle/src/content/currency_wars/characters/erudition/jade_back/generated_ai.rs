// 由 battle-ai-codegen 生成。4.8 翡翠，后台=true。
// SHA-256 0d9766e78f17edbbc444dee3cabb6564485e7afb3e6bd7ca93b9a7662e8184d2

use super::jade;
use crate::{content::prelude::*, elements::Element};
pub(super) fn install(scene: &mut CharacterSetup<'_>) {
    scene.set_automatic();
    scene
        .auto_precheck(&[], &[jade::BASIC], true)
        .ally_score_bonus = Some(AutoScoreBonus {
        other: jade::generated_ai::RANDOM_BONUS,
        own: 0.,
    });
    scene.register_blast(
        jade::BASIC,
        Element::Quantum,
        [0, 30, 40],
        true,
        SingleAttackScoring::Toughness,
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
}
