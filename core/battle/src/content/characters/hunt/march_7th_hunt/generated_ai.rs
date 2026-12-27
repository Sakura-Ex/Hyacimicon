// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1224 995615dcf4cce2d08f3de4242dd1df306e0bebb00cef54100ac1f87bf2566c54
// back_122402 54a9b83eedd67af42ad975f40382c73831658c6156fa9c92fa814f3503249ef7
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(crate) fn back_score(carry: f64) -> f64 {
    if carry < 0.5 {
        0.01
    } else if carry < 5.0 {
        1.0
    } else if carry < 50.0 {
        10.0
    } else {
        20.0
    }
}
pub(super) fn master(carry: f64, elation: bool, offensive: bool) -> f64 {
    let weight = if elation {
        0.00010000006
    } else if offensive {
        1.0
    } else {
        0.01
    };
    weight * if carry >= 1.0 { 1.0 } else { 0.1 }
}
pub(super) const ENHANCED_WEIGHTS: [u8; 2] = [10, 80];
pub(super) const ULT_WEIGHTS: [u8; 3] = [100, 0, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [60, 30], false);
    scene.auto_precheck(&[skill], &[basic, ultimate], true)
}
