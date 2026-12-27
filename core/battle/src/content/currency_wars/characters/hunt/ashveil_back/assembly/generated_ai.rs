// 由 battle-ai-codegen 生成。4.8 back_150402 848e9ce8a38bb640ade147ebcb5f4ed176c1a5a8efc0315dbe14a8c547504762
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) {
    scene.auto_precheck(&[], &[skill, ultimate], true);
    scene.register_blast(
        skill,
        element,
        [0, 0, 0],
        true,
        SingleAttackScoring::HealthWithMark { points: 1000 },
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
    scene.register_blast(
        ultimate,
        element,
        [100, 0, 0],
        true,
        SingleAttackScoring::HealthWithMark { points: 1000 },
    );
}
