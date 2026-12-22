//! 4.7 GridFightRoleStar 131702，BattleEvent_GridFight_S2_Rappa_00_Ability。
use crate::{
    characters::erudition::rappa::{
        self as base, add, apply, define, enhanced, initialize, listen, mul, n, seal, set, var,
        when, Petalblade, CHARGE,
    },
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{CurrencyWarsProperty, Property},
};
use Target::SelfUnit;

const SPEED: &str = "rappa.charge_speed";
const PASSIVE: &str = "rappa.back.passive";

fn gain(amount: f64) -> Effect {
    set(CHARGE, add(var(CHARGE), n(amount)))
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
) -> Result<(), String> {
    let i = match b.stars {
        1..=3 => usize::from(b.stars - 1),
        _ => return Err("Rappa requires 1 to 3 stars".into()),
    };
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Rappa panel")?;
    panel.front.base = [100., 160., 220.][i];
    panel.back.base = [150., 240., 330.][i];
    panel.base_correction = 0.75;
    panel.correction_per_eidolon = 0.05;
    if m.ally_row(index) != BattleRow::Back {
        return base::install(scene, index, b);
    }

    // SkillP01 将常驻的 10 点与本轮获得的充能分开。Skill13 清除后者，再加六魂。
    let initial = if b.eidolons >= 6 { 15. } else { 10. };
    initialize(
        m,
        b,
        initial,
        Some(n([0.3, 0.4, 0.6][i])),
        BattleEvent::Break,
    )?;
    let mut opening = seal(m, b, [1., 1.5, 2.][i])?;
    let mut passive = vec![(
        Property::Conversion {
            target: Attribute::Speed,
            layer: Layer::Extra,
        },
        mul(
            Expr::Attribute {
                stat: Attribute::Speed,
                read: Read::Basic,
            },
            [0.6, 1., 1.4][i],
        ),
    )];
    for rank in [3, 5] {
        if b.eidolons >= rank {
            passive.push((
                Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                n(0.08),
            ));
        }
    }
    define(m, PASSIVE, passive, None)?;
    define(
        m,
        SPEED,
        // ChargeSpeed 写入 SpeedDelta，固定加速不参与 Skill14 的速度倍率。
        vec![(
            Property::Snapshot {
                target: Attribute::Speed,
                layer: Layer::Extra,
            },
            mul(var(CHARGE), 2.),
        )],
        None,
    )?;
    opening.extend([apply(PASSIVE, SelfUnit), apply(SPEED, SelfUnit)]);
    listen(m, b, BattleEvent::BattleStart, opening);
    listen(
        m,
        b,
        BattleEvent::Break,
        vec![
            gain(1.),
            when(Condition::EventTargetBoss, vec![gain(4.)]),
            apply(SPEED, SelfUnit),
        ],
    );

    // 后台 ConfigCharacter 将三个 Phase02 绑定在同一 Skill14 下。主、邻取 120、75，
    // Skill11/12 各取 50%、40%，
    // Skill13 取群体 20%，按引擎的十点制换算。
    let blade = enhanced(
        b,
        Petalblade {
            ratio: [1.6, 2., 2.88][i],
            main: 20.,
            splash: 10.,
            super_break: Some([0.5, 0.75, 1.][i]),
            base: [2., 2.5, 3.6][i],
            per_charge: [0.7, 0.85, 1.2][i],
            extra_stance: n(5.),
            reset: vec![gain(initial), apply(SPEED, SelfUnit)],
        },
        true,
    );
    m.automatic_allies.insert(b.owner.clone());
    scene.allies[index].actions = vec![blade];
    Ok(())
}
