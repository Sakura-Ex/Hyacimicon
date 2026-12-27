// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1513 ca428dcb6ba11896c4fabcd460ef9594a435bd03b715f1fdde3ded8a024557e0
// front_151302 ca428dcb6ba11896c4fabcd460ef9594a435bd03b715f1fdde3ded8a024557e0
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [60, 0], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
