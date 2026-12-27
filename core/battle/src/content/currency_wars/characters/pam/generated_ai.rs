// 由 battle-ai-codegen 生成。4.8 back_604202 5a764c18e34ed3518fec75524de3e41da097c530de12d39169ae571edcb23d9f
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    skill: ActionKey,
    element: crate::elements::Element,
) {
    scene.auto_precheck(&[], &[skill], true);
    scene.register_blast(skill, element, [0, 0, 0], true, SingleAttackScoring::Health);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAfterHeal);
}
