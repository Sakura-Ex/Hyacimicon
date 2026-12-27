// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1409 f9ab22a9a132582622c6a9555360095d7cccb411b4d8a1d4379746afde7fd06a
// front_140902 f9ab22a9a132582622c6a9555360095d7cccb411b4d8a1d4379746afde7fd06a
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Heal;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
