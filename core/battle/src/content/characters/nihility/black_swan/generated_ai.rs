// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1307 0fa54e9f38b8788df5d7adc1f056af9266f4975756c775ab6a3509accc2c7431
// enhanced_1307 9f2b45645e128c4f4e60989f5a8d4fdb72e88e2291ffb4900b36c3dec9c3aa9d
// back_130702 3ad80dde4d2727071296f5d5dc45875c4f5c2bf999a7465a3df85bd0f8c392d8
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const MIN_SP: u8 = 2;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [10, 15, 0];
pub(super) const SKILL_WEIGHTS: [u8; 3] = [10, 15, 15];
pub(super) const BASIC_FIXED: u8 = 15;
pub(super) const DOT_BONUS: u16 = 15;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
