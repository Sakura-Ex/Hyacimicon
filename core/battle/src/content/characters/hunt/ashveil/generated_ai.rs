// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1504 3d8afc7dcf7a69109b7a84f6a3bec3c48f96932dc5a1ad0075c857319f313cdd
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [20, 40], false);
    scene.register_blast(
        skill,
        element,
        [100, 0, 0],
        false,
        SingleAttackScoring::HealthWithMark { points: 5000 },
    );
    scene.register_blast(
        ultimate,
        element,
        [100, 0, 0],
        false,
        SingleAttackScoring::HealthWithMark { points: 5000 },
    );
    scene.auto_precheck(&[skill], &[basic, skill, ultimate], true)
}
