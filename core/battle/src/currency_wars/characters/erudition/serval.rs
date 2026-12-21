//! 4.7 S2 希露瓦 110302。TurnBasedGameData dfdfe3337，GridFightRoleStar、
//! GridFightFrontSkill 02/03/99 和 Avatar_GridFight_S2_Serval_00_Ability。
//! 同版 ComplexSkillAI 仅指定 Skill02 的默认战技评分组。
use crate::{
    characters::erudition::serval::{hit, shock, SHOCK, SKILL, ULTIMATE},
    elements::Element::Thunder,
    expression::Expression as Expr,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const SCALE: &str = "serval.scale";
const ROCK: &str = "serval.rock";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn growth(level: u8) -> f64 {
    f64::from(level - 1) + 0.25 * f64::from(level.saturating_sub(6).min(4))
}

fn area(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

fn dot_attack(input: &CharacterBuild, ratio: f64, amount: f64) -> Vec<Effect> {
    let mut effects = vec![Effect::DotAttack {
        element: Thunder,
        ratio,
        target: ContextTarget,
    }];
    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element: Thunder,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: ContextTarget,
        });
    }
    effects
}

fn skill(input: &CharacterBuild, direct: f64, bounce: f64, chance: f64, cap: f64) -> Action {
    let mut effects = hit(input, AbilityTarget, AttackType::Direct, direct, 20.);
    effects.push(area(
        TargetArea::Splash,
        dot_attack(input, direct / 2., 10.),
    ));
    // 1052–1061 直接读取战技第三参数。本体的 PointB1 加法仅出现在常规 Ability。
    effects.push(area(TargetArea::Blast, vec![shock(ContextTarget, chance)]));
    // 1195–1269 每轮抽完全部目标才清标记。1323 与主目标读取同一削韧值。
    let mut chain = dot_attack(input, bounce, 20.);
    chain.push(Effect::AddModifier {
        id: ROCK.into(),
        stacks: n(1.),
        target: ContextTarget,
    });
    let layers = Expr::Variable { key: SCALE.into() };
    effects.push(Effect::DynamicBounce {
        hits: layers.clone(),
        selection: BounceSelection::RandomCycle,
        repeat_factor: 1.,
        effects: chain,
    });
    effects.push(Effect::SetDynamicValue {
        key: SCALE.into(),
        target: SelfUnit,
        value: Expr::Minimum {
            left: n(cap).into(),
            right: Expr::Add {
                left: layers.into(),
                right: n(1.).into(),
            }
            .into(),
        },
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}

fn ultimate(input: &CharacterBuild, base: f64, detonate: f64) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 5);
    let mut effects = Vec::new();
    // 162–236 四魂先给未触电者施加战技触电，再结算全体伤害。
    if input.eidolons >= 4 {
        effects.push(area(
            TargetArea::All,
            vec![Effect::Conditional {
                condition: Condition::HasDot {
                    element: Thunder,
                    target: ContextTarget,
                },
                then_effects: vec![],
                else_effects: vec![shock(ContextTarget, 1.)],
            }],
        ));
    }
    effects.extend(hit(
        input,
        AllEnemies,
        AttackType::Ultimate,
        base * (1. + growth(level) / 15.),
        10.,
    ));
    effects.push(Effect::ExtendDot {
        target: AllEnemies,
        element: Thunder,
        turns: 2,
    });
    effects.push(Effect::Detonate {
        ratio: detonate,
        element: None,
        target: AllEnemies,
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 100.,
        energy_gain: 5.,
        effects,
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let (strength, factor, chance, additional, initial, detonate) = match input.stars {
        1 => (175., 1., 0.8, 12., 6., 1.5),
        2 => (280., 1.25, 1., 18., 9., 2.),
        3 => (500., 1.8, 1.2, 24., 12., 3.),
        _ => return Err("Serval requires 1 to 3 stars".into()),
    };
    let level = input.levels.skill + 2 * u8::from(input.eidolons >= 3);
    let base = 1.2 * factor;
    let direct = base * (1. + growth(level) / 10.);
    // 战技第 5、6、7 参数共用成长曲线，分别为弹射倍率的 80%、100%、40%。
    let bounce = factor
        * match level {
            1..=5 => 2. + 0.2 * f64::from(level - 1),
            6 => 3.1,
            7 => 3.5,
            8 => 4.,
            9 => 4.6,
            _ => 5.2 + 0.26 * f64::from(level - 10),
        };
    let m = &mut scene.mechanics;
    if [SHOCK, ROCK]
        .iter()
        .any(|&id| m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id))
        || m.dynamic_values
            .get(&input.owner)
            .is_some_and(|values| values.contains_key(SCALE))
    {
        return Err(format!("conflicting Serval rules for {:?}", input.owner));
    }
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Serval panel")?;
    panel.front.base = strength;
    panel.base_correction = 4.;
    panel.correction_per_eidolon = 0.;
    m.dynamic_values
        .entry(input.owner.clone())
        .or_default()
        .insert(SCALE.into(), initial);
    for (id, ratio, ticks, stack_mode, max_stacks) in [
        (SHOCK, bounce * 0.8, 2, StackMode::ReplaceBySource, 1),
        (ROCK, bounce * 0.4, 3, StackMode::AddBySource, 100),
    ] {
        m.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode,
                max_stacks,
                lifetime: Some(Lifetime {
                    event: BattleEvent::NormalTurnStartEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                properties: vec![PropertyChange {
                    property: Property::Dot(Thunder),
                    value: n(ratio),
                }],
                burn_ratio: None,
            },
        );
        m.status_rules.insert(
            id.into(),
            StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: None,
            },
        );
    }
    // ConfigCharacter 将 SkillPC01 参数 0、1 分别绑定为可增加层数和初始层数。
    // Ability 18–37、566–581 的初始与叠层 MaxLayer 均用 AQABAQIR 将两项相加。
    let cap = initial + additional;
    scene.allies[index].actions = vec![
        skill(input, direct, bounce, chance, cap),
        ultimate(input, base, detonate),
    ];
    Ok(())
}
