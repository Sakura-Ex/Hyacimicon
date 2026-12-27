//! 美梦小镇大冒险。
use crate::light_cones::support::*;

/// @cone 21036
pub(in crate::light_cones) fn share_last_attack_type(
    [attack_type_damage]: [f64; 1],
) -> Option<Vec<ConeEffect>> {
    let aura = ChoiceAura {
        id: LightConeId::DREAMVILLE_ADVENTURE,
        options: vec![
            (
                "basic",
                attacks(true, false, false, false, attack_type_damage),
            ),
            (
                "skill",
                attacks(false, true, false, false, attack_type_damage),
            ),
            (
                "ultimate",
                attacks(false, false, true, false, attack_type_damage),
            ),
        ],
    };
    let choose = aura.clone();
    Some(aura.bind(vec![on(E::ActionEnd, move |register| {
        Ok(choose
            .keys(register)?
            .into_iter()
            .zip([Act::Basic, Act::Skill, Act::Ultimate])
            .map(|(id, kind)| when(cast(kind), vec![activate(id, TeamAuraRecipients)]))
            .collect())
    })]))
}
