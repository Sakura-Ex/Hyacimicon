// 由 battle-ai-codegen 生成。4.8 back_140802 60445020242c879fe66697075506bb18ad4b7cc9dbd08fbc7cf8f114cb9877fb
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    skill: ActionKey,
    element: crate::elements::Element,
) {
    scene.auto_precheck(&[], &[skill], false);
    scene.register_blast(
        skill,
        element,
        [0, 40, 0],
        true,
        SingleAttackScoring::Health,
    );
}
