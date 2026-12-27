// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1215 c65c13317d7b4202f27d670a5c8f7afaef3776f97c0808070d6c34203656def3
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::Buff;
pub(super) const STRENGTH: [f64; 3] = [60.0, 120.0, 160.0];
pub(super) const UNMARKED: u8 = 75;
pub(super) const BONUS: f64 = 99.9;
pub(super) const BASIC_PRE: [u8; 3] = [40, 30, 0];
pub(super) const BASIC_WEIGHTS: [u8; 3] = [20, 10, 0];
pub(super) const BASIC_MARK: u16 = 80;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
