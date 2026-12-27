// 由 battle-ai-codegen 生成。4.8 back_140902 cf923f4208e4673d6e4544eb1448159a554f95357eb87b6ef8b36a8cccf7abb2
use crate::content::prelude::*;
pub(super) fn install(scene: &mut CharacterSetup<'_>) {
    scene.set_auto_ultimate_priority(priority::AutoUltimate::Buff);
    scene.auto_precheck(&[], &[], true);
}
