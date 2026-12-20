//! 4.7 S2，GridFight_Origin_300102_StageAbility 与 BattleEvent_GridFight_S2_DanHengPT_00。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use std::collections::BTreeMap;
use Target::{AllEnemies, ContextTarget, SelfUnit};

const SKILL: &str = "twin_dragons.skill";
const SPIRIT: &str = "twin_dragons.spirit";
const BOND: &str = "twin_dragons.comrade";
const CHARGE: &str = "twin_dragons.charge";

#[derive(Clone, Debug)]
pub struct TwinDragonsBuild {
    pub imbibitor: String,
    pub companion: String,
    pub level_base_attack: f64,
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

pub(crate) fn install_back(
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
    panel.front.base = [100., 160., 220.][star];
    panel.back.base = [200., 320., 2000.][star];
    panel.base_correction = 0.5;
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
    // 龙灵以主人为攻击者，附伤跟随同袍属性。同步补齐主人增伤和各波敌人的抗性。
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
    for (id, score) in &team.scores {
        vars.insert(target_score_key(id), score.damage_carry);
    }

    // 第一次战技才建立龙灵的行动轴。龙灵收尾后重排，腾荒再次战技保留当前进度。
    let mut first = listen(
        owner,
        BattleEvent::ActionEnd,
        owner,
        Some(SKILL),
        vec![deploy()],
    );
    first.uses = 1;
    m.triggers.push(first);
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
            BattleEvent::AfterAttack,
            owner,
            None,
            vec![when(has_bond(Target::EventSource), vec![advance(0.15)])],
        )
    });

    Ok(())
}

pub(crate) fn bind(
    scene: &mut Scenario,
    lineup: &[CharacterBuild],
    build: &TwinDragonsBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let front = lineup
        .iter()
        .find(|c| c.owner == build.imbibitor && c.id == 121302)
        .ok_or("expected twin dragons Imbibitor Lunae instance")?;
    let back = lineup
        .iter()
        .find(|c| c.owner == build.companion && c.id == 141402)
        .ok_or("expected twin dragons Permansor Terrae instance")?;
    let owner = back.owner.as_str();
    let rank = back.eidolons;
    let star = usize::from(front.stars - 1);
    let summon = team.imbibitor_lunae.contains(&ImbibitorLunaePath::Summon);
    let damage = 15. * build.level_base_attack * if summon { [2., 3., 6.][star] } else { 1. };
    if !damage.is_finite() || damage <= 0. {
        return Err("invalid twin dragons level base attack".into());
    }
    let m = &mut scene.mechanics;
    let vars = m.dynamic_values.entry(owner.into()).or_default();
    if vars.insert(CHARGE.into(), 8.).is_some() {
        return Err("conflicting twin dragons charge".into());
    }
    if team.scores.is_empty() {
        vars.insert(target_score_key(&front.owner), 1.);
    }
    if rank >= 1 {
        let mut effects = vec![Effect::SkillPoints { amount: n(1.) }];
        if rank >= 2 {
            effects.push(advance(1.));
        }
        m.triggers.push(listen(
            owner,
            BattleEvent::ActionEnd,
            &front.owner,
            None,
            vec![when(
                Condition::ActionKind {
                    kind: ActionKind::Ultimate,
                },
                effects,
            )],
        ));
    }
    let shield = 0.3 * if summon { [1.25, 1.35, 1.5][star] } else { 1. };
    // 引擎的传统召唤物 ActionEnd 以主人为主体，龙灵和腾荒共用一次 +1。
    for (subject, points) in [(front.owner.as_str(), 2.), (owner, 1.)] {
        m.triggers.push(listen(
            owner,
            BattleEvent::ActionEnd,
            subject,
            None,
            charge(points, damage, shield),
        ));
    }
    Ok(())
}
