// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1205 a60979b7b1874bd11e6830784499878c31299d95fa403813ad010b7644ec0df3
// enhanced_1205 a60979b7b1874bd11e6830784499878c31299d95fa403813ad010b7644ec0df3
// front_120502 a60979b7b1874bd11e6830784499878c31299d95fa403813ad010b7644ec0df3
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const ENHANCED_WEIGHTS: [u8; 3] = [10, 20, 70];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.prefer_weighted_blast(ultimate, element, [10, 20, 70]);
    scene.auto_precheck(&[skill], &[basic, ultimate], true)
}
