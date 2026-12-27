// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1220 b6ac896cad38dbc04e889080463810894b4527597611c51d312f741235098391
// front_122002 cacdc7928f4e133cbf00a8de67537f121fe4ed545d9afc645181db4406d5122f
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageAfterHeal;
pub(super) const ATTACK_WEIGHTS: [u8; 3] = [50, 50, 0];
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill, ultimate], true)
}
