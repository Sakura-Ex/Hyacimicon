// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1203 c71b5bd2b04cafc2b36abb8c70d4d452a35216d9d3ddc40c20af561fed4f0f37
// front_120302 c71b5bd2b04cafc2b36abb8c70d4d452a35216d9d3ddc40c20af561fed4f0f37
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
