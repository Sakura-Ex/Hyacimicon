//! 致长夜的星光。
use crate::light_cones::support::*;

fn for_sprites(id: String) -> Vec<Effect> {
    [TargetArea::AllIncludingUnselectable, TargetArea::Beyond]
        .map(|area| Effect::WithTargets {
            selection: TargetSelection {
                area,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![when(
                Condition::IsSprite {
                    target: ContextTarget,
                },
                vec![activate(id.clone(), ContextTarget)],
            )],
        })
        .to_vec()
}

/// @cone 23049
pub(in crate::light_cones) fn empower_team_sprites(
    [_, defense_ignore, pair_damage, exit_energy]: [f64; 4],
) -> Option<Vec<ConeEffect>> {
    let night = move |register: &mut Register<'_>| {
        define(
            register,
            "night",
            None,
            separate(vec![constant(P::DamageBonus, pair_damage)]),
        )
    };
    let pierce = move |register: &mut Register<'_>| {
        mode_status(
            register,
            "moon",
            unique(LightConeId::TO_EVERNIGHTS_STARS),
            None,
            separate(vec![bonus(Attribute::DefenseIgnore, defense_ignore)]),
        )
    };
    Some(vec![
        sprite_event(E::BeforeSkillUse, move |register| {
            let mut effects = both(night(register)?);
            effects.extend(for_sprites(pierce(register)?));
            Ok(effects)
        }),
        watch(E::MemospriteEnter, move |register| {
            let id = night(register)?;
            Ok(vec![when(
                all(vec![has(&id, SelfUnit), Condition::EventTargetInTeam]),
                vec![
                    activate(pierce(register)?, EventTarget),
                    when(
                        flag(EventFlag::SourceIsSelf),
                        vec![activate(id, EventTarget)],
                    ),
                ],
            )])
        }),
        sprite_event(E::MemospriteExit, move |register| {
            Ok(vec![when(
                has(&night(register)?, SelfUnit),
                vec![energy(exit_energy)],
            )])
        }),
        on(E::Death, move |register| {
            Ok(vec![revoke(night(register)?), revoke(pierce(register)?)])
        }),
        ConeEffect {
            priority: 80,
            ..watch(E::Death, move |register| {
                Ok(vec![when(
                    all(vec![
                        Condition::EventTargetInTeam,
                        not(flag(EventFlag::TargetIsSelf)),
                        has(&night(register)?, SelfUnit),
                    ]),
                    for_sprites(pierce(register)?),
                )])
            })
        },
    ])
}
