//! 黄泉 1308。4.7 dfdfe3337 AvatarSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig、
//! AvatarExRankConfig 130801 与 Avatar_Acheron_00_Ability。
pub(crate) mod resources;
pub(crate) mod ultimate;

use crate::{
    elements::{DamageElement, Element},
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use resources::{n, read, set};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

pub(crate) const ACHERON_ULTIMATE: &str = "acheron.ultimate";
const FOLLOW: &str = "acheron.follow";
const USED: &str = "acheron.follow_used";
const TECH: &str = "acheron.technique";
const PASSIVE: &str = "acheron.passive";
const E4: &str = "acheron.e4";

fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_gain: 0.,
        energy_cost: 0.,
        effects,
    }
}

fn hit(b: &CharacterBuild, target: Target, ty: AttackType, ratio: f64, stance: f64) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Thunder,
        },
        attack_type: ty,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        let ignore = ty == AttackType::Maze || (ty == AttackType::Direct && b.eidolons >= 6);
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Thunder,
            ignore_weakness: if ignore { 1. } else { 0. },
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

fn as_ultimate(original: AttackType, effects: Vec<Effect>) -> Effect {
    Effect::WithAttackTypeAlias {
        original,
        regarded_as: AttackType::Ultimate,
        effects,
    }
}

fn direct(b: &CharacterBuild, hits: Vec<Effect>) -> Vec<Effect> {
    if b.eidolons >= 6 {
        vec![as_ultimate(AttackType::Direct, hits)]
    } else {
        hits
    }
}

fn basic(b: &CharacterBuild, abyss: f64) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 3);
    let ratio = 0.5 + 0.1 * f64::from(level - 1);
    let hits = hit(b, AbilityTarget, AttackType::Direct, ratio * abyss, 10.);
    action("acheron.basic", ActionKind::Basic, direct(b, hits))
}

fn skill(b: &CharacterBuild, abyss: f64) -> Action {
    let steps = b.levels.skill + 2 * u8::from(b.eidolons >= 5) - 1;
    let growth = f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4));
    let scale = (1. + 0.1 * growth) * abyss;
    let mut effects = resources::gain(b, AbilityTarget, 1.);
    let mut hits = Vec::new();
    // Skill02 944–1702。四段各自命中主目标和左右相邻敌人。
    for part in [0.1, 0.1, 0.1, 0.7] {
        hits.extend(hit(
            b,
            AbilityTarget,
            AttackType::Direct,
            0.8 * scale * part,
            20. * part,
        ));
        hits.push(Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Splash,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: hit(
                b,
                ContextTarget,
                AttackType::Direct,
                0.3 * scale * part,
                10. * part,
            ),
        });
    }
    effects.extend(direct(b, hits));
    action("acheron.skill", ActionKind::Skill, effects)
}

fn trigger(b: &CharacterBuild, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: b.owner.clone(),
        subject: (event == BattleEvent::TurnStart).then(|| b.owner.clone()),
        event,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn pursuit(m: &mut Mechanics, b: &CharacterBuild, abyss: f64) -> Action {
    m.triggers.push(trigger(
        b,
        BattleEvent::TurnStart,
        vec![set(SelfUnit, USED, n(0.))],
    ));
    m.triggers.push(trigger(
        b,
        BattleEvent::AttackCompleted,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::TeammateAttackHitModifier {
                        id: resources::KNOT.into(),
                    },
                    Condition::Compare {
                        left: read(SelfUnit, USED),
                        comparison: Comparison::Equal,
                        right: n(0.),
                    },
                ],
            },
            then_effects: vec![Effect::RequestUniqueFollowUp {
                action: FOLLOW.into(),
                inherit_primary: false,
            }],
            else_effects: vec![],
        }],
    ));
    // ExRank01_Insert_Phase02 7417–7610。只有群攻段设置 StanceValue。
    let mut hits = hit(b, AllEnemies, AttackType::Insert, 3. * abyss, 10.);
    hits.push(Effect::Repeat {
        count: n(6.),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: hit(b, ContextTarget, AttackType::Insert, 0.8 * abyss, 0.),
        }],
    });
    let mut effects = vec![
        set(SelfUnit, USED, n(1.)),
        as_ultimate(AttackType::Insert, hits),
        Effect::AttackFinish,
    ];
    effects.extend(resources::gain_highest(b, 1.));
    action(FOLLOW, ActionKind::FollowUp, effects)
}

fn abyss(scene: &Scenario, team: &Team, b: &CharacterBuild, include_back: bool) -> f64 {
    if !b.traces.b2 {
        return 1.;
    }
    let others = scene
        .allies
        .iter()
        .enumerate()
        .filter(|(i, unit)| {
            unit.id != b.owner
                && team.paths.get(&unit.id) == Some(&CharacterPath::Nihility)
                && (include_back || scene.mechanics.ally_row(*i) == BattleRow::Front)
        })
        .count();
    // PointB2 先扣除自身，至少有一名其他虚无角色时才检查二魂。
    match others {
        0 => 1.,
        1 if b.eidolons < 2 => 1.15,
        _ => 1.6,
    }
}

