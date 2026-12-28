// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1512 a6fca150951a935a89636dbf7e612dddc2f9f386d10a63bc63d45774bfccf279
// front_151202 3e02f5c26bb73945a2431f17badb47f7f2717aec0f8e66d948ac533c12fcb8f2
// back_151202 dae35576a7b36803e251ce9b10ca529642e78e10060d4bdcb4b3832d4130963a
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::AddSp;
pub(super) const BONUS: f64 = 199.8;
pub(super) const LOCK_RATE: f64 = 0.00010000006;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [30, 30, 0];
pub(super) const BASIC_FIXED: u8 = 30;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
