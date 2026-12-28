//! S2 前台椒丘根据烬煨层数判定额外引爆。每次触发只进行一次整组概率判定。
use crate::{
    content::characters::{
        n,
        nihility::jiaoqiu::{self as base, Talent},
        support::when,
    },
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _reg: &CharacterRegistration,
    _team: &Team,
) -> Result<(), String> {
    let (strength, step, burn, probability, count) = match input.stars {
        1 => (150., 0.02, 1.8, 0.5, 2),
        2 => (240., 0.025, 2.25, 0.6, 3),
        3 => (330., 0.03, 3.24, 0.7, 4),
        _ => return Err("Jiaoqiu requires 1 to 3 stars".into()),
    };
    scene.set_panel_base(Some(strength), None, 1., 0.1)?;

    // Debuff_Ultra.OnPhase1 先检查持续伤害，再进行一次整组概率判定。
    let target = Target::EventSource;
    let chance = Expr::Add {
        left: n(probability).into(),
        right: Expr::Multiply {
            left: base::stacks(target).into(),
            right: n(0.1).into(),
        }
        .into(),
    };
    let extra = when(
        Condition::Any {
            conditions: [
                Element::Physical,
                Element::Fire,
                Element::Thunder,
                Element::Wind,
            ]
            .into_iter()
            .map(|element| Condition::HasDot { element, target })
            .collect(),
        },
        vec![Effect::DynamicChance {
            probability: chance,
            effects: vec![Effect::DetonateRandom { count, target }],
        }],
    );
    base::install_talent(
        scene,
        input,
        Talent {
            step,
            burn,
            dot_step: step,
            opening_energy: 50.,
            turn_start: Some(extra),
        },
    )
}
