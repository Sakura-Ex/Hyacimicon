//! 普攻和战技的直伤段。
/// 按已核对的养成等级创建普通攻击。最后一段命中后结算整次攻击。
pub(super) fn basic(b: &crate::content::CharacterBuild) -> crate::content::prelude::Action {
    use crate::content::characters::{attack_toughness, n};
    use crate::content::prelude::{Action, ActionKind, AttackType, Effect, Target};
    let p = super::generated_skills::resolve(b);
    let mut effects = {
        let element = crate::elements::Element::Imaginary;
        let target = Target::AbilityTarget;
        let mut effects = vec![Effect::ElementalDamage {
            scale: crate::content::prelude::Scale::MaxHp,
            ratio: n(p.basic),
            flat: n(0.),
            element: crate::elements::DamageElement::Fixed { element },
            attack_type: AttackType::Direct,
            can_crit: true,
            target,
        }];
        if let Some(profile) = b.break_damage {
            effects.push(attack_toughness(element, target, p.basic_stance, profile));
        }
        effects
    };
    effects.push(Effect::AttackFinish);
    Action {
        id: super::generated_keys::BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: p.basic_sp_gain,
        energy_cost: 0.,
        energy_gain: p.basic_energy,
        effects,
    }
}
