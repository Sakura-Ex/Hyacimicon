//! 货币战争乱破（131702）。前台沿用本体动作，后台按星级配置连续三段攻击。
use crate::{
    content::characters::{
        erudition::rappa::{
            self as base, add, define, enhanced, initialize, listen, mul, seal, Petalblade, CHARGE,
        },
        n,
        support::{grant, when},
    },
    content::prelude::*,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{CurrencyWarsProperty, Property},
};
use Target::SelfUnit;

const SPEED: ModifierKey = ModifierKey::new("rappa.charge_speed");
const PASSIVE: ModifierKey = ModifierKey::new("rappa.back.passive");

fn gain(amount: f64) -> Effect {
    CHARGE.set(add(CHARGE.read(), n(amount)))
}

/// 登记站位对应的充能加速和结印效果，后台使用独立倍率与主目标削韧效率。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let i = match b.stars {
        1..=3 => usize::from(b.stars - 1),
        _ => return Err("Rappa requires 1 to 3 stars".into()),
    };
    let front_base = [100., 160., 220.][i];
    let back_base = [150., 240., 330.][i];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 0.75, 0.05)
        .map_err(|_| "missing Rappa panel")?;
    if scene.row() != BattleRow::Back {
        return base::install(scene, b);
    }

    // SkillP01 将常驻的 10 点与本轮获得的充能分开。Skill13 清除后者，再加六魂。
    let initial = if b.eidolons >= 6 { 15. } else { 10. };
    initialize(
        scene,
        b,
        initial,
        Some(n([0.3, 0.4, 0.6][i])),
        BattleEvent::Break,
    )?;
    let mut opening = seal(scene, b, [1., 1.5, 2.][i])?;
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
    define(scene, PASSIVE, passive, None)?;
    define(
        scene,
        SPEED,
        // ChargeSpeed 写入 SpeedDelta，固定加速不参与 Skill14 的速度倍率。
        vec![(
            Property::Snapshot {
                target: Attribute::Speed,
                layer: Layer::Extra,
            },
            mul(CHARGE.read(), 2.),
        )],
        None,
    )?;
    opening.extend([grant(PASSIVE, SelfUnit), grant(SPEED, SelfUnit)]);
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    listen(
        scene,
        BattleEvent::Break,
        vec![
            gain(1.),
            when(Condition::EventTargetBoss, vec![gain(4.)]),
            grant(SPEED, SelfUnit),
        ],
    );

    // 后台 ConfigCharacter 将三个 Phase02 绑定在同一 Skill14 下。主、邻取 120、75，
    // Skill11/12 各取 50%、40%，
    // Skill13 取群体 20%，按引擎的十点制换算。
    let blade = enhanced(
        b,
        Petalblade {
            ratio: [1.6, 2., 2.88][i],
            // 后台二魂的 Rank02_StanceUp 计入本击的击破效率。
            main: 20.,
            main_efficiency: if b.eidolons >= 2 { 0.5 } else { 0. },
            segment_energy: 0.,
            energy_gain: 0.,
            splash: 10.,
            super_break: Some([0.5, 0.75, 1.][i]),
            base: [2., 2.5, 3.6][i],
            per_charge: [0.7, 0.85, 1.2][i],
            extra_stance: n(5.),
            reset: vec![gain(initial), grant(SPEED, SelfUnit)],
        },
    );
    base::automatic(scene, true);
    scene.set_automatic();
    scene.set_actions(vec![blade]);
    Ok(())
}
