// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1506 934945144f05344bdebb83815392fdb81b27f8389e495731e4b92b45c9fbdf21
// front_150602 934945144f05344bdebb83815392fdb81b27f8389e495731e4b92b45c9fbdf21
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [50, 50], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
