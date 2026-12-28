// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1218 0a17e5d4def91d5a4a184a53515efbeac1873ee2ae4068e14780e71095bcad1e
// front_121802 0a17e5d4def91d5a4a184a53515efbeac1873ee2ae4068e14780e71095bcad1e
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAndBuff;
pub(super) const BY_SP: [f64; 4] = [-100.0, -100.0, -100.0, 50.0];
pub(super) const BASIC_PRE: [u8; 3] = [20, 60, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [20, 60], false);
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
