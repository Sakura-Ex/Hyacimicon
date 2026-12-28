// 由 battle-ai-codegen 生成。4.8 back_110702 acbb701d63d54552f3f2070fc65b52bf23e62807dd64d251d38b8091a04f4578
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    skill: ActionKey,
    element: crate::elements::Element,
) {
    scene.auto_precheck(&[], &[skill], true);
    scene.register_blast(
        skill,
        element,
        [0, 20, 0],
        true,
        SingleAttackScoring::Health,
    );
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAndBuff);
}
