// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1507 d47ba31006d7c6f2a0b5dcfee3211b527dfeb378801e7b54fa3e355ce15a310c
// front_150702 d47ba31006d7c6f2a0b5dcfee3211b527dfeb378801e7b54fa3e355ce15a310c
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const BASIC_WEIGHTS: [u8; 3] = [20, 10, 0];
pub(super) const BASIC_PRE: [u8; 3] = [100, 0, 0];
pub(super) const ZONE_PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[], true)
}
