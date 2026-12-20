//! 4.7 S2，GridFight_Origin_300102_StageAbility 与 BattleEvent_GridFight_S2_DanHengPT_00。
use crate::{
    elements::{DamageElement, Element, ElementProfile},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use std::collections::BTreeMap;
use Target::{AllEnemies, ContextTarget, SelfUnit};

const PT: &str = "twin_dragons.141402";
const SKILL: &str = "twin_dragons.skill";
const SPIRIT: &str = "twin_dragons.spirit";
const BOND: &str = "twin_dragons.comrade";
const CHARGE: &str = "twin_dragons.charge";

#[derive(Clone, Debug)]
pub struct TwinDragonsEquipment {
    pub id: u32,
    /// 用同一条装备规则分别为穿戴者和饮月安装独立实例。参数为场景、队员下标、装备 ID。
    pub install: fn(&mut Scenario, usize, u32) -> Result<(), String>,
}

#[derive(Clone, Debug)]
pub struct TwinDragonsBuild {
    /// 腾荒的账号面板，未计星级和百相共吟。
    pub stats: Stats,
    pub eidolons: u8,
    pub level_base_attack: f64,
    pub equipment: Vec<TwinDragonsEquipment>,
}

impl Default for TwinDragonsBuild {
    fn default() -> Self {
        // 1414 + 21053，试用行迹与主词条。关卡默认 GridFightLevelBaseValue 1-1。
        Self {
            stats: Stats {
                level: 80,
                max_hp: 1047.816 + 1058.4 + 705.6,
                attack: (582.12 + 370.44) * (1. + 0.08 + 1.296) + 352.8,
                defense: (776.16 + 529.2) * 1.1,
                speed: 97.,
                taunt: 150.,
                crit_rate: 0.05,
                crit_damage: 0.5,
                damage_bonus: 0.,
                defense_reduction: 0.,
                defense_ignore: 0.,
                resistance: 0.,
                resistance_penetration: 0.,
                vulnerability: 0.,
                damage_reduction: 0.,
                independent_multiplier: 1.,
                toughness_broken: false,
                healing_bonus: 0.,
                incoming_healing_bonus: 0.,
                shield_bonus: 0.,
            },
            eidolons: 0,
            level_base_attack: 5600.,
            equipment: vec![],
        }
    }
}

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
    event: BattleEvent,
    subject: &str,
    action: Option<&str>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: PT.into(),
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

fn charge(points: f64, damage: f64, shield: f64) -> Vec<Effect> {
    let current = || Expr::Variable { key: CHARGE.into() };
    let set = |value| Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: SelfUnit,
    };
    let hit = |element, share| Effect::TraitDamage {
        amount: damage * share,
        element,
        target: AllEnemies,
    };
    // Origin 300102 的虚数段为 5×10% + 50%，物理段为 4×25%。
    let joint = Effect::AttackInstance {
        effects: vec![
            Effect::Repeat {
                count: n(5.),
                effects: vec![hit(Element::Imaginary, 0.1)],
            },
            hit(Element::Imaginary, 0.5),
            Effect::Repeat {
                count: n(4.),
                effects: vec![hit(Element::Physical, 0.25)],
            },
            front(vec![Effect::LayeredShield {
                key: 300102,
                mode: ShieldMode::Replace,
                amount: mul(
                    Expr::TargetHealth {
                        target: ContextTarget,
                        field: TargetHealthField::MaxHp,
                    },
                    shield,
                ),
                max_total: f64::MAX,
                duration_turns: 3,
                target: ContextTarget,
            }]),
        ],
    };
    vec![
        set(Expr::Minimum {
            left: plus(current(), points).into(),
            right: n(12.).into(),
        }),
        when(
            Condition::Compare {
                left: current(),
                comparison: Comparison::GreaterEqual,
                right: n(12.),
            },
            vec![set(n(0.)), joint],
        ),
    ]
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
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
        burn_ratio: None,
    }
}

