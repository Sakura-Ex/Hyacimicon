//! 勿忘她的火焰。
use crate::light_cones::support::*;

/// @cone 23050
pub(in crate::light_cones) fn share_break_bonus(
    [_, break_damage]: [f64; 2],
) -> Option<Vec<ConeEffect>> {
    const USED: &str = "cone.23050.used";
    Some(vec![
        on(E::BattleStart, move |register| {
            let id = mode_status(
                register,
                "embers",
                unique(LightConeId::NEVER_FORGET_HER_FLAME),
                None,
                vec![
                    constant(P::BreakDamageBonus, break_damage),
                    constant(P::ExcludeFromInheritance, 1.),
                ],
            )?;
            let selection = TargetSelection {
                area: TargetArea::RosterRowIncludingUnselectable(BattleRow::Front),
                exclude_self: true,
                order: TargetOrder::OpenerOrHighestBreak,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            };
            Ok(vec![
                activate(id.clone(), SelfUnit),
                Effect::WithTargets {
                    selection,
                    effects: vec![activate(id, ContextTarget)],
                },
            ])
        }),
        watch(E::WeaknessApplied, move |_| {
            Ok(vec![when(
                all(vec![flag(EventFlag::SourceIsSelf), hostile(), is(USED, 0.)]),
                vec![put(USED, 1.), sp(1.)],
            )])
        }),
        effect(E::BeforeSkillUse, kind(Act::Ultimate), put(USED, 0.)),
    ])
}
