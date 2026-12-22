//! 4.7 S2 后台腾荒。动作与同袍沿用旧 ID，兼容已有回放。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};
use std::collections::BTreeMap;
use Target::{AllEnemies, ContextTarget, SelfUnit};

const SKILL: &str = "twin_dragons.skill";
const SPIRIT: &str = "twin_dragons.spirit";
const DEPLOYED: &str = "permansor_terrae.deployed";
const BOND: &str = "twin_dragons.comrade";
fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn mul(value: Expr, ratio: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(ratio).into(),
    }
}
fn plus(value: Expr, flat: f64) -> Expr {
    Expr::Add {
        left: value.into(),
        right: n(flat).into(),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn allies(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}
fn front(effects: Vec<Effect>) -> Effect {
    allies(TargetArea::Row(BattleRow::Front), effects)
}
fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}
fn listen(
    owner: &str,
    event: BattleEvent,
    subject: &str,
    action: Option<&str>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: Some(subject.into()),
        action: action.map(String::from),
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}
fn advance(fraction: f64) -> Effect {
    Effect::AdvanceAxes {
        fraction,
        target: SelfUnit,
        scope: AxisScope::Summons,
    }
}
fn deploy() -> Effect {
    Effect::DeploySingleUseSummon {
        action: SPIRIT.into(),
        immediate: false,
    }
}
fn has_bond(target: Target) -> Condition {
    Condition::HasModifier {
        id: BOND.into(),
        target,
    }
}

fn companion_bond(ratio: f64, rank: u8) -> ModifierDefinition {
    let mut properties = vec![PropertyChange {
        property: Property::Conversion {
            target: Attribute::Attack,
            layer: Layer::Extra,
        },
        value: mul(Expr::attribute(Attribute::Attack), ratio),
    }];
    for (minimum, property, amount) in [
        (1, Property::Bonus(Attribute::ResistancePenetration), 0.18),
        (4, Property::DamageReduction, 0.2),
        (6, Property::Bonus(Attribute::DefenseIgnore), 0.12),
    ] {
        if rank >= minimum {
            properties.push(PropertyChange {
                property,
                value: n(amount),
            });
        }
    }
    status(properties)
}

fn status(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
        burn_ratio: None,
    }
}

fn blessing_value(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}

fn blessed(key: &str) -> Condition {
    Condition::Compare {
        left: blessing_value(key),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

fn clear_earth() -> Effect {
    Effect::RemoveModifier {
        id: "cyrene.earth".into(),
        target: Target::AllAllies,
        from_any_source: true,
    }
}

fn skill(shield: Effect, scored: bool) -> Action {
    action(
        SKILL,
        ActionKind::Skill,
        vec![
            when(blessed("cyrene.earth_active"), vec![clear_earth()]),
            Effect::RemoveModifier {
                id: BOND.into(),
                target: Target::AllAllies,
                from_any_source: false,
            },
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::RosterRow(BattleRow::Front),
                    order: if scored {
                        TargetOrder::WeightedScore
                    } else {
                        TargetOrder::Random
                    },
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![
                    Effect::AddModifier {
                        id: BOND.into(),
                        stacks: n(1.),
                        target: ContextTarget,
                    },
                    when(
                        blessed("cyrene.earth_active"),
                        vec![Effect::AddModifier {
                            id: "cyrene.earth".into(),
                            stacks: n(1.),
                            target: ContextTarget,
                        }],
                    ),
                    // 已在轴上的龙灵再次部署会追加一次行动。换同袍时保留原进度。
                    when(
                        Condition::Compare {
                            left: Expr::Variable {
                                key: DEPLOYED.into(),
                            },
                            comparison: Comparison::Equal,
                            right: n(0.),
                        },
                        vec![
                            deploy(),
                            Effect::SetDynamicValue {
                                key: DEPLOYED.into(),
                                value: n(1.),
                                target: SelfUnit,
                            },
                        ],
                    ),
                ],
            },
            front(vec![shield]),
        ],
    )
}

fn spirit(
    scene: &Scenario,
    elements: &BTreeMap<String, Element>,
    shield: Effect,
    ratio: f64,
    input: &CharacterBuild,
) -> Action {
    let rank = input.eidolons;
    let mut segment = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio * 0.25),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Insert,
        can_crit: true,
        target: AllEnemies,
    }];
    if let Some(break_damage) = input.break_damage {
        segment.push(Effect::ElementalToughness {
            // SkillP01 的 StanceDamageDisplay 为 20，四段各占 25%。
            amount: 5.,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: AllEnemies,
        });
    }
    let mut attack = vec![Effect::Repeat {
        count: n(4.),
        effects: segment,
    }];
    // BE_InsertAttack_Phase02 末段依次乘 Rank02 和 (1 + Rank06)。
    let extra = ratio
        * match rank {
            6.. => 4.,
            2.. => 2.,
            _ => 1.,
        };
    for (i, ally) in scene.allies.iter().enumerate() {
        if scene.mechanics.line_row(i) != Some(BattleRow::Front) {
            continue;
        }
        let element = elements
            .get(&ally.id)
            .copied()
            .unwrap_or(Element::Imaginary);
        attack.push(allies(
            TargetArea::Ally(i),
            vec![when(
                has_bond(ContextTarget),
                vec![Effect::AdditionalDamage {
                    from_context: true,
                    scale: Scale::Attack,
                    ratio: n(extra),
                    flat: n(0.),
                    element: DamageElement::Fixed { element },
                    attack_type: AttackType::Pursued,
                    can_crit: true,
                    target: AllEnemies,
                    counts_as_hit: false,
                }],
            )],
        ));
        // 1141525。由同袍出伤，四段攻击结束后读取当下剩余的所有护盾。
        attack.push(when(
            blessed("cyrene.dragon"),
            vec![allies(
                TargetArea::Ally(i),
                vec![when(
                    has_bond(ContextTarget),
                    vec![Effect::AdditionalDamage {
                        from_context: true,
                        scale: Scale::Attack,
                        ratio: n(0.),
                        flat: Expr::Multiply {
                            left: Expr::TargetHealth {
                                target: SelfUnit,
                                field: crate::expression::TargetHealthField::Shield,
                            }
                            .into(),
                            right: blessing_value("cyrene.shield_ratio").into(),
                        },
                        element: DamageElement::Fixed { element },
                        attack_type: AttackType::Pursued,
                        can_crit: true,
                        target: AllEnemies,
                        counts_as_hit: false,
                    }],
                )],
            )],
        ));
    }
    action(
        SPIRIT,
        ActionKind::FollowUp,
        vec![
            front(vec![
                Effect::DispelLatest {
                    kind: StatusKind::Debuff,
                    target: ContextTarget,
                },
                shield,
            ]),
            Effect::AttackInstance { effects: attack },
            when(
                blessed("cyrene.dragon"),
                vec![Effect::SetDynamicValue {
                    key: "cyrene.dragon".into(),
                    target: SelfUnit,
                    value: plus(blessing_value("cyrene.dragon"), -1.),
                }],
            ),
            when(
                blessed("cyrene.dragon_shield"),
                vec![Effect::SetDynamicValue {
                    key: "cyrene.dragon_shield".into(),
                    target: SelfUnit,
                    value: n(0.),
                }],
            ),
            Effect::DismissSummon,
        ],
    )
}

