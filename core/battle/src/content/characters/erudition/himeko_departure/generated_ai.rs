// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1510 addab744fb7865a00912f317d6d0f95c631361bc7811ab176b3ac73e834a26a6
// front_151002 addab744fb7865a00912f317d6d0f95c631361bc7811ab176b3ac73e834a26a6
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
