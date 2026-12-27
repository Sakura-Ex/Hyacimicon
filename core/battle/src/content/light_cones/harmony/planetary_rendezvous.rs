//! 与行星相会。
use crate::light_cones::support::*;

/// @cone 21011
pub(in crate::light_cones) fn share_matching_element(
    [matching_damage]: [f64; 1],
) -> Option<Vec<ConeEffect>> {
    let mut result = vec![];
    for element in Element::ALL {
        let rule = move |register: &mut Register<'_>| {
            define(
                register,
                element.name(),
                None,
                vec![
                    hit_change(
                        HitFilter::Element(element),
                        HitCondition::Always,
                        HitStat::Damage,
                        matching_damage,
                    ),
                    constant(P::ExcludeFromInheritance, 1.),
                ],
            )
        };
        let equip = move |register: &mut Register<'_>| {
            Ok(vec![when(
                Condition::CombatElement {
                    target: SelfUnit,
                    element,
                },
                vec![activate(rule(register)?, TeamAuraRecipients)],
            )])
        };
        result.extend([
            ConeEffect {
                priority: -80,
                ..on(E::BattleStart, equip)
            },
            watch(E::MemospriteEnter, move |register| {
                let id = rule(register)?;
                Ok(vec![when(
                    all(vec![has(&id, SelfUnit), Condition::EventTargetInTeam]),
                    vec![activate(id, EventTarget)],
                )])
            }),
            on(E::Death, move |register| Ok(vec![revoke(rule(register)?)])),
            on(E::Revive, equip),
        ]);
    }
    Some(result)
}
