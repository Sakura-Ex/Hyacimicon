// 由 battle-ai-codegen 生成。4.8 back_110502 b13598344b9061ad1890001d5a02359d3afb4fd61713300926df430c915ba14d
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    action: ActionKey,
    element: crate::elements::Element,
) {
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Heal);
    scene.register_blast(
        action,
        element,
        [0, 30, 40],
        true,
        SingleAttackScoring::Health,
    );
    scene.auto_precheck(&[], &[action], true);
}
