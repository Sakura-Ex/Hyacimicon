//! 4.7 GridFightRoleStar 150702，前后台共用 SkillPC01。
//! 15070201 等八位技能编号属于 S1 的 1507。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AllAllies, AllEnemies, ContextTarget, SelfUnit};

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn status(
    m: &mut Mechanics,
    owner: &str,
    name: &str,
    properties: Vec<PropertyChange>,
) -> Result<String, String> {
    let id = format!("cw/blade_sp/{owner}/{name}");
    if m.status_rules.contains_key(&id) || m.modifier_definitions.contains_key(&id) {
        return Err(format!("conflicting Blade SP modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.clone(),
        ModifierDefinition {
            properties,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            burn_ratio: None,
            lifetime: None,
        },
    );
    Ok(id)
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}

fn listen(
    m: &mut Mechanics,
    owner: &str,
    event: BattleEvent,
    subject: Option<&str>,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    let star = usize::from(input.stars - 1);
    let back = scene.mechanics.ally_row(index) == BattleRow::Back;
    if !back {
        crate::characters::nihility::blade_sp::install(scene, index, input, reg, team)?;
    }
    let panel = &mut scene.mechanics.currency_wars[index];
    panel.front.base = [175., 245., 400.][star];
    panel.back.base = panel.front.base;
    panel.base_correction = 0.;
    panel.correction_per_eidolon = 0.;
    forge(scene, index, input, team, star)?;
    if back {
        install_back(scene, index, input, star)?;
    }
    Ok(())
}

fn forge(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &Team,
    star: usize,
) -> Result<(), String> {
    // ForgeReassign 读取备战的 MortenaxBlade 标记。当前并列按留场阵容顺序取首人。
    let count = team.equipment_counts.values().sum::<usize>() as f64;
    let max = team.equipment_counts.values().max();
    let holder = scene
        .allies
        .iter()
        .position(|u| team.equipment_counts.get(&u.id) == max)
        .ok_or("missing tempered blade holder")?;
    let id = scene.allies[holder].id.clone();
    let element = *team
        .elements
        .get(&id)
        .ok_or("missing tempered blade element")?;
    scene.prepare_element(index, element);
    let m = &mut scene.mechanics;
    let owner = &input.owner;
    let factor = 1. + 0.1 * count;
    let sword = status(
        m,
        owner,
        "forge",
        vec![bonus(Property::DamageBonus, [0.5, 0.6, 0.8][star] * factor)],
    )?;
    listen(
        m,
        owner,
        BattleEvent::BattleStart,
        None,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Ally(holder),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![apply(&sword, ContextTarget)],
        }],
    );
    listen(
        m,
        owner,
        BattleEvent::AttackCompleted,
        Some(&id),
        vec![Effect::RetargetAttackRandom {
            effects: vec![Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::MaxHp,
                ratio: n([1.2, 1.5, 2.16][star] * factor),
                flat: n(0.),
                element: DamageElement::Fixed { element },
                attack_type: AttackType::Pursued,
                can_crit: true,
                counts_as_hit: false,
                target: ContextTarget,
            }],
            empty_effects: vec![],
        }],
    );
    Ok(())
}

const CHARGE: &str = "blade_sp.back.charge";
const FOLLOW: &str = "blade_sp.back.follow";
fn charge() -> Expr {
    Expr::Variable { key: CHARGE.into() }
}
fn change(delta: f64) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        target: SelfUnit,
        value: Expr::Add {
            left: charge().into(),
            right: n(delta).into(),
        },
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn hit(
    input: &CharacterBuild,
    target: Target,
    ratio: f64,
    stance: f64,
    attack_type: AttackType,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}
fn threshold(rank: u8) -> f64 {
    if rank >= 2 {
        7.
    } else {
        9.
    }
}

fn skill(input: &CharacterBuild, star: usize, follow: bool) -> Action {
    let kind = if follow {
        AttackType::Insert
    } else {
        AttackType::Direct
    };
    let mut effects = Vec::new();
    // Skill02_Phase02 插入施放时额外回能，常规的 30 点仍然生效。
    if follow {
        effects.push(change(-threshold(input.eidolons)));
        effects.push(Effect::RegenerateEnergy {
            amount: n(25.),
            target: SelfUnit,
        });
    }
    effects.push(Effect::RegenerateEnergy {
        amount: n(30.),
        target: SelfUnit,
    });
    effects.extend(hit(input, AllEnemies, [1., 1.25, 1.8][star], 10., kind));
    effects.push(Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(input, ContextTarget, [0.4, 0.5, 0.72][star], 5., kind),
    });
    if input.eidolons >= 6 {
        effects.push(change(1.));
    }
    effects.push(Effect::AttackFinish);
    Action {
        id: if follow {
            FOLLOW
        } else {
            "blade_sp.back.skill"
        }
        .into(),
        kind: if follow {
            ActionKind::FollowUp
        } else {
            ActionKind::Skill
        },
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if follow && input.eidolons >= 1 {
            5.
        } else {
            0.
        },
        effects,
    }
}
fn ultimate(input: &CharacterBuild, star: usize) -> Action {
    let ratio = [4., 5., 7.2][star] * if input.eidolons >= 6 { 1.5 } else { 1. };
    let mut effects = hit(input, AllEnemies, ratio, 20., AttackType::Ultimate);
    effects.push(Effect::AttackFinish);
    Action {
        id: "blade_sp.back.ultimate".into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 160.,
        energy_gain: 5.,
        effects,
    }
}

