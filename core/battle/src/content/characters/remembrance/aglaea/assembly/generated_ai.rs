// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1402 4f677ef1725f32fca7fc187bf4c5a731a8fe62330b91de616efc3de859d01967
// front_140202 4f677ef1725f32fca7fc187bf4c5a731a8fe62330b91de616efc3de859d01967
// servant_11402 5893c0e478168849b3ab71dc37f18252419375e388cf2b4c270f26c7bed9b888
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) const SPRITE_WEIGHTS: [u8; 3] = [10, 20, 0];
pub(super) const SPRITE_NEAR: [u8; 3] = [1, 50, 100];
pub(super) const SPRITE_MARK: u16 = 500;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    enhanced: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_heal(
        skill,
        AutoHeal::SummonOrRestore {
            curve: vec![
                (0.0, 180.0),
                (0.4, 140.0),
                (0.6, 110.0),
                (0.7, 30.0),
                (1.0, 30.0),
            ],
            attack: basic.into(),
        },
    );
    scene.register_blast(
        enhanced,
        element,
        [0, 40, 0],
        false,
        SingleAttackScoring::HealthWithLinkedTarget {
            fixed: 10,
            neighbors: [7, 7, 70],
            marked: 20,
            player_priority: false,
        },
    );
    scene.auto_precheck(&[skill], &[basic, enhanced], true)
}
