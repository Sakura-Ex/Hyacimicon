//! 4.7 Avatar_Advanced_Ren_00_Ability，技能 1120501–08、行迹 11205101–03、星魂 1120501–06。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const HELL: &str = "blade.hellscape";
const LOSS: &str = "blade.loss";
const CHARGE: &str = "blade.charge";
const CHARGED: &str = "blade.charged_this_attack";
const FOLLOW: &str = "blade.follow";
const E4: &str = "blade.e4";
const TRACES: &str = "blade.traces";

pub(crate) fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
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
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn apply(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target: SelfUnit,
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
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
    var(LOSS)
}
pub(crate) fn reset_loss() -> Effect {
    set(LOSS, n(0.))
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
        id: "blade.skill".into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![consume(0.3), apply(HELL), Effect::ContinueTurn],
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
        id: "blade.basic".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: HELL.into(),
                target: SelfUnit,
            },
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
        set(LOSS, mul(capped_loss(), 0.5))
    } else {
        reset_loss()
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: "blade.ultimate".into(),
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
    effects.push(set(CHARGE, n(0.)));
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

fn request_follow(limit: f64) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                Condition::Compare {
                    left: var(CHARGE),
                    comparison: Comparison::Equal,
                    right: n(limit),
                },
                Condition::CanFollowUp,
                Condition::HasSelectableEnemy,
            ],
        },
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    )
}

fn charge(limit: f64) -> Effect {
    let gain = when(
        Condition::Compare {
            left: var(CHARGE),
            comparison: Comparison::Less,
            right: n(limit),
        },
        vec![set(CHARGE, plus(var(CHARGE), n(1.))), request_follow(limit)],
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
                left: var(CHARGED),
                comparison: Comparison::Equal,
                right: n(0.),
            },
            vec![set(CHARGED, n(1.)), gain],
        )],
    }
}
fn hp_loss(input: &CharacterBuild, limit: Option<f64>) -> Vec<Effect> {
    let lost = Expr::Event {
        field: EventValue::HpLoss,
    };
    let mut effects = vec![set(LOSS, plus(loss(), lost.clone()))];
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
            vec![apply(E4)],
        ));
    }
    if let Some(limit) = limit {
        effects.push(charge(limit));
    }
    effects
}

fn property(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn register(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    turns: Option<u32>,
) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Blade modifier {id:?}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            max_stacks,
            stack_mode: StackMode::AddBySource,
            burn_ratio: None,
            lifetime: turns.map(|ticks| Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks,
            }),
        },
    );
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    replacement: bool,
) -> Result<(), String> {
    let owner = &input.owner;
    let m = &mut scene.mechanics;
    let values = m.dynamic_values.entry(owner.clone()).or_default();
    if values.contains_key(LOSS)
        || (!replacement && (values.contains_key(CHARGE) || values.contains_key(CHARGED)))
    {
        return Err(format!("conflicting Blade counters for {owner:?}"));
    }
    values.insert(LOSS.into(), 0.);
    if !replacement {
        values.insert(CHARGE.into(), 0.);
        values.insert(CHARGED.into(), 0.);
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
    register(m, HELL, hell, 1, Some(3))?;
    if input.eidolons >= 4 {
        register(m, E4, vec![property(Property::MaxHpRatio, 0.2)], 2, None)?;
    }
    let limit = (!replacement).then_some(if input.eidolons >= 6 { 4. } else { 5. });
    let trigger = |event, subject, effects| Trigger {
        owner: owner.clone(),
        event,
        subject,
        effects,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
    };
    m.triggers.push(trigger(
        BattleEvent::HpLost,
        Some(owner.clone()),
        hp_loss(input, limit),
    ));
    let mut opening = vec![];
    let mut traces = vec![];
    if input.traces.b2 {
        traces.push(property(
            Property::Bonus(Attribute::IncomingHealingBonus),
            0.2,
        ));
        m.triggers.push(trigger(
            BattleEvent::Heal,
            None,
            vec![when(
                Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                },
                vec![set(
                    LOSS,
                    plus(
                        loss(),
                        mul(
                            Expr::Event {
                                field: EventValue::Healing,
                            },
                            0.25,
                        ),
                    ),
                )],
            )],
        ));
    }
    if input.traces.b3 {
        traces.push(property(Property::InsertDamageBonus, 0.2));
    }
    if !traces.is_empty() {
        register(m, TRACES, traces, 1, None)?;
        opening.push(apply(TRACES));
        m.triggers.push(trigger(
            BattleEvent::Revive,
            Some(owner.clone()),
            vec![apply(TRACES)],
        ));
    }
    if input.technique {
        opening.push(consume(0.2));
        opening.extend(hit(input, AllEnemies, AttackType::Maze, 0.4, n(0.), 0.));
        opening.push(Effect::AttackFinish);
    }
    if !opening.is_empty() {
        m.triggers
            .push(trigger(BattleEvent::BattleStart, None, opening));
    }
    let mut actions = vec![skill(), basic(input)];
    if let Some(limit) = limit {
        actions.extend([ultimate(input), follow(input)]);
        for event in [
            BattleEvent::BeforeBeingAttacked,
            BattleEvent::AfterBeingAttacked,
        ] {
            m.triggers.push(trigger(
                event,
                Some(owner.clone()),
                vec![set(CHARGED, n(0.))],
            ));
        }
        for event in [
            BattleEvent::TurnStart,
            BattleEvent::WaveStart,
            BattleEvent::ActionEnd,
        ] {
            m.triggers
                .push(trigger(event, None, vec![request_follow(limit)]));
        }
        m.triggers.push(trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![set(CHARGE, n(0.)), reset_loss()],
        ));
    }
    scene.allies[index].actions = actions;
    Ok(())
}
