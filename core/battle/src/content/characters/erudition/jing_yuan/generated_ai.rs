// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1204 842b714faab5b6627c3d49555c7b7efd0cf2bf203f4bb082d73bf386e11cf660
// front_120402 842b714faab5b6627c3d49555c7b7efd0cf2bf203f4bb082d73bf386e11cf660
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const BASIC_PRE: [u8; 3] = [50, 30, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [50, 30], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
