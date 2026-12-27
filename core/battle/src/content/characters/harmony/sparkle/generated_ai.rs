// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1306 62189606f115bb69366e3dd2ba7a0f35757a95e158addd7af982cbd1e9046f75
// enhanced_1306 62189606f115bb69366e3dd2ba7a0f35757a95e158addd7af982cbd1e9046f75
// front_130602 5c77a52f6a6ff3a622d4cd8f64783ec44e18cfbf6810d92f6cd575c3b631c772
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const BASIC_PRE: [u8; 3] = [20, 40, 0];
pub(super) const BONUS: f64 = 99.9;
pub(super) const TEAM_POINTS: [u16; 5] = [80, 90, 100, 120, 180];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [20, 40], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
