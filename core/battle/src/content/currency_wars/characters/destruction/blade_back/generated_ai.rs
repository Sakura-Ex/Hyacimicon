// 由 battle-ai-codegen 生成。4.8 back_120502 89dca7f7d22c183708f2f5388793f1babc8458e788685dd939382a8f9e55a1ca
use crate::content::prelude::*;
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    action: ActionKey,
    element: crate::elements::Element,
    ultimate: ActionKey,
) {
    scene.register_blast(
        action,
        element,
        [0, 30, 40],
        true,
        SingleAttackScoring::Health,
    );
    scene.register_blast(
        ultimate,
        element,
        [0, 0, 0],
        true,
        SingleAttackScoring::Health,
    );
    scene.auto_precheck(&[], &[action, ultimate], false);
}
