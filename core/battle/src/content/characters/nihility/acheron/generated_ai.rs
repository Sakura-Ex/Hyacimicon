// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1308 8a7d2e077683b575708d84e0a5e6d5352957a1cfd59c4ec0ae671e35e63d9fe1
// front_130802 8a7d2e077683b575708d84e0a5e6d5352957a1cfd59c4ec0ae671e35e63d9fe1
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [5, 5, 0];
pub(super) const SKILL_WEIGHTS: [u8; 3] = [5, 5, 30];
pub(super) const ULT_WEIGHTS: [u8; 3] = [100, 0, 0];
pub(super) const SEGMENT: [u8; 3] = [1, 1, 10];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill, ultimate], true)
}
