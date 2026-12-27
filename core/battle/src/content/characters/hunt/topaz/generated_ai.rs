// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1112 ef4e0ba3092e2a5609f2bfd326df9f6090828474aca97de56b097b726127be52
// front_111202 ef4e0ba3092e2a5609f2bfd326df9f6090828474aca97de56b097b726127be52
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [40, 30, 0];
pub(super) const BASIC_MARK: u16 = 50;
pub(super) const SKILL_WEIGHTS: [u8; 3] = [10, 50, 0];
pub(super) const SKILL_MARK: u16 = 80;
pub(super) const BASIC_PRE: [u8; 3] = [40, 0, 0];
pub(super) const SKILL_PRE: [u8; 3] = [0, 20, 0];
pub(super) const BASIC_FIXED: u8 = 60;
pub(super) const BY_SP: [f64; 5] = [0.0, 40.0, 80.0, 160.0, 400.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