pub(crate) fn install(
    scene: &mut Scenario,
    back: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
    elements: &BTreeMap<String, Element>,
) -> Result<(), String> {
    if scene.allies.iter().any(|u| u.id == SPIRIT)
        || scene
            .mechanics
            .traditional_summons
            .iter()
            .any(|s| s.id == SPIRIT)
        || scene.mechanics.modifier_definitions.contains_key(BOND)
    {
        return Err("duplicate Permansor Terrae spirit or bond".into());
    }
    let owner = input.owner.as_str();
    let star = usize::from(input.stars - 1);
    let rank = input.eidolons;
    let healing = team.imbibitor_lunae.contains(&ImbibitorLunaePath::Healing);
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(back)
        .ok_or("missing Permansor Terrae panel")?;
    let front_base = [100., 160., 220.][star];
    let back_base = [200., 320., 2000.][star];
    panel.set_base(Some(front_base), Some(back_base), 0.5, 0.);
    if healing {
        // 输入速度已含星级。治疗与星级加速相加，再乘后台倍率。
        let speed = &mut scene.allies[back].stats.speed;
        let multiplier = [1.6, 2., 2.4][star];
        let base = scene
            .mechanics
            .base_speed
            .get(owner)
            .copied()
            .unwrap_or_else(|| *speed / (1. + [0.45, 0.6, 3.][star]) / multiplier);
        *speed += base * [0.5, 0.8, 2.][star] * multiplier;
    }
    // 附伤使用同袍面板，补齐各前台对应的属性与各波敌人的抗性。
    for i in 0..scene.allies.len() {
        if scene.mechanics.line_row(i) == Some(BattleRow::Front) {
            let element = elements
                .get(&scene.allies[i].id)
                .copied()
                .unwrap_or(Element::Imaginary);
            scene.prepare_element(i, element);
        }
    }
    for element in Element::ALL {
        scene.prepare_element(back, element);
    }
    let stats = &scene.allies[back].stats;
    if let Some(profile) = scene.mechanics.element_profiles.get_mut(owner) {
        for element in Element::ALL {
            profile
                .resistance
                .entry(element)
                .or_insert(stats.resistance);
        }
    }
    let bonus = if healing {
        [1600., 2400., 6000.][star]
    } else {
        0.
    };
    let skill_ratio = [0.44, 0.66, 0.88][star];
    let skill_flat = [600., 900., 1200.][star] + bonus;
    let strength = [0.8, 1., 1.2][star];
    let total = |stat| Expr::Attribute {
        stat,
        read: Read::Total,
    };
    let amount = |ratio, flat| mul(plus(mul(total(Attribute::Attack), ratio), flat), strength);
    let cap = Expr::Multiply {
        left: mul(amount(skill_ratio, skill_flat), 3.).into(),
        right: plus(total(Attribute::ShieldBonus), 1.).into(),
    };
    let shield = |ratio, flat| Effect::LayeredShield {
        key: 141402,
        mode: ShieldMode::Stack,
        amount: amount(ratio, flat),
        max_total: cap.clone(),
        duration_turns: 3,
        target: ContextTarget,
    };
    // BE_AddShield 在二魂乘区之后加治疗赋能的固定值。
    let factor = if rank >= 2 { 2. } else { 1. };
    let mut spirit_shield = shield(
        [0.21, 0.315, 0.42][star] * factor,
        [300., 450., 600.][star] * factor + bonus,
    );
    // S2 龙灵每次出手已有攻击和护盾，指定祝福仅强化下一次出手。
    if let Effect::LayeredShield { amount, .. } = &mut spirit_shield {
        *amount = Expr::Multiply {
            left: amount.clone().into(),
            right: plus(mul(blessing_value("cyrene.dragon_shield"), 0.5), 1.).into(),
        };
    }
    let mut spirit_stats = stats.clone();
    spirit_stats.speed = [220., 280., 340.][star];
    let spirit_action = spirit(scene, elements, spirit_shield, [1., 2., 4.][star], input);
    scene.allies[back].actions.push(skill(
        shield(skill_ratio, skill_flat),
        !team.scores.is_empty(),
    ));
    let m = &mut scene.mechanics;
    m.automatic_allies.insert(owner.into());
    m.traditional_summons.push(TraditionalSummon {
        id: SPIRIT.into(),
        owner: owner.into(),
        stats: spirit_stats,
        action: spirit_action,
    });
    m.modifier_definitions
        .insert(BOND.into(), companion_bond([0.15, 0.2, 0.3][star], rank));
    let vars = m.dynamic_values.entry(owner.into()).or_default();
    // Base_Tingyun_CompareDPT 的标签默认值为 0.1，DamageCarry 指数为 2。
    for (id, score) in &team.scores {
        let weight = score.damage_carry.max(0.).powi(2) * score.damage_need_attack.unwrap_or(0.1);
        if !weight.is_finite() {
            return Err("invalid comrade weight".into());
        }
        vars.insert(target_score_key(id), weight);
    }

    vars.insert(DEPLOYED.into(), 0.);
    m.triggers.push(listen(
        owner,
        BattleEvent::ActionEnd,
        owner,
        Some(SPIRIT),
        vec![deploy()],
    ));
    m.triggers.push(Trigger {
        subject: None,
        ..listen(
            owner,
            BattleEvent::AttackStart,
            owner,
            None,
            vec![when(has_bond(Target::EventSource), vec![advance(0.15)])],
        )
    });

    // PassiveSkill01 监听饮月的终结技，与是否激活双龙吟无关。
    for (minimum, event, effect) in [
        (
            1,
            BattleEvent::BeforeSkillUse,
            Effect::SkillPoints { amount: n(1.) },
        ),
        (2, BattleEvent::ActionEnd, advance(1.)),
    ] {
        if rank >= minimum {
            m.triggers.push(Trigger {
                subject: None,
                ..listen(
                    owner,
                    event,
                    owner,
                    Some("imbibitor_lunae.ultimate"),
                    vec![effect],
                )
            });
        }
    }
    install_ranks(scene, owner, rank);
    Ok(())
}

