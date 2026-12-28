// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1410 fdff8252d7916bbff7769d606dc70f2eb87ed69b60d083db1d9313959f81ae9c
// front_141002 84ec1479e3c3b76254fc5eeea691eac9f04e3f29db22e8f2c41d2676bf5041c8
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const FRONT_PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [30, 30, 0];
pub(super) const BASIC_FIXED: u8 = 30;
pub(super) const BY_SP: [f64; 6] = [0.0, 0.0, 20.0, 30.0, 60.0, 6000.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
