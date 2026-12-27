// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1407 8b6e1631b7f0bd41ea71c3e8be5b5d4f05539dd3361bf8a0bdeaac3d9d98674d
// front_140702 8b6e1631b7f0bd41ea71c3e8be5b5d4f05539dd3361bf8a0bdeaac3d9d98674d
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const SKILL_WEIGHTS: [u8; 3] = [10, 20, 70];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    enhanced: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_precheck(&[skill, enhanced], &[basic, skill, enhanced], true)
}
