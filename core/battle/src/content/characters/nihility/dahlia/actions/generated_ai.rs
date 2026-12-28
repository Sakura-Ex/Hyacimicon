// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1321 277717b70c0c1c7fe0134d64e5e4d0c086bc24b6834a19042f27221d483ac259
// front_132102 277717b70c0c1c7fe0134d64e5e4d0c086bc24b6834a19042f27221d483ac259
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [100, 0, 0];
pub(super) const MIN_SP: u8 = 4;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
