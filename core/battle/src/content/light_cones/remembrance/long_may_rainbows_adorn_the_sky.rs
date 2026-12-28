//! 愿虹光永驻天空。
use crate::light_cones::support::*;

/// @cone 23042
pub(in crate::light_cones) fn spend_team_hp(
    [_, hp_cost_ratio, _, vulnerability, duration_turns, additional_damage_ratio]: [f64; 6],
) -> Option<Vec<ConeEffect>> {
    const PAY: &str = "cone.23042.collect";
    const TOTAL: &str = "cone.23042.paid";
    let duration_turns = ticks(duration_turns)?;
    Some(vec![
        on(E::BeforeSkillUse, move |_| {
            Ok(vec![when(
                active_skill(),
                vec![
                    put(PAY, 1.),
                    Effect::ConsumeHp {
                        cost: HpCost::Current {
                            ratio: hp_cost_ratio,
                        },
                        minimum_hp: 1.,
                        target: AllAllies,
                    },
                    put(PAY, 0.),
                ],
            )])
        }),
        watch(E::HpConsumed, move |_| {
            Ok(vec![when(
                all(vec![flag(EventFlag::SourceIsSelf), is(PAY, 1.)]),
                vec![add(TOTAL, event_value(EventValue::HpConsumed))],
            )])
        }),
        sprite_event(E::BeforeSkillUse, move |register| {
            let id = debuff(
                register,
                "rainbow",
                unique(LightConeId::LONG_MAY_RAINBOWS_ADORN_THE_SKY),
                duration_turns,
                None,
                vec![vuln(vulnerability)],
            )?;
            Ok(vec![when(cast(Act::Skill), vec![activate(id, AllEnemies)])])
        }),
        sprite_event(E::AttackCompleted, move |_| {
            let extra = Effect::DerivedDamage {
                source: EventSource,
                amount: scaled(value(TOTAL), additional_damage_ratio),
                final_formula: FinalFormulaType::Default,
                target: ContextTarget,
            };
            Ok(vec![when(
                compare(value(TOTAL), Comparison::Greater, num(0.)),
                vec![each_hit(vec![extra]), put(TOTAL, 0.)],
            )])
        }),
    ])
}
