// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1222 a5d490301f7acacec33858dc2c0afbe6547636c49a084883794225a58b36b0e3
// front_122202 a5d490301f7acacec33858dc2c0afbe6547636c49a084883794225a58b36b0e3
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [0, 50], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
