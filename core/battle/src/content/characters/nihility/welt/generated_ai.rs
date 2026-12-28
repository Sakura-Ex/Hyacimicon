// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1004 e93e5b5357f3ef6631bd3cfc376d5e9ab7a547600a0969a07e9aa52652b3aecb
// enhanced_1004 e93e5b5357f3ef6631bd3cfc376d5e9ab7a547600a0969a07e9aa52652b3aecb
// front_100402 e93e5b5357f3ef6631bd3cfc376d5e9ab7a547600a0969a07e9aa52652b3aecb
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const SKILL_WEIGHTS: [u8; 3] = [20, 30, 0];
pub(super) const BY_SP: [f64; 5] = [0.0, 10.0, 20.0, 40.0, 100.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
