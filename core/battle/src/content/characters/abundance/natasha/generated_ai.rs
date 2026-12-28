// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1105 47def596719f154502b4dd8f9c4f8055f520de5149ead6447ec46d5e33d3f68f
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Heal;
pub(super) const HEAL: &[(f64, f64)] = &[
    (0.0, 150.0),
    (0.4, 110.0),
    (0.6, 80.0),
    (0.7, 0.0),
    (1.0, 0.0),
];
pub(super) const CUTOFF: f64 = 0.5;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [50, 30], false);
    scene.auto_precheck(&[skill], &[basic], true)
}
