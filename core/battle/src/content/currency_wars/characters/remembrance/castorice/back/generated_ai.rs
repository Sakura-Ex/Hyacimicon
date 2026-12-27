// 由 battle-ai-codegen 生成。4.8 back_140702 18cf34e381e3bb5a450e91641781c34714144002642771ee530cea81592d4d03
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
        [10, 20, 70],
        true,
        SingleAttackScoring::Health,
    );
}
