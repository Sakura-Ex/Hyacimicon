// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1408 3cc17fc27f40aaacc06cefeb09e80022d63dfdf8215a0398366da7a52dcfed83
// front_140802 3cc17fc27f40aaacc06cefeb09e80022d63dfdf8215a0398366da7a52dcfed83
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::BlockAllyUltimate;
pub(super) const FORM_WEIGHTS: [u8; 3] = [10, 10, 30];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.prefer_weighted_blast(skill, element, [30, 20, 50]);
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
