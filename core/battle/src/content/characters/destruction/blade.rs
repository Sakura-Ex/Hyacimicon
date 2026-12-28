//! 4.8.0 Avatar_Advanced_Ren_00_Ability，技能 1120501–08、行迹 11205101–03、星魂 1120501–06。
mod generated_ai;
pub(crate) use crate::content::characters::skill_growth_steps as growth;
use crate::{
    content::characters::{
        n,
        support::{change as property, grant, has, when},
    },
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

pub(crate) const BASIC: ActionKey = ActionKey::new("blade.basic");
const SKILL: ActionKey = ActionKey::new("blade.skill");
pub(crate) const ULT: ActionKey = ActionKey::new("blade.ultimate");
pub(crate) const FOLLOW: ActionKey = ActionKey::new("blade.follow");
const HELL: ModifierKey = ModifierKey::new("blade.hellscape");
const LOSS: VariableKey = VariableKey::new(0, "blade.loss");
/// 本体和玩法前后台的追击监听共用同一充能槽。
pub(crate) const CHARGE: VariableKey = VariableKey::new(1, "blade.charge");
const CHARGED: VariableKey = VariableKey::new(2, "blade.charged_this_attack");
const E4: ModifierKey = ModifierKey::new("blade.e4");
const TRACES: ModifierKey = ModifierKey::new("blade.traces");

fn mul(value: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: value.into(),
        right: n(factor).into(),
    }
}
fn plus(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
pub(crate) fn consume(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 1.,
        target: SelfUnit,
    }
}

pub(crate) fn loss() -> Expr {
    LOSS.read()
}
pub(crate) fn reset_loss() -> Effect {
    LOSS.set(n(0.))
}

// 保留原始累计值，施放时按当时的上限截取。生命上限变化会改变可计入的部分。
fn capped_loss() -> Expr {
    Expr::Minimum {
        left: loss().into(),
        right: mul(Expr::MaxHp, 0.9).into(),
    }
}
fn e1(input: &CharacterBuild) -> Expr {
    if input.eidolons >= 1 {
        mul(capped_loss(), 1.5)
    } else {
        n(0.)
    }
}

pub(crate) fn hit(
    input: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    flat: Expr,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat,
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Wind,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

pub(crate) fn splash(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

fn skill() -> Action {
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![consume(0.3), grant(HELL, SelfUnit), Effect::ContinueTurn],
    }
}

fn basic(input: &CharacterBuild) -> Action {
    let level = input.levels.basic + u8::from(input.eidolons >= 5);
    let factor = 1. + 0.2 * f64::from(level - 1);
    let mut normal = vec![];
    let mut enhanced = vec![consume(0.1)];
    for _ in 0..2 {
        normal.extend(hit(
            input,
            AbilityTarget,
            AttackType::Direct,
            0.125 * factor,
            n(0.),
            5.,
        ));
        enhanced.extend(hit(
            input,
            AbilityTarget,
            AttackType::Direct,
            0.325 * factor,
            mul(e1(input), 0.5),
            10.,
        ));
    }
    enhanced.push(splash(hit(
        input,
        ContextTarget,
        AttackType::Direct,
        0.26 * factor,
        n(0.),
        10.,
    )));
    enhanced.push(Effect::AttackFinish);
    enhanced.push(Effect::RegenerateEnergy {
        amount: n(30.),
        target: SelfUnit,
    });
    normal.push(Effect::AttackFinish);
    normal.push(Effect::SkillPoints { amount: n(1.) });
    normal.push(Effect::RegenerateEnergy {
        amount: n(20.),
        target: SelfUnit,
    });
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![Effect::Conditional {
            condition: has(HELL, SelfUnit),
            then_effects: enhanced,
            else_effects: normal,
        }],
    }
}

fn ultimate(input: &CharacterBuild) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 3);
    let factor = 1. + growth(level) / 15.;
    let mut effects = vec![Effect::SetHpFraction {
        fraction: 0.5,
        target: SelfUnit,
    }];
    effects.extend(hit(
        input,
        AbilityTarget,
        AttackType::Ultimate,
        0.9 * factor,
        plus(mul(capped_loss(), 0.72 * factor), e1(input)),
        20.,
    ));
    effects.push(splash(hit(
        input,
        ContextTarget,
        AttackType::Ultimate,
        0.36 * factor,
        mul(capped_loss(), 0.36 * factor),
        20.,
    )));
    effects.push(Effect::ResetHpLoss { target: SelfUnit });
    effects.push(if input.traces.b1 {
        LOSS.set(mul(capped_loss(), 0.5))
    } else {
        reset_loss()
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 130.,
        energy_gain: 5.,
        effects,
    }
}

