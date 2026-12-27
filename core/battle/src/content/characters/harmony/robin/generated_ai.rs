// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1309 e419402f29d25723ceb999b202d6acb1ce6dad85fa93daa0593e2793a36f8523
// front_130902 e419402f29d25723ceb999b202d6acb1ce6dad85fa93daa0593e2793a36f8523
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [30, 30, 0];
pub(super) const BASIC_FIXED: u8 = 30;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
