//! 镂月裁云之意。
use crate::light_cones::support::*;

/// @cone 21032
pub(in crate::light_cones) fn rotate_team_bonus(
    [attack_ratio, crit_damage, energy_regeneration]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    const INDEX: &str = "cone.21032.index";
    const LAST: &str = "cone.21032.last";
    let aura = ChoiceAura {
        id: LightConeId::CARVE_THE_MOON_WEAVE_THE_CLOUDS,
        options: vec![
            ("moon", constant(P::AttackAddedRatio, attack_ratio)),
            ("cloud", bonus(Attribute::CritDamage, crit_damage)),
            (
                "sky",
                bonus(Attribute::EnergyRegenRate, energy_regeneration),
            ),
        ],
    };
    let pick = aura.clone();
    let choose = move |register: &mut Register<'_>| -> Steps {
        let draw = |max| Effect::RandomInteger {
            key: INDEX.into(),
            min: 1,
            max,
        };
        // 第二次起只在另外两个序号间抽取，跳过上个结果。
        let mut effects = vec![
            either(
                is(LAST, 0.),
                vec![draw(3)],
                vec![
                    draw(2),
                    when(
                        compare(value(INDEX), Comparison::GreaterEqual, value(LAST)),
                        vec![add(INDEX, num(1.))],
                    ),
                ],
            ),
            save(LAST, value(INDEX)),
        ];
        for (i, key) in pick.keys(register)?.into_iter().enumerate() {
            effects.push(when(
                is(INDEX, (i + 1) as f64),
                vec![activate(key, TeamAuraRecipients)],
            ));
        }
        Ok(effects)
    };
    Some(aura.bind(vec![
        ConeEffect {
            priority: -80,
            ..on(E::BattleStart, choose.clone())
        },
        on(E::TurnStart, choose),
    ]))
}
