// 由 battle-ai-codegen 生成。4.8 back_122102 3002bc63fe506351da2d46c60428ee2b81c30d6c08e245ec5c95e1bc3f0c8370
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    action: ActionKey,
    element: crate::elements::Element,
) {
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAfterHeal);
    scene.register_blast(
        action,
        element,
        [0, 0, 0],
        true,
        SingleAttackScoring::Health,
    );
}
