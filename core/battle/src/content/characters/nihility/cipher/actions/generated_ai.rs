// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1406 f96d76302a1d3359a0a9093ccb5613824575afd62e7dba6979329eab4e7b177a
// back_140602 5a8b8f4eb7628c8fd0f71e25d52f5236d55b2c3041e1713307994d3d0c635eeb
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const ULT_WEIGHTS: [u8; 3] = [50, 0, 0];
pub(super) const ULT_MARK: u16 = 4;
pub(super) const BACK_ULT: [u8; 3] = [20, 80, 0];
pub(super) const BASIC_WEIGHTS: [u8; 3] = [40, 30, 0];
pub(super) const BASIC_MARK: u16 = 50;
pub(super) const SKILL_WEIGHTS: [u8; 3] = [10, 50, 0];
pub(super) const SKILL_MARK: u16 = 80;
pub(super) const BASIC_PRE: [u8; 3] = [35, 0, 0];
pub(super) const BY_SP: [f64; 5] = [-85.0, -75.0, -65.0, -45.0, 15.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
