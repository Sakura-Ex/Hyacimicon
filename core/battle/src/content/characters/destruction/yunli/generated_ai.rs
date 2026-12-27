// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1221 c066b64d39e0e6b5be038d8c9bdd0a8120dba9e45555a60f4d1415e65194c25f
// front_122102 c066b64d39e0e6b5be038d8c9bdd0a8120dba9e45555a60f4d1415e65194c25f
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const BY_SP: [f64; 5] = [0.0, 10.0, 20.0, 40.0, 100.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.prefer_weighted_blast(skill, element, [0, 40, 70]);
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