// GridFightBackRoleRank 和 GridFightRankSkillModify 按 150702xx 核对。
fn install_back(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    star: usize,
) -> Result<(), String> {
    let owner = &input.owner;
    let m = &mut scene.mechanics;
    m.automatic_allies.insert(owner.clone());
    let rank = input.eidolons;
    let ranks = f64::from(u8::from(rank >= 3) + u8::from(rank >= 5));
    for (i, panel) in m.currency_wars.iter_mut().enumerate() {
        panel.independent_multiplier += ranks * if i == index { 0.07 } else { 0.02 };
    }
    let extra = [0.75, 0.9, 1.2][star];
    let team_bonus = [0.5, 0.6, 0.8][star];
    let enemy = vec![
        bonus(Property::DefenseReductionTaken, 0.3),
        bonus(Property::Vulnerability, team_bonus),
    ];
    if rank >= 1 {
        // 一魂减抗来自结界，后续入场的敌人首次受击前就已生效。
        let resist = status(
            m,
            owner,
            "resistance",
            vec![bonus(Property::Bonus(Attribute::Resistance), -0.2)],
        )?;
        for event in [
            BattleEvent::BattleStart,
            BattleEvent::WaveStart,
            BattleEvent::EnemyReinforced,
            BattleEvent::EnemyPhaseChanged,
        ] {
            listen(m, owner, event, None, vec![apply(&resist, AllEnemies)]);
        }
    }
    let mark = status(m, owner, "mark", enemy)?;
    let mut team = vec![bonus(
        Property::DamageBonus,
        team_bonus + if rank >= 4 { 0.5 } else { 0. },
    )];
    team.push(bonus(Property::UltimateDamageBonus, extra));
    if rank >= 2 {
        team.push(bonus(Property::UltimateAsFollowUp, 1.));
        team.push(bonus(Property::InsertDamageBonus, 0.75));
    }
    let aura = status(m, owner, "zone", team)?;
    listen(
        m,
        owner,
        BattleEvent::MemospriteEnter,
        None,
        vec![apply(&aura, AllAllies)],
    );
    let fury = status(
        m,
        owner,
        "fury",
        vec![
            bonus(Property::Bonus(Attribute::CritRate), 0.2),
            bonus(Property::CritDamage, [0.6, 0.9, 1.2][star]),
            bonus(Property::DamageBonus, extra),
            PropertyChange {
                property: Property::Conversion {
                    target: Attribute::Speed,
                    layer: Layer::Extra,
                },
                value: Expr::Multiply {
                    left: Expr::Attribute {
                        stat: Attribute::Speed,
                        read: Read::Basic,
                    }
                    .into(),
                    right: n([0.6, 1., 1.4][star]).into(),
                },
            },
        ],
    )?;
    listen(
        m,
        owner,
        BattleEvent::BattleStart,
        None,
        vec![
            apply(&aura, AllAllies),
            apply(&fury, SelfUnit),
            apply(&mark, AllEnemies),
        ],
    );
    listen(
        m,
        owner,
        BattleEvent::HpLost,
        Some(owner),
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );

    m.dynamic_values
        .entry(owner.clone())
        .or_default()
        .insert(CHARGE.into(), 0.);
    listen(
        m,
        owner,
        BattleEvent::AttackCompleted,
        None,
        vec![when(
            Condition::Any {
                conditions: vec![
                    Condition::AllyAttackHitEnemy,
                    Condition::EventFlag {
                        flag: EventFlag::SourceIsSelf,
                    },
                ],
            },
            vec![
                Effect::ForEachAttackTarget {
                    effects: vec![apply(&mark, ContextTarget)],
                },
                change(1.),
                when(
                    Condition::All {
                        conditions: vec![
                            Condition::CanFollowUp,
                            Condition::Compare {
                                left: charge(),
                                comparison: Comparison::GreaterEqual,
                                right: n(threshold(rank)),
                            },
                        ],
                    },
                    vec![Effect::RequestUniqueFollowUp {
                        action: FOLLOW.into(),
                        inherit_primary: false,
                    }],
                ),
            ],
        )],
    );
    scene.allies[index].actions = vec![
        skill(input, star, false),
        ultimate(input, star),
        skill(input, star, true),
    ];
    Ok(())
}
