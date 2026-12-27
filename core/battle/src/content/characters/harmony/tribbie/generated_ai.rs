// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1403 e29580486ce18560be68da0de9f12a139a1539805adc482c158e266ebd4cba8d
// front_140302 4d934a1c9bc6facb7bfa4d1b55846c88139429a6cd6bfe490f2208cdd9a0fc95
use crate::content::prelude::*;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [0, 30, 40];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
