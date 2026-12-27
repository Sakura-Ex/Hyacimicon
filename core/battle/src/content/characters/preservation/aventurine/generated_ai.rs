// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1304 4f827238f640e57027aac2a1c3ed2971d47089f417ee66e9cd0fea4a43d30eef
// front_130402 4f827238f640e57027aac2a1c3ed2971d47089f417ee66e9cd0fea4a43d30eef
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const ULT_WEIGHTS: [u8; 3] = [20, 80, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [50, 30], false);
    scene.auto_precheck(&[skill], &[basic, ultimate], true)
}
