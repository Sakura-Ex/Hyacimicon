// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1214 bb69fedd24c6db18883c720678a3b5729769c6300775e4d3333f795b69e0206f
// front_121402 bb69fedd24c6db18883c720678a3b5729769c6300775e4d3333f795b69e0206f
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    ultimate: ActionKey,
    element: crate::elements::Element,
) -> &'a mut AutoProfile {
    use SingleAttackScoring::*;
    for (id, weights, source) in [
        (basic, [25, 25, 0], HealthWithIntactWeakness),
        (skill, [25, 25, 50], HealthWithIntactWeakness),
        (ultimate, [100, 0, 0], MidHealthWithIntactBonus),
    ] {
        scene.register_blast(id, element, weights, false, source);
    }
    scene.auto_blast_attack(
        skill,
        AutoBlastAttack {
            attack: basic.into(),
            precheck: Some([[40, 30, 0], [10, 0, 50]].map(|weights| BlastScoring {
                element,
                weights,
                single: Health,
                prefer_lowest_hp: false,
            })),
            by_sp: vec![-20.0, -10.0, 0.0, 20.0, 80.0],
        },
    );
    scene.auto_precheck(&[skill], &[basic, skill, ultimate], true)
}
