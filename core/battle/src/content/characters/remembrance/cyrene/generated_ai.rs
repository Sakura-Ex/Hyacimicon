// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1415 d8a260f0abcdfb47da321384040fe38c4061527e6b65c1cdd530f8e1ba9eeb85
// front_141502 d8a260f0abcdfb47da321384040fe38c4061527e6b65c1cdd530f8e1ba9eeb85
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::ChargeOthers;
pub(super) const BASIC_PRE: [u8; 3] = [70, 0, 0];
pub(super) const TEAM_POINTS: [u16; 5] = [90, 95, 100, 110, 140];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    enhanced: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [70, 0], false);
    scene.prefer_common_attack(enhanced, element, [20, 40], false);
    scene.auto_precheck(&[skill], &[basic, enhanced], false)
}