fn install_ranks(scene: &mut Scenario, owner: &str, rank: u8) {
    let m = &mut scene.mechanics;
    let global = |event, effects| Trigger {
        subject: None,
        ..listen(owner, event, owner, None, effects)
    };
    for level in [3, 5] {
        if rank >= level {
            let id = format!("permansor_terrae.rank{level}");
            m.modifier_definitions.insert(
                id.clone(),
                status(vec![PropertyChange {
                    property: Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                    value: n(0.03),
                }]),
            );
            m.triggers.push(global(
                BattleEvent::BattleStart,
                vec![Effect::AddModifier {
                    id,
                    stacks: n(1.),
                    target: Target::AllAllies,
                }],
            ));
        }
    }
    if rank < 6 {
        return;
    }
    const HALO: &str = "permansor_terrae.vulnerability";
    m.modifier_definitions.insert(
        HALO.into(),
        status(vec![PropertyChange {
            property: Property::Vulnerability,
            value: n(0.2),
        }]),
    );
    // 同袍更换、退场和新敌人入场时重新检查六魂光环。
    let refresh = || {
        vec![
            Effect::RemoveModifier {
                id: HALO.into(),
                target: AllEnemies,
                from_any_source: false,
            },
            front(vec![when(
                has_bond(ContextTarget),
                vec![Effect::AddModifier {
                    id: HALO.into(),
                    stacks: n(1.),
                    target: AllEnemies,
                }],
            )]),
        ]
    };
    m.triggers.push(listen(
        owner,
        BattleEvent::ActionEnd,
        owner,
        Some(SKILL),
        refresh(),
    ));
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::Death,
        BattleEvent::Revive,
    ] {
        m.triggers.push(global(event, refresh()));
    }
}
