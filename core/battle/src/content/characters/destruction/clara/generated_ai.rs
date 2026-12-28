// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1107 927d548af7162566148a9c520e44bce3b7e9a2f1ec0e1b60eca44795f6a55c39
// front_110702 927d548af7162566148a9c520e44bce3b7e9a2f1ec0e1b60eca44795f6a55c39
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_marked_attack(
        skill,
        AutoMarkedAttack {
            coverage: None,
            attack: basic.into(),
            modifier: super::MARK.into(),
            by_sp: vec![20.0, 35.0, 50.0, 80.0, 170.0],
            by_count: vec![0.0, 25.0, 50.0, 75.0, 75.0, 100.0],
        },
    );
    scene.auto_precheck(&[skill], &[basic], true)
}