fn skill(shield: Effect) -> Action {
    action(
        SKILL,
        ActionKind::Skill,
        vec![
            Effect::RemoveModifier {
                id: BOND.into(),
                target: Target::AllAllies,
                from_any_source: false,
            },
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::RosterRow(BattleRow::Front),
                    order: TargetOrder::HighestScore,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::AddModifier {
                    id: BOND.into(),
                    stacks: n(1.),
                    target: ContextTarget,
                }],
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
    rank: u8,
) -> Action {
    let mut attack = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Insert,
        can_crit: true,
        target: AllEnemies,
    }];
    let extra = (ratio + if rank >= 6 { 1. } else { 0. }) * if rank >= 2 { 2. } else { 1. };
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
                    scale: Scale::Attack,
                    ratio: n(0.),
                    flat: mul(
                        Expr::TargetAttribute {
                            target: ContextTarget,
                            stat: Attribute::Attack,
                            read: Read::Total,
                        },
                        extra,
                    ),
                    element: DamageElement::Fixed { element },
                    attack_type: AttackType::Pursued,
                    can_crit: true,
                    target: AllEnemies,
                    counts_as_hit: false,
                }],
            )],
        ));
    }
    action(
        SPIRIT,
        ActionKind::FollowUp,
        vec![
            front(vec![
                Effect::Dispel {
                    kind: StatusKind::Debuff,
                    count: Some(1),
                    target: ContextTarget,
                },
                shield,
            ]),
            Effect::AttackInstance { effects: attack },
            Effect::DismissSummon,
        ],
    )
}

