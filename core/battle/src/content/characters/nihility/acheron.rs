//! 黄泉 1308。4.8.0 @1d1c113d0 AvatarSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig、
//! AvatarExRankConfig 130801 与 Avatar_Acheron_00_Ability。
mod generated_ai;
pub(crate) mod resources;
pub(crate) mod ultimate;

use crate::{
    content::characters::{
        attack_damage, n, skill_growth_steps,
        support::{grant, has},
    },
    content::prelude::*,
    elements::Element,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("acheron.basic");
const SKILL: ActionKey = ActionKey::new("acheron.skill");
const ULTIMATE: ActionKey = ActionKey::new("acheron.ultimate");
const FOLLOW: ActionKey = ActionKey::new("acheron.follow");
const USED: VariableKey = VariableKey::new(7, "acheron.follow_used");
const TECH: VariableKey = VariableKey::new(6, "acheron.technique");
const PASSIVE: ModifierKey = ModifierKey::new("acheron.passive");
const E4: ModifierKey = ModifierKey::new("acheron.e4");

fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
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
    let mut effects = vec![attack_damage(Element::Thunder, target, ty, n(ratio))];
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
    action(BASIC, ActionKind::Basic, direct(b, hits))
}

fn skill(b: &CharacterBuild, abyss: f64) -> Action {
    let growth = skill_growth_steps(b.levels.skill + 2 * u8::from(b.eidolons >= 5));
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
    action(SKILL, ActionKind::Skill, effects)
}

fn pursuit(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, abyss: f64) -> Action {
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(b.owner, BattleEvent::TurnStart, vec![USED.set(n(0.))])
    });
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::AttackCompleted,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::TeammateAttackHitModifier {
                        id: resources::KNOT.into(),
                    },
                    Condition::Compare {
                        left: USED.read_or(0.),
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
    // ExRank01_Insert_Phase02 7437 起。只有群攻段设置 StanceValue。
    let mut hits = hit(b, AllEnemies, AttackType::Insert, 3. * abyss, 10.);
    hits.push(Effect::Repeat {
        count: n(6.),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: hit(b, ContextTarget, AttackType::Insert, 0.8 * abyss, 0.),
        }],
    });
    // 4.8 在 Insert_SelectTarget 进入追击时计次，申请被取消时仍可再次触发。
    let mut effects = vec![
        USED.set(n(1.)),
        as_ultimate(AttackType::Insert, hits),
        Effect::AttackFinish,
    ];
    effects.extend(resources::gain_highest(b, 1.));
    action(FOLLOW, ActionKind::FollowUp, effects)
}

fn abyss(scene: &CharacterSetup<'_>, team: &Team, b: &CharacterBuild, include_back: bool) -> f64 {
    if !b.traces.b2 {
        return 1.;
    }
    let others = scene
        .participants()
        .filter(|(i, unit)| {
            *i != scene.index()
                && team.paths.get(&unit.id) == Some(&CharacterPath::Nihility)
                && (include_back || scene.ally_row(*i) == BattleRow::Front)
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
        lifetime: None,
    }
}

fn install_modifiers(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let conflict = |id: &str| format!("conflicting Acheron modifier {id}");
    let mut definitions = ultimate::modifiers(b);
    definitions.insert(resources::KNOT, definition(vec![], 9));
    for (id, modifier) in definitions {
        scene
            .register_modifier(id.name(), modifier, None)
            .map_err(conflict)?;
    }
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
        scene
            .register_modifier(PASSIVE.name(), definition(properties, 1), None)
            .map_err(conflict)?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![grant(PASSIVE, SelfUnit)],
        );
    }
    if b.eidolons >= 4 {
        scene
            .register_modifier(
                E4.name(),
                definition(
                    vec![PropertyChange {
                        property: Property::UltimateVulnerability,
                        value: n(0.08),
                    }],
                    1,
                ),
                Some(StatusRule {
                    kind: StatusKind::Debuff,
                    dispellable: false,
                    chance: None,
                }),
            )
            .map_err(conflict)?;
        let vulnerability = || {
            vec![Effect::WithTargets {
                selection: TargetSelection::new(TargetSide::Opposing),
                effects: vec![Effect::Conditional {
                    condition: has(E4, ContextTarget),
                    then_effects: vec![],
                    else_effects: vec![grant(E4, ContextTarget)],
                }],
            }]
        };
        scene.add_wave_opening(priority::EnterBattle::CharacterBuff, vulnerability());
        for event in [BattleEvent::EnemyReinforced, BattleEvent::EnemyPhaseChanged] {
            scene.add_trigger(Trigger::new(b.owner, event, vulnerability()));
        }
    }
    Ok(())
}

