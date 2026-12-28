// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1502 586705b415dee9886bc1d74431c24d1cd3244b73f3e4446bf0d9dec8ac096192
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::InsertAndBuff;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [0, 1, 10];
pub(super) const STRENGTH: u8 = 10;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic], true)
}
