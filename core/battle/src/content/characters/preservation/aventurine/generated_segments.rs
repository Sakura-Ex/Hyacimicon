//! 普攻和战技的直伤段。
/// 按原始命中顺序构造伤害段，另返回本次攻击的回能点数。调用者负责安排回能和攻击结束事件。
pub(super) fn basic(
    p: &super::generated_skills::Params,
    break_damage: Option<crate::content::prelude::BreakDamage>,
) -> (Vec<crate::content::prelude::Effect>, f64) {
    use crate::content::characters::{attack_toughness, n};
    use crate::content::prelude::{AttackType, Effect, Target};
    let segments: Vec<Effect> = {
        let element = crate::elements::Element::Imaginary;
        let target = Target::AbilityTarget;
        let mut effects = vec![Effect::ElementalDamage {
            scale: crate::content::prelude::Scale::Defense,
            ratio: n(p.basic),
            flat: n(0.),
            element: crate::elements::DamageElement::Fixed { element },
            attack_type: AttackType::Direct,
            can_crit: true,
            target,
        }];
        if let Some(profile) = break_damage {
            effects.push(attack_toughness(element, target, p.basic_stance, profile));
        }
        effects
    };
    (segments, p.basic_energy)
}
