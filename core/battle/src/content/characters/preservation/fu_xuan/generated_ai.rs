// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1208 db358f30ed9c4ccc00fcc6c271110fe5ed57cbdba3edc9fe602bdfdc6b3ac008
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