fn append_back(
    scene: &mut Scenario,
    build: &TwinDragonsBuild,
    star: usize,
    healing: bool,
) -> usize {
    let i = scene.allies.len();
    let mut stats = build.stats.clone();
    stats.max_hp *= [1.6, 2.08, 6.][star];
    stats.speed *= (1. + [0.45, 0.6, 3.][star] + if healing { [0.5, 0.8, 2.][star] } else { 0. })
        * [1.6, 2., 2.4][star];
    scene.allies.push(Unit {
        id: PT.into(),
        initial_hp: stats.max_hp,
        stats,
        initial_energy: 67.5,
        max_energy: 135.,
        revival: None,
        actions: vec![],
    });
    let m = &mut scene.mechanics;
    if !m.ally_positions.is_empty() {
        let row = BattleRow::Back;
        let slot = (0..=i)
            .find(|&slot| {
                !m.ally_positions
                    .contains(&BattlePosition::Line { row, slot })
            })
            .unwrap();
        m.ally_positions.push(BattlePosition::Line { row, slot });
    }
    if !m.opening_ally_shield_percent.is_empty() {
        m.opening_ally_shield_percent.push(0);
    }
    if !m.ally_damage_percent.is_empty() {
        m.ally_damage_percent.push(DamagePercent::default());
    }
    m.currency_wars.push(CurrencyWarsPanel {
        row: BattleRow::Back,
        front: Strength {
            base: [100., 160., 220.][star],
            bonus: 0.,
        },
        back: Strength {
            base: [200., 320., 2000.][star],
            bonus: 0.,
        },
        base_correction: 0.5,
        eidolons: build.eidolons,
        ..Default::default()
    });
    m.automatic_allies.insert(PT.into());
    m.base_speed.insert(PT.into(), build.stats.speed);
    m.base_attack.insert(PT.into(), 582.12 + 370.44);
    m.base_defense.insert(PT.into(), 776.16 + 529.2);
    m.element_profiles.insert(
        PT.into(),
        ElementProfile {
            damage_bonus: Element::ALL.into_iter().map(|e| (e, 0.)).collect(),
            resistance: Element::ALL
                .into_iter()
                .map(|e| (e, build.stats.resistance))
                .collect(),
        },
    );
    for enemy in scene.waves.iter().flatten() {
        let profile = m
            .element_profiles
            .entry(enemy.id.clone())
            .or_insert_with(|| ElementProfile {
                damage_bonus: BTreeMap::new(),
                resistance: BTreeMap::new(),
            });
        for element in Element::ALL {
            profile
                .resistance
                .entry(element)
                .or_insert(enemy.stats.resistance);
        }
    }
    i
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    path: ImbibitorLunaePath,
    build: Option<&TwinDragonsBuild>,
    elements: &mut BTreeMap<String, Element>,
    scores: &BTreeMap<String, AllyScore>,
) -> Result<(), String> {
    let default_build;
    let build = match build {
        Some(build) => build,
        None => {
            default_build = TwinDragonsBuild::default();
            &default_build
        }
    };
    if !(1..=3).contains(&input.stars)
        || build.eidolons > 6
        || !build.level_base_attack.is_finite()
        || build.level_base_attack <= 0.
        || build.equipment.len() > usize::from(input.stars)
    {
        return Err(
            "invalid twin dragons stars, rank, level base attack or equipment count".into(),
        );
    }
    if scene.allies.iter().any(|u| u.id == PT || u.id == SPIRIT)
        || scene
            .mechanics
            .traditional_summons
            .iter()
            .any(|s| s.id == SPIRIT || s.id == PT)
        || scene.mechanics.modifier_definitions.contains_key(BOND)
    {
        return Err("duplicate twin dragons".into());
    }
    let star = usize::from(input.stars - 1);
    let summon = input.stars == 3 || path == ImbibitorLunaePath::Summon;
    let healing = input.stars == 3 || path == ImbibitorLunaePath::Healing;
    let rank = build.eidolons;
    let back = append_back(scene, build, star, healing);
    elements.insert(PT.into(), Element::Physical);
    // 阿哈先安装时，令使选人已持有组队元素表的副本。
    if let Some(aha) = scene.mechanics.aha.as_mut().and_then(|a| a.full.as_mut()) {
        aha.ally_elements.insert(PT.into(), Element::Physical);
    }
    for item in &build.equipment {
        (item.install)(scene, back, item.id)?;
        (item.install)(scene, index, item.id)?;
    }

    let stats = &scene.allies[back].stats;
    let bonus = if healing {
        [1600., 2400., 6000.][star]
    } else {
        0.
    };
    let skill_ratio = [0.44, 0.66, 0.88][star];
    let skill_flat = [600., 900., 1200.][star] + bonus;
    let strength = [0.8, 1., 1.2][star];
    let cap = 3. * (stats.attack * skill_ratio + skill_flat) * strength * (1. + stats.shield_bonus);
    let shield = |ratio, flat, factor| Effect::LayeredShield {
        key: 141402,
        mode: ShieldMode::Stack,
        amount: mul(
            plus(
                mul(
                    Expr::Attribute {
                        stat: Attribute::Attack,
                        read: Read::Total,
                    },
                    ratio,
                ),
                flat,
            ),
            strength * factor,
        ),
        max_total: cap,
        duration_turns: 3,
        target: ContextTarget,
    };
    let spirit_shield = shield(
        [0.21, 0.315, 0.42][star],
        [300., 450., 600.][star] + bonus,
        if rank >= 2 { 2. } else { 1. },
    );
    let mut spirit_stats = stats.clone();
    spirit_stats.speed = [220., 280., 340.][star];
    let spirit_action = spirit(scene, elements, spirit_shield, [1., 2., 4.][star], rank);
    scene.allies[back]
        .actions
        .push(skill(shield(skill_ratio, skill_flat, 1.)));
    let m = &mut scene.mechanics;
    m.traditional_summons.push(TraditionalSummon {
        id: SPIRIT.into(),
        owner: PT.into(),
        stats: spirit_stats,
        action: spirit_action,
    });
    m.modifier_definitions
        .insert(BOND.into(), companion_bond([0.15, 0.2, 0.3][star], rank));
    let vars = m.dynamic_values.entry(PT.into()).or_default();
    vars.insert(CHARGE.into(), 8.);
    for (id, score) in scores {
        vars.insert(target_score_key(id), score.damage_carry);
    }
    if scores.is_empty() {
        vars.insert(target_score_key(&input.owner), 1.);
    }

    // 第一次战技才建立龙灵的行动轴。龙灵收尾后重排，腾荒再次战技保留当前进度。
    let mut first = listen(BattleEvent::ActionEnd, PT, Some(SKILL), vec![deploy()]);
    first.uses = 1;
    m.triggers.push(first);
    m.triggers.push(listen(
        BattleEvent::ActionEnd,
        PT,
        Some(SPIRIT),
        vec![deploy()],
    ));
    m.triggers.push(Trigger {
        subject: None,
        ..listen(
            BattleEvent::AfterAttack,
            PT,
            None,
            vec![when(has_bond(Target::EventSource), vec![advance(0.15)])],
        )
    });

    if rank >= 1 {
        let mut effects = vec![Effect::SkillPoints { amount: n(1.) }];
        if rank >= 2 {
            effects.push(advance(1.));
        }
        m.triggers.push(listen(
            BattleEvent::ActionEnd,
            &input.owner,
            None,
            vec![when(
                Condition::ActionKind {
                    kind: ActionKind::Ultimate,
                },
                effects,
            )],
        ));
    }
    let damage = 15. * build.level_base_attack * if summon { [2., 3., 6.][star] } else { 1. };
    let shield = 0.3 * if summon { [1.25, 1.35, 1.5][star] } else { 1. };
    // 引擎的传统召唤物 ActionEnd 以主人为主体，龙灵和腾荒共用一次 +1。
    for (subject, points) in [(&*input.owner, 2.), (PT, 1.)] {
        m.triggers.push(listen(
            BattleEvent::ActionEnd,
            subject,
            None,
            charge(points, damage, shield),
        ));
    }
    Ok(())
}
