// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1505 8c2fa4e2509135a7e03e9632d5800004e24e080ea791466bad82fe54439b12b5
// front_150502 8c2fa4e2509135a7e03e9632d5800004e24e080ea791466bad82fe54439b12b5
// back_150502 650c817f5ff91a886768a7c50202026f32b82a3790113bb14494575d38e63e63
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const BACK_PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [30, 30, 0];
pub(super) const BASIC_FIXED: u8 = 30;
pub(super) const SKILL_WEIGHTS: [u8; 3] = [0, 50, 7];
pub(super) const STRENGTH: u8 = 200;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
