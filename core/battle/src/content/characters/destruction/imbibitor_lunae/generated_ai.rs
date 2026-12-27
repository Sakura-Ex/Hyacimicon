// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1213 b8a313236229ff2886aa07c8ae41ba3133bce429e943cb6b83ec43a48310ffde
// front_121302 45cb9c91b2f867d6251236f29ef2ab981a586867de43291d00e11213ac622c14
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const BASIC_WEIGHTS: [[u8; 3]; 3] = [[20, 40, 0], [20, 40, 0], [5, 5, 70]];
// 终结技的单攻组自带十倍倍率，与邻位项同权。
pub(super) const ULTIMATE_WEIGHTS: [u8; 3] = [50, 0, 50];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    skill: ActionKey,
    ultimate: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[ultimate], true)
}
