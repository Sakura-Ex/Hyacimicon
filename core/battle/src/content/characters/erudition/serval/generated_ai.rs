// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1103 512b3460159e38b4f311415f802d62771dc1cc7b6b3487006793915494712651
// front_110302 0d82846baff874743859294e435a0c6e25cb8471c16cac8d4befbffa9d257efe
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Heal;
pub(super) const BASE_SKILL: [u8; 3] = [0, 20, 60];
pub(super) const FRONT_SKILL: [u8; 3] = [0, 20, 0];
pub(super) const BY_SP: [f64; 5] = [-20.0, -10.0, 0.0, 20.0, 80.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 30], false);
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