fn follow_bonus(input: &CharacterBuild) -> Vec<Effect> {
    if input.traces.b3 {
        vec![Effect::RegenerateEnergy {
            amount: n(15.),
            target: SelfUnit,
        }]
    } else {
        vec![]
    }
}

fn follow(input: &CharacterBuild) -> Action {
    let level = input.levels.talent + 2 * u8::from(input.eidolons >= 3);
    let ratio = 0.65 * (1. + growth(level) / 10.) + if input.eidolons >= 6 { 0.5 } else { 0. };
    let mut effects = vec![];
    for weight in [0.33, 0.33, 0.34] {
        effects.extend(hit(
            input,
            AllEnemies,
            AttackType::Insert,
            ratio * weight,
            n(0.),
            10. * weight,
        ));
    }
    effects.extend([
        Effect::AttackFinish,
        Effect::Heal {
            scale: Scale::MaxHp,
            ratio: 0.25,
            flat: 0.,
            target: SelfUnit,
        },
    ]);
    effects.extend(follow_bonus(input));
    effects.push(CHARGE.set(n(0.)));
    Action {
        id: FOLLOW.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 10.,
        effects,
    }
}

/// 满充能追击由持续条件维护，免费追击仍逐次响应低血量事件。
pub(crate) fn charged_watch(
    limit: f64,
    action: ActionKey,
) -> (Condition, crate::content::prelude::PersistentResponse) {
    (
        charge_ready(limit),
        crate::content::prelude::PersistentResponse::FollowUp {
            action: action.into(),
        },
    )
}

fn charge_ready(limit: f64) -> Condition {
    Condition::Compare {
        left: CHARGE.read(),
        comparison: Comparison::GreaterEqual,
        right: n(limit),
    }
}

/// 本体与玩法共用的满充能检查。动作成功执行后才清空充能。
pub(crate) fn request_charged_follow(limit: f64, action: ActionKey) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                charge_ready(limit),
                Condition::CanFollowUp,
                Condition::HasSelectableEnemy,
            ],
        },
        vec![Effect::RequestUniqueFollowUp {
            action: action.into(),
            inherit_primary: false,
        }],
    )
}

fn charge(limit: f64) -> Effect {
    let gain = when(
        Condition::Compare {
            left: CHARGE.read(),
            comparison: Comparison::Less,
            right: n(limit),
        },
        vec![
            CHARGE.set(plus(CHARGE.read(), n(1.))),
            request_charged_follow(limit, FOLLOW),
        ],
    );
    // 一次攻击可含多段，同一动作也可连续发起多次攻击。耗血和持续伤害各自结算。
    Effect::Conditional {
        condition: Condition::Any {
            conditions: vec![
                Condition::EventFlag {
                    flag: EventFlag::HpConsumption,
                },
                Condition::HitAttackType {
                    attack_type: AttackType::Dot,
                },
            ],
        },
        then_effects: vec![gain.clone()],
        else_effects: vec![when(
            Condition::Compare {
                left: CHARGED.read(),
                comparison: Comparison::Equal,
                right: n(0.),
            },
            vec![CHARGED.set(n(1.)), gain],
        )],
    }
}
fn hp_loss(input: &CharacterBuild, limit: Option<f64>) -> Vec<Effect> {
    let lost = Expr::Event {
        field: EventValue::HpLoss,
    };
    let mut effects = vec![LOSS.set(plus(loss(), lost.clone()))];
    if input.eidolons >= 4 {
        let hp = Expr::TargetHealth {
            target: SelfUnit,
            field: TargetHealthField::Hp,
        };
        let half = mul(Expr::MaxHp, 0.5);
        effects.push(when(
            Condition::All {
                conditions: vec![
                    Condition::Compare {
                        left: hp.clone(),
                        comparison: Comparison::LessEqual,
                        right: half.clone(),
                    },
                    Condition::Compare {
                        left: plus(hp, lost),
                        comparison: Comparison::Greater,
                        right: half,
                    },
                ],
            },
            vec![grant(E4, SelfUnit)],
        ));
    }
    if let Some(limit) = limit {
        effects.push(charge(limit));
    }
    effects
}