fn definition(properties: Vec<PropertyChange>, max_stacks: u32) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks,
        burn_ratio: None,
        lifetime: None,
    }
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn eidolons(m: &mut Mechanics, b: &CharacterBuild) {
    if b.eidolons >= 1 {
        let mut properties = vec![PropertyChange {
            property: Property::CritRateAgainstDebuffed,
            value: n(0.18),
        }];
        if b.eidolons >= 6 {
            properties.push(PropertyChange {
                property: Property::UltimateResistancePenetration,
                value: n(0.2),
            });
        }
        m.modifier_definitions
            .insert(PASSIVE.into(), definition(properties, 1));
        m.triggers.push(trigger(
            b,
            BattleEvent::BattleStart,
            vec![apply(PASSIVE, SelfUnit)],
        ));
    }
    if b.eidolons >= 4 {
        m.modifier_definitions.insert(
            E4.into(),
            definition(
                vec![PropertyChange {
                    property: Property::UltimateVulnerability,
                    value: n(0.08),
                }],
                1,
            ),
        );
        m.status_rules.insert(
            E4.into(),
            StatusRule {
                kind: StatusKind::Debuff,
                dispellable: false,
                chance: None,
            },
        );
        for event in [
            BattleEvent::BattleStart,
            BattleEvent::WaveStart,
            BattleEvent::EnemyReinforced,
            BattleEvent::EnemyPhaseChanged,
        ] {
            m.triggers.push(trigger(
                b,
                event,
                vec![Effect::WithTargets {
                    selection: TargetSelection::new(TargetSide::Opposing),
                    effects: vec![Effect::Conditional {
                        condition: Condition::HasModifier {
                            id: E4.into(),
                            target: ContextTarget,
                        },
                        then_effects: vec![],
                        else_effects: vec![apply(E4, ContextTarget)],
                    }],
                }],
            ));
        }
    }
}

fn technique(m: &mut Mechanics, b: &CharacterBuild, ult: &mut Action) {
    let mut opening = vec![set(SelfUnit, TECH, n(1.))];
    opening.extend(hit(b, AllEnemies, AttackType::Maze, 2., 20.));
    opening.push(Effect::AttackFinish);
    m.triggers.push(trigger(
        b,
        BattleEvent::WaveStart,
        resources::technique(b, opening),
    ));
    ult.effects.push(resources::when_positive(
        read(SelfUnit, TECH),
        vec![
            set(SelfUnit, TECH, n(0.)),
            Effect::Conditional {
                condition: Condition::HasSelectableEnemy,
                then_effects: vec![Effect::WithEnemyTargets {
                    selection: EnemyTargetSelection::RandomUniform,
                    effects: resources::gain(b, ContextTarget, 1.),
                }],
                else_effects: resources::gain_highest(b, 1.),
            },
        ],
    ));
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    install_with_rules(scene, index, b, reg, team, &[], false)
}

pub(crate) fn install_with_rules(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &mut Team,
    on_damage: &[Effect],
    include_back: bool,
) -> Result<(), String> {
    let multiplier = abyss(scene, team, b, include_back);
    let unit = &mut scene.allies[index];
    let m = &mut scene.mechanics;
    if m.ultimate_resources.contains_key(&b.owner) {
        return Err(format!("conflicting Acheron resource for {:?}", b.owner));
    }
    // 注册表允许组装时指定初始残梦。安装后普通能量槽为空，终结技由专属资源付款。
    m.ultimate_resources.insert(
        b.owner.clone(),
        UltimateResource {
            initial: b.initial_energy.unwrap_or(0.),
            maximum: 9.,
            cost: 9.,
        },
    );
    unit.initial_energy = 0.;
    unit.max_energy = 0.;
    let mut definitions = ultimate::modifiers(b);
    definitions.insert(resources::KNOT.into(), definition(vec![], 9));
    for id in definitions.keys().map(String::as_str).chain([PASSIVE, E4]) {
        if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
            return Err(format!("conflicting Acheron modifier {id}"));
        }
    }
    m.modifier_definitions.extend(definitions);
    eidolons(m, b);
    m.triggers.extend(resources::triggers(b));
    let mut ult = ultimate::action(b, on_damage, multiplier);
    if b.technique {
        technique(m, b, &mut ult);
    }
    unit.actions = vec![skill(b, multiplier), basic(b, multiplier), ult];
    if b.ex_rank {
        unit.actions.push(pursuit(m, b, multiplier));
    }
    Ok(())
}
