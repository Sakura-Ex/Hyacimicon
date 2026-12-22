//! 4.7 S2 121802。GridFightRoleStar、GridFightFrontSkill 12180204xx / 12180299xx。
use crate::{
    characters::nihility::jiaoqiu::{self as base, Talent},
    elements::Element,
    expression::Expression as Expr,
    model::*,
};

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    _reg: &CharacterRegistration,
    _team: &mut Team,
) -> Result<(), String> {
    let (strength, step, burn, probability, count) = match input.stars {
        1 => (150., 0.02, 1.8, 0.5, 2),
        2 => (240., 0.025, 2.25, 0.6, 3),
        3 => (330., 0.03, 3.24, 0.7, 4),
        _ => return Err("Jiaoqiu requires 1 to 3 stars".into()),
    };
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Jiaoqiu panel")?;
    panel.front.base = strength;
    panel.base_correction = 1.;
    panel.correction_per_eidolon = 0.1;

    // Debuff_Ultra.OnPhase1 先检查持续伤害，再进行一次整组概率判定。
    let target = Target::EventSource;
    let chance = Expr::Add {
        left: Expr::Constant { value: probability }.into(),
        right: Expr::Multiply {
            left: base::stacks(target).into(),
            right: Expr::Constant { value: 0.1 }.into(),
        }
        .into(),
    };
    let extra = Effect::Conditional {
        condition: Condition::Any {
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
        then_effects: vec![Effect::DynamicChance {
            probability: chance,
            effects: vec![Effect::DetonateRandom { count, target }],
        }],
        else_effects: vec![],
    };
    base::install_talent(
        scene,
        index,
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
