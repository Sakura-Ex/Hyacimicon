// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1210 6b3638882ca288e4a505211858c53f0333db273047bea653fedbea9412f42c93
// front_121002 6b3638882ca288e4a505211858c53f0333db273047bea653fedbea9412f42c93
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) const SKILL_WEIGHTS: [u8; 3] = [0, 20, 50];
pub(super) const BY_SP: [f64; 5] = [0.0, 15.0, 30.0, 60.0, 150.0];
pub(super) const BASIC_PRE: [u8; 3] = [50, 30, 0];
pub(super) const BASIC_FIXED: u8 = 20;
pub(super) const SKILL_PRE: [u8; 3] = [0, 0, 50];
pub(super) const SKILL_FIXED: u8 = 30;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [50, 30], false);
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
