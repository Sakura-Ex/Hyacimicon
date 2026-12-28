// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1317 Skill01-03 91d31bbdb25fdcc739bca8759717bc561c4cabfe7fd62116a3b5676361bc49a0
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [0, 50, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
