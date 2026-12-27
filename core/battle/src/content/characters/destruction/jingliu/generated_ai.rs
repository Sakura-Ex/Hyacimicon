// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1212 e75bada916841495b0ac45836166214dbc9415d7e5a1ae8fc728185ca2b3ee89
// enhanced_1212 e75bada916841495b0ac45836166214dbc9415d7e5a1ae8fc728185ca2b3ee89
// front_121202 e75bada916841495b0ac45836166214dbc9415d7e5a1ae8fc728185ca2b3ee89
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) const ENHANCED_WEIGHTS: [u8; 3] = [0, 20, 80];
pub(super) const ULT_WEIGHTS: [u8; 3] = [10, 20, 70];
pub(super) const BASIC_TARGET: [u8; 2] = [50, 15];
pub(super) const SKILL_TARGET: [u8; 2] = [0, 60];
pub(super) const BASIC_PRE: [u8; 3] = [100, 0, 0];
pub(super) const BY_SP: [f64; 5] = [-30.0, -20.0, -10.0, 10.0, 70.0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
