// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1404 f8a2c7886ff1d54869a218b0486bf6e53de3a00c0a4efe21fc2f345f82102e7e
// front_140402 f8a2c7886ff1d54869a218b0486bf6e53de3a00c0a4efe21fc2f345f82102e7e
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [50, 15, 5];
pub(super) const SKILL_WEIGHTS: [u8; 3] = [0, 60, 10];
pub(super) const ULT_WEIGHTS: [u8; 3] = [10, 20, 10];
pub(super) const ENHANCED_WEIGHTS: [u8; 3] = [0, 20, 10];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill, ultimate], true)
}
