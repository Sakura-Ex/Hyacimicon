// 由 battle-ai-codegen 生成。4.8 back_150702 7c392206e6aae84c7e80766c4c9585d7cb4030611ff8445850080270ed35d137
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) {
    scene.auto_precheck(&[], &[skill], true);
    scene.register_blast(
        skill,
        element,
        [10, 10, 0],
        true,
        SingleAttackScoring::Health,
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
    scene.register_blast(
        ultimate,
        element,
        [0, 0, 0],
        true,
        SingleAttackScoring::Health,
    );
}