pub(crate) fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    turns: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks,
                stack_mode: StackMode::AddBySource,
                lifetime: turns.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
            },
            None,
        )
        .map_err(|id| format!("conflicting Blade modifier {id:?}"))
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    replacement: bool,
) -> Result<(), String> {
    let owner = scene.owner();
    scene.set_variable(LOSS, 0.)?;
    scene.set_variable(CHARGE, 0.)?;
    if !replacement {
        scene.set_variable(CHARGED, 0.)?;
    }
    let level = input.levels.skill + 2 * u8::from(input.eidolons >= 5);
    let mut hell = vec![
        property(Property::DamageBonus, 0.12 + 0.028 * growth(level)),
        property(Property::TauntRatio, 10.),
        property(Property::Restrict(Permission::Skill), 1.),
    ];
    if input.eidolons >= 2 {
        hell.push(property(Property::Bonus(Attribute::CritRate), 0.15));
    }
    register(scene, HELL, hell, 1, Some(3))?;
    if input.eidolons >= 4 {
        register(
            scene,
            E4,
            vec![property(Property::MaxHpRatio, 0.2)],
            2,
            None,
        )?;
    }
    let limit = (!replacement).then_some(if input.eidolons >= 6 { 4. } else { 5. });
    let trigger = |event, subject, effects| Trigger {
        subject,
        ..Trigger::new(owner, event, effects)
    };
    scene.add_trigger(trigger(
        BattleEvent::HpLost,
        Some(owner.into()),
        hp_loss(input, limit),
    ));
    let mut opening = vec![];
    let mut traces = vec![];
    if input.traces.b2 {
        traces.push(property(
            Property::Bonus(Attribute::IncomingHealingBonus),
            0.2,
        ));
        scene.add_trigger(trigger(
            BattleEvent::Heal,
            None,
            vec![when(
                Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                },
                vec![LOSS.set(plus(
                    loss(),
                    mul(
                        Expr::Event {
                            field: EventValue::Healing,
                        },
                        0.25,
                    ),
                ))],
            )],
        ));
    }
    if input.traces.b3 {
        traces.push(property(Property::InsertDamageBonus, 0.2));
    }
    if !traces.is_empty() {
        register(scene, TRACES, traces, 1, None)?;
        opening.push(grant(TRACES, SelfUnit));
        scene.add_trigger(trigger(
            BattleEvent::Revive,
            Some(owner.into()),
            vec![grant(TRACES, SelfUnit)],
        ));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if input.technique {
        let mut technique = vec![consume(0.2)];
        technique.extend(hit(input, AllEnemies, AttackType::Maze, 0.4, n(0.), 0.));
        technique.push(Effect::AttackFinish);
        scene.add_opening(priority::EnterBattle::CharacterDamage, technique);
    }
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    generated_ai::install(scene, BASIC, SKILL, ULT, Element::Wind).health_stance = Some((
        SKILL.into(),
        BASIC.into(),
        HELL.into(),
        BlastScoring {
            element: Element::Wind,
            single: SingleAttackScoring::Health,
            weights: generated_ai::ENHANCED_WEIGHTS,
            prefer_lowest_hp: false,
        },
    ));
    let mut actions = vec![skill(), basic(input)];
    if let Some(limit) = limit {
        actions.extend([ultimate(input), follow(input)]);
        scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
        for event in [
            BattleEvent::BeforeBeingAttacked,
            BattleEvent::AfterBeingAttacked,
        ] {
            scene.add_trigger(trigger(event, Some(owner.into()), vec![CHARGED.set(n(0.))]));
        }
        let (condition, response) = charged_watch(limit, FOLLOW);
        scene.add_persistent_listener(condition, response);
        scene.add_trigger(trigger(
            BattleEvent::Death,
            Some(owner.into()),
            vec![CHARGE.set(n(0.)), reset_loss()],
        ));
    }
    scene.set_actions(actions);
    Ok(())
}
