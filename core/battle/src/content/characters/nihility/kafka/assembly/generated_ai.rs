// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1005 c6b1b922e657a29b63c2782055ec65d408b4d14830e483b3e533b315bf510cec
// enhanced_1005 c6b1b922e657a29b63c2782055ec65d408b4d14830e483b3e533b315bf510cec
// front_100502 c6b1b922e657a29b63c2782055ec65d408b4d14830e483b3e533b315bf510cec
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    scene.prefer_common_attack(basic, element, [40, 50], false);
    scene.prefer_dot_blast(skill, element, [20, 0, 50]);
    scene.auto_blast_attack(
        skill,
        AutoBlastAttack {
            attack: basic.into(),
            precheck: None,
            by_sp: vec![0.0, 5.0, 10.0, 20.0, 50.0],
        },
    );
    scene.auto_precheck(&[skill], &[basic, skill], true)
}