fn technique(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Effect {
    let mut opening = vec![TECH.set(n(1.))];
    opening.extend(hit(b, AllEnemies, AttackType::Maze, 2., 20.));
    opening.push(Effect::AttackFinish);
    scene.add_wave_opening(
        priority::EnterBattle::CharacterDamage,
        resources::technique(b, opening),
    );
    resources::when_positive(
        TECH.read_or(0.),
        vec![
            TECH.set(n(0.)),
            Effect::Conditional {
                condition: Condition::HasSelectableEnemy,
                then_effects: vec![Effect::WithEnemyTargets {
                    selection: EnemyTargetSelection::RandomUniform,
                    effects: resources::gain(b, ContextTarget, 1.),
                }],
                else_effects: resources::gain_highest(b, 1.),
            },
        ],
    )
}

// Skill01/02 比较负面数量和集真赤，Skill03 和后续每一斩使用不同生命权重。
fn automatic(scene: &mut CharacterSetup<'_>) {
    for (action, weights, source) in [
        (
            BASIC,
            generated_ai::BASIC_WEIGHTS,
            SingleAttackScoring::HealthWithDebuffs,
        ),
        (
            SKILL,
            generated_ai::SKILL_WEIGHTS,
            SingleAttackScoring::HealthWithDebuffs,
        ),
        (
            ULTIMATE,
            generated_ai::ULT_WEIGHTS,
            SingleAttackScoring::MidHealthWithStacks,
        ),
    ] {
        scene.prefer_enemy(action.name(), resources::KNOT.name());
        scene.register_blast(action, Element::Thunder, weights, false, source);
    }
    generated_ai::install(scene, BASIC, SKILL, ULTIMATE).segment_score = Some(BlastScoring {
        element: Element::Thunder,
        single: SingleAttackScoring::Health,
        weights: generated_ai::SEGMENT,
        prefer_lowest_hp: false,
    });
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    install_with_rules(scene, b, reg, team, &[], false)
}

pub(crate) fn install_with_rules(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    team: &Team,
    on_damage: &[Effect],
    include_back: bool,
) -> Result<(), String> {
    let multiplier = abyss(scene, team, b, include_back);
    // 初始能量指定入场残梦。溢出由行迹单独保留，三斩共用一次扣费。
    scene.register_resource(ResourceDefinition {
        initial: scene.unit().initial_energy,
        maximum: 9.,
        promoted_maximum: None,
        threshold: 9.,
        cost: Some(9.),
        dynamic_key: None,
    })?;
    scene.disable_energy();
    install_modifiers(scene, b)?;
    resources::install(scene, b)?;
    scene.declare_variable(ultimate::REMOVED)?;
    resources::listen_for_pending(scene);
    let mut ult = ultimate::action(b, on_damage, multiplier);
    if b.technique {
        scene.declare_variable(TECH)?;
        ult.effects.push(technique(scene, b));
    }
    scene.set_actions(vec![skill(b, multiplier), basic(b, multiplier), ult]);
    automatic(scene);
    if b.ex_rank {
        scene.declare_variable(USED)?;
        let follow = pursuit(scene, b, multiplier);
        scene.add_action(follow);
        scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
    }
    Ok(())
}
