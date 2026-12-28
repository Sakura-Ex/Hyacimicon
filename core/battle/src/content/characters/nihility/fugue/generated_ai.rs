// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1225 a442236e0a7ec31d4400d5ba59367cecfdc51b7c08b945169f1cdff42513820d
// front_122502 224469e78a27e0e0ad830f3694f33bcb977dc873e03243a25c58a9d7a990eaeb
// back_122502 86ed0b234b76a727b4597b3dca64cadb50bc284ae2942205d8047092b0ece752
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) const BASIC_WEIGHTS: [u8; 2] = [20, 40];
pub(super) const ENHANCED_WEIGHTS: [u8; 3] = [0, 40, 40];
pub(super) const BACK_WEIGHTS: [u8; 3] = [0, 30, 40];
pub(super) fn ally(effect: f64, carry: f64) -> f64 {
    let effect = effect.clamp(0., 1000.);
    let carry = carry.clamp(0., 2.);
    let factor = if carry < 0.0009999999 {
        0.1 + 900.000090000009 * carry
    } else if carry < 1.0 {
        0.9909909918927937 + 9.009009008107206 * carry
    } else {
        10.0
    };
    (1.0 + 99.999 * effect) * factor
}
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[], true)
}
