// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_8009 e2915ff8432669862d9f44423a7eeef1c6bda0e0d389fb2c1b7d32167a64cefd
// front_800902 519a7f2841de647156962b40dd3bb837ffc9b150ddc05d5056ad6f54e7d647f3
// base_8010 e2915ff8432669862d9f44423a7eeef1c6bda0e0d389fb2c1b7d32167a64cefd
// back_800902 18c61f03ecdccda1e93541994890037643b2cd4e5ad01cd635498316fe05a9a3
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const BACK_PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) fn ally(tag: f64, elation: bool) -> f64 {
    let base = if tag < 0.5 {
        50.0
    } else if tag < 50.0 {
        300.0
    } else {
        400.0
    };
    base + if elation { 200.0 } else { 0. }
}
pub(super) const PROMOTED_ID: u32 = 1511;
pub(super) const PROMOTED_BONUS: f64 = 10000.0;
pub(crate) const DRAW: f64 = 250.0;
pub(super) const MIN_SP: u8 = 2;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [60, 0], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
