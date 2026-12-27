//! 4.8.0 TurnBasedGameData@1d1c113d0，AvatarSkillConfig 1415、AvatarServantSkillConfig 11415。
//! Avatar_Cyrene_00_Ability 与 Servant_CyreneServant_00_Ability。
pub(crate) mod blessings;
mod demiurge;
mod generated_ai;
mod talent;

use crate::{
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use std::collections::BTreeMap;
use Target::{
    AbilityTarget, AllEnemies, ContextTarget, EventSource, EventTarget, MemospriteOwner,
    OwnedMemosprite, SelfUnit,
};

pub(crate) const BASE_ID: u32 = 1415;
pub(crate) const BASIC: ActionKey = ActionKey::new("cyrene.basic");
pub(crate) const ENHANCED_BASIC: ActionKey = ActionKey::new("cyrene.enhanced_basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("cyrene.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("cyrene.ultimate");
pub(crate) const MEMO_SKILL: ActionKey = ActionKey::new("cyrene.memo_skill");
pub(crate) const MEMO_ULTIMATE: ActionKey = ActionKey::new("cyrene.memo_ultimate");
pub(crate) const STORY_ATTACK: ActionKey = ActionKey::new("cyrene.story_attack");
pub(crate) const FIELD: ModifierKey = ModifierKey::new("cyrene.field");
pub(crate) const RIPPLE: ModifierKey = ModifierKey::new("cyrene.ripple");
const STORIES: ModifierKey = ModifierKey::new("cyrene.stories");
const CONTRIBUTORS: VariableKey = VariableKey::new(4, "cyrene.contributors");
const BLESSED: VariableKey = VariableKey::new(5, "cyrene.blessed_count");
const DANCES: ModifierKey = ModifierKey::new("cyrene.dances");
const DEF_DOWN: ModifierKey = ModifierKey::new("cyrene.def_down");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn mul(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}
// 修饰符层数按施加来源筛选。主人和忆灵共同读写的计数统一放在主人身上。
fn stacks(id: ModifierKey, target: Target) -> Expr {
    Expr::ModifierStacks {
        id: id.into(),
        target,
    }
}
fn at_least(left: Expr, value: f64) -> Condition {
    Condition::Compare {
        left,
        comparison: Comparison::GreaterEqual,
        right: n(value),
    }
}
fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
fn select(area: TargetArea, exclude_self: bool, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            exclude_self,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}
fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    max_stacks: u32,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                max_stacks,
                properties,
                lifetime: (id == DEF_DOWN).then_some(Lifetime {
                    event: BattleEvent::MemospriteExit,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                stack_mode: if max_stacks > 1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
            },
            None,
        )
        .map_err(|id| format!("conflicting Cyrene modifier {id}"))
}
fn listen(
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event,
        subject: subject.map(Into::into),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects,
    });
}

fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: u8::from(id == SKILL),
        sp_gain: u8::from(id == BASIC),
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

fn hit(input: &CharacterBuild, target: Target, ratio: Expr, toughness: f64) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: toughness,
            element: Element::Ice,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

// 首次解锁时净化。后续终结技沿用同一追忆池并保留溢出。
pub(crate) fn gain(amount: f64) -> Vec<Effect> {
    let resource = Expr::TargetUltimateResource { target: SelfUnit };
    let mut effects = vec![Effect::UltimateResource {
        target: SelfUnit,
        amount: n(amount),
    }];
    effects.push(when(
        Condition::All {
            conditions: vec![
                not(has(RIPPLE, SelfUnit)),
                at_least(resource, 24.),
                not(has(talent::CLEANSED, SelfUnit)),
            ],
        },
        vec![
            apply(talent::CLEANSED, SelfUnit),
            Effect::Dispel {
                kind: StatusKind::Debuff,
                count: None,
                target: SelfUnit,
            },
        ],
    ));
    effects
}

fn ultimate(input: &CharacterBuild, id: UnitId) -> Action {
    let mut first = vec![
        Effect::SummonMemosprite { id },
        apply(STORIES, OwnedMemosprite),
        select(
            TargetArea::RosterRow(BattleRow::Front),
            true,
            vec![Effect::ActivateUltimate {
                target: ContextTarget,
            }],
        ),
        apply(RIPPLE, SelfUnit),
        apply(FIELD, SelfUnit),
    ];
    if input.eidolons >= 6 {
        first.push(Effect::Advance {
            target: Target::AllAllies,
            fraction: 1.,
        });
    }
    action(
        ULTIMATE,
        ActionKind::Ultimate,
        vec![
            when(not(has(RIPPLE, SelfUnit)), first),
            Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: None,
                target: OwnedMemosprite,
            },
            apply(STORIES, OwnedMemosprite),
            when(
                at_least(stacks(STORIES, OwnedMemosprite), 3.),
                vec![
                    remove(STORIES, OwnedMemosprite),
                    Effect::Request {
                        kind: RequestKind::ExtraTurn,
                        action: Some(STORY_ATTACK.into()),
                        target: OwnedMemosprite,
                    },
                ],
            ),
        ],
    )
}

pub(crate) struct Field {
    pub base_ratio: f64,
    pub include_back: bool,
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    install_with_field(
        scene,
        input,
        team,
        Field {
            base_ratio: 0.12,
            include_back: false,
        },
    )
}

pub(crate) fn install_with_field(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
    field: Field,
) -> Result<(), String> {
    scene.declare_variable(CONTRIBUTORS)?;
    scene.declare_variable(BLESSED)?;
    scene.after_install(blessings::link_sprites);
    let level = f64::from(4 + input.levels.basic + u8::from(input.eidolons >= 5));
    let mut basic = gain(1.);
    basic.extend(hit(input, AbilityTarget, n(0.05 * level), 10.));
    let mut enhanced = gain(3.);
    enhanced.extend(hit(input, AbilityTarget, n(0.03 * level), 5.));
    for weight in [0.3, 0.7] {
        enhanced.extend(hit(
            input,
            AllEnemies,
            n(0.03 * level * weight),
            5. * weight,
        ));
    }
    let mut skill = gain(3.);
    skill.extend(talent::open_field());
    // CompareDPT 的抽中者得 100 分，战技开启全队领域，受益者不随抽中者变化。
    generated_ai::install(scene, BASIC, SKILL, ENHANCED_BASIC, Element::Ice).team_skill = Some((
        BlastScoring {
            element: Element::Ice,
            weights: generated_ai::BASIC_PRE,
            single: SingleAttackScoring::Health,
            prefer_lowest_hp: false,
        },
        generated_ai::TEAM_POINTS,
    ));
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.set_actions(vec![
        action(SKILL, ActionKind::Skill, skill),
        action(BASIC, ActionKind::Basic, basic),
        action(ENHANCED_BASIC, ActionKind::Basic, enhanced),
        ultimate(input, scene.next_memosprite_id()),
    ]);
    if scene.has_ultimate_resource() {
        return Err(format!("conflicting Cyrene resource for {}", scene.owner()));
    }
    // 141503、141514 的 SPNeed 均为 12，首次解锁要求 24。
    scene.register_resource(ResourceDefinition::paid(
        scene.unit().initial_energy,
        27.,
        12.,
    ))?;
    scene.disable_energy();
    scene.bind_resource_form(UltimateForm {
        modifier: RIPPLE.into(),
        initial_threshold: 24.,
        enhanced_basic: ENHANCED_BASIC.into(),
    });
    talent::install(scene, input, team.base_ids(), field)?;
    blessings::install(scene, input, team)?;
    demiurge::install(scene, input, team)
}
