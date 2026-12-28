// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1313 68344d757e9ec6d6a605aafa5a674d2150ead141cc6446bc4ae4a2f87b458a91
// front_131302 a21265dd413df38865fd2d3ad6cd8cf8bd8d6b0abd311c7370aae0ffbc09291b
// back_131302 2bcd47f39c1f2fdfe43c862113819ba420887d1d472a513f6b2b9804e3b0c5eb
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::AddSp;
pub(super) const OTHER: f64 = 0.1;
pub(super) const BONUS: f64 = 99.9;
pub(super) const BLESSED_SCORE: f64 = 5000.0;
pub(crate) const ADVANCED_RATE: f64 = 1.0000076e-5;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [0, 30, 0];
pub(super) const BASIC_FIXED: u8 = 30;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
