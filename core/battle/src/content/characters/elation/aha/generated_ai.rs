// 由 battle-ai-codegen 生成。4.8 星神★阿哈，本体和三个前台费阶。
// SHA-256 cfed26c6b3dfd508e7237d86ed32ce6a38462ff881d5dc7d9c467e400cb75391
use super::{aha_keys, ActionKey, CharacterSetup, Element, ModifierKey};
pub(super) const DESIGNATE: ActionKey = aha_keys::SKILL;
pub(super) const EMANATOR: ModifierKey = aha_keys::EMANATOR;
pub(super) const ULTIMATE: ActionKey = aha_keys::ULTIMATE;
pub(super) const REFRESH_SP: u8 = 2;
/// 正式选敌与选招预检分开登记。令使抽选使用队友最终权重。
pub(crate) fn install(scene: &mut CharacterSetup<'_>) {
    scene.set_ally_target(DESIGNATE.name(), None);
    scene.auto_precheck(&[DESIGNATE], &[aha_keys::BASIC], true);
    scene.prefer_common_attack(aha_keys::BASIC, Element::Quantum, [30, 40], false);
}
