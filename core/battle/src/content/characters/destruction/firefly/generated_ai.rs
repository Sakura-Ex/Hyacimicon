// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1310 a0a3b9ed9d27666b1b90e45e8be3bd545c13c9f1a6486a869eb4028dececd5f0
// enhanced_1310 a0a3b9ed9d27666b1b90e45e8be3bd545c13c9f1a6486a869eb4028dececd5f0
// front_131002 c0a688eb061acb50705088fb90aac829bbb1055e684c4f71a84d74367666bd49
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const DIRECT: [u8; 3] = [100, 0, 0];
pub(super) const IMPLANT: [u8; 3] = [100, 0, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
