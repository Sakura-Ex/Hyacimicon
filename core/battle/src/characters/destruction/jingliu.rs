//! 4.7 强化镜流，技能 1121201–09、行迹 11212101–03、星魂 1121201–06。
pub(crate) use super::blade::splash;
use crate::characters::skill_growth_steps as growth;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, EventSource, SelfUnit};

const FORM: &str = "jingliu.transmigration";
const MOON: &str = "jingliu.moonlight";
const SYZYGY: &str = "jingliu.syzygy";
const COUNT: &str = "jingliu.loss_count";
const TURN: &str = "jingliu.natural_turn";
const FROZEN: &str = "jingliu.frozen";
const E1: &str = "jingliu.e1";
const E2: &str = "jingliu.e2";
const BOOST: &str = "jingliu.enhanced_bonus";
pub(crate) const OVERFLOW: &str = "jingliu.overflow";
const IGNORE: &str = "jingliu.defense_ignore";
const ICE: DamageElement = DamageElement::Fixed {
    element: Element::Ice,
};

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn change(key: &str, delta: f64) -> Effect {
    set(
        key,
        Expr::Add {
            left: var(key).into(),
            right: n(delta).into(),
        },
    )
}
fn check(key: &str, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: var(key),
        comparison,
        right: n(value),
    }
}
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn add(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target: SelfUnit,
    }
}
fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}
fn prop(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn define(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    timed: bool,
) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Jingliu modifier {id:?}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            max_stacks: if id == MOON { 5 } else { 1 },
            stack_mode: StackMode::AddBySource,
            burn_ratio: None,
            lifetime: timed.then_some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
        },
    );
    Ok(())
}
fn listen(
    m: &mut Mechanics,
    b: &CharacterBuild,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        event,
        subject: own.then(|| b.owner.clone()),
        effects,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
    });
}

fn syzygy_limit(b: &CharacterBuild) -> f64 {
    if b.eidolons >= 6 {
        5.
    } else {
        4.
    }
}

fn enter(b: &CharacterBuild) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                check(SYZYGY, Comparison::GreaterEqual, 2.),
                Condition::Not {
                    condition: has(FORM, SelfUnit).into(),
                },
                Condition::HasSelectableEnemy,
            ],
        },
        vec![
            add(FORM),
            set(
                SYZYGY,
                Expr::Minimum {
                    left: Expr::Add {
                        left: var(SYZYGY).into(),
                        right: n(if b.eidolons >= 6 { 3. } else { 1. }).into(),
                    }
                    .into(),
                    right: n(syzygy_limit(b)).into(),
                },
            ),
            Effect::Conditional {
                condition: check(TURN, Comparison::Equal, 1.),
                then_effects: vec![Effect::AdvanceNext {
                    fraction: 1.,
                    target: SelfUnit,
                }],
                else_effects: vec![Effect::Advance {
                    fraction: 1.,
                    target: SelfUnit,
                }],
            },
        ],
    )
}
fn gain(b: &CharacterBuild) -> Vec<Effect> {
    vec![Effect::Conditional {
        condition: check(SYZYGY, Comparison::Less, syzygy_limit(b)),
        then_effects: vec![change(SYZYGY, 1.), enter(b)],
        else_effects: if b.traces.b3 {
            vec![add(OVERFLOW)]
        } else {
            vec![]
        },
    }]
}

fn loss(b: &CharacterBuild, front: bool) -> Vec<Effect> {
    let mut effects = vec![when(
        Condition::All {
            conditions: vec![has(FORM, SelfUnit), check(MOON, Comparison::Less, 5.)],
        },
        vec![change(MOON, 1.), add(MOON)],
    )];
    if !front {
        let mut award = vec![set(COUNT, n(0.))];
        award.extend(gain(b));
        effects.extend([
            change(COUNT, 1.),
            when(check(COUNT, Comparison::GreaterEqual, 20.), award),
        ]);
    }
    vec![when(Condition::EventTargetInTeam, effects)]
}

fn drain() -> Effect {
    when(
        has(FORM, SelfUnit),
        vec![Effect::WithTargets {
            selection: TargetSelection {
                exclude_self: true,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 0.05 },
                minimum_hp: 1.,
                target: ContextTarget,
            }],
        }],
    )
}

fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: ICE,
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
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

fn start(b: &CharacterBuild) -> Vec<Effect> {
    let mut effects = vec![when(
        has(OVERFLOW, SelfUnit),
        vec![remove(OVERFLOW), add(IGNORE)],
    )];
    if b.eidolons >= 1 {
        effects.push(add(E1));
    }
    effects
}
pub(crate) fn before_attack(b: &CharacterBuild) -> Vec<Effect> {
    let mut effects = start(b);
    if b.eidolons >= 2 {
        effects.push(when(has(E2, SelfUnit), vec![remove(E2), add(BOOST)]));
    }
    effects
}
pub(crate) fn after_attack() -> Vec<Effect> {
    vec![remove(IGNORE), remove(BOOST)]
}
pub(crate) fn extra_hit_part(b: &CharacterBuild, weight: f64) -> Vec<Effect> {
    if b.eidolons < 1 {
        return vec![];
    }
    hit(b, AbilityTarget, AttackType::Direct, 0.8 * weight, 0.)
}

fn skill_ratio(b: &CharacterBuild) -> f64 {
    0.75 + 0.075 * growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5))
}
fn normal(b: &CharacterBuild, basic: bool) -> Action {
    let mut effects = vec![];
    if basic {
        let level = b.levels.basic + u8::from(b.eidolons >= 5);
        for w in [0.3, 0.7] {
            effects.extend(hit(
                b,
                AbilityTarget,
                AttackType::Direct,
                w * (0.25 + 0.05 * f64::from(level - 1)),
                10. * w,
            ));
        }
    } else {
        effects.extend(hit(
            b,
            AbilityTarget,
            AttackType::Direct,
            skill_ratio(b),
            20.,
        ));
    }
    effects.push(Effect::AttackFinish);
    if !basic {
        effects.extend(gain(b));
    }
    Action {
        id: if basic {
            "jingliu.basic"
        } else {
            "jingliu.skill"
        }
        .into(),
        kind: if basic {
            ActionKind::Basic
        } else {
            ActionKind::Skill
        },
        sp_cost: if basic { 0 } else { 1 },
        sp_gain: if basic { 1 } else { 0 },
        energy_cost: 0.,
        energy_gain: if !basic && b.traces.b2 { 35. } else { 20. },
        effects,
    }
}
fn enhanced(b: &CharacterBuild) -> Action {
    let mut effects = vec![drain()];
    effects.extend(before_attack(b));
    let ratio = skill_ratio(b);
    for w in [0.1, 0.1, 0.1, 0.2, 0.5] {
        effects.extend(hit(
            b,
            AbilityTarget,
            AttackType::Direct,
            ratio * w,
            20. * w,
        ));
        effects.push(splash(hit(
            b,
            ContextTarget,
            AttackType::Direct,
            ratio * w * 0.5,
            10. * w,
        )));
        effects.extend(extra_hit_part(b, w));
    }
    effects.push(Effect::AttackFinish);
    effects.extend(after_attack());
    effects.push(change(SYZYGY, -1.));
    Action {
        id: "jingliu.enhanced".into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if b.traces.b2 { 38. } else { 30. },
        effects,
    }
}
fn ultimate(b: &CharacterBuild, mut effects: Vec<Effect>, award: Vec<Effect>) -> Action {
    let ratio = 0.9 + 0.09 * growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    effects.extend(start(b));
    effects.extend(hit(b, AbilityTarget, AttackType::Ultimate, ratio, 20.));
    effects.push(splash(hit(
        b,
        ContextTarget,
        AttackType::Ultimate,
        ratio * 0.5,
        20.,
    )));
    if b.eidolons >= 1 {
        effects.extend(hit(b, AbilityTarget, AttackType::Ultimate, 0.8, 0.));
    }
    effects.extend([Effect::AttackFinish, remove(IGNORE)]);
    if b.eidolons >= 2 {
        effects.push(add(E2));
    }
    effects.extend(award);
    Action {
        id: "jingliu.ultimate".into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects,
    }
}

fn common(m: &mut Mechanics, b: &CharacterBuild, front: bool) -> Result<(), String> {
    let values = m.dynamic_values.entry(b.owner.clone()).or_default();
    let keys: &[&str] = if front {
        &[MOON]
    } else {
        &[MOON, COUNT, SYZYGY, TURN]
    };
    for &key in keys {
        if values.contains_key(key) {
            return Err(format!("conflicting Jingliu variable {key:?}"));
        }
        values.insert(key.into(), 0.);
    }
    define(m, E1, vec![prop(Property::CritDamage, 0.36)], true)?;
    define(m, E2, vec![], false)?;
    define(m, BOOST, vec![prop(Property::DamageBonus, 0.8)], false)?;
    define(m, OVERFLOW, vec![], false)?;
    define(
        m,
        IGNORE,
        vec![prop(Property::Bonus(Attribute::DefenseIgnore), 0.25)],
        false,
    )?;
    listen(
        m,
        b,
        BattleEvent::AllyHpLostOncePerAttack,
        false,
        loss(b, front),
    );
    Ok(())
}

pub(crate) fn install_front(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    consumption: Vec<Effect>,
    award: Vec<Effect>,
) -> Result<(), String> {
    common(&mut scene.mechanics, b, true)?;
    scene.allies[index].actions = vec![ultimate(b, consumption, award)];
    Ok(())
}

fn technique(m: &mut Mechanics, b: &CharacterBuild) -> Result<(), String> {
    define(
        m,
        FROZEN,
        vec![prop(Property::Restrict(Permission::Action), 1.)],
        true,
    )?;
    m.status_rules.insert(
        FROZEN.into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: Some(Chance::Base(1.)),
        },
    );
    let mut opening = gain(b);
    opening.push(Effect::Energy {
        amount: 15.,
        target: SelfUnit,
    });
    listen(m, b, BattleEvent::BattleStart, false, opening);
    // 首波也会派发 WaveStart，每波只对当前在场敌人判定一次。
    listen(
        m,
        b,
        BattleEvent::WaveStart,
        false,
        vec![Effect::AddModifier {
            id: FROZEN.into(),
            stacks: n(1.),
            target: Target::AllEnemies,
        }],
    );
    // 在敌方回合开始阶段结算附伤。冻结阻止本次行动，回合收尾时应用半条行动距离。
    listen(
        m,
        b,
        BattleEvent::NormalTurnStartEnd,
        false,
        vec![when(
            has(FROZEN, EventSource),
            vec![
                Effect::AdditionalDamage {
                    from_context: false,
                    scale: Scale::MaxHp,
                    ratio: n(0.8),
                    flat: n(0.),
                    element: ICE,
                    attack_type: AttackType::Pursued,
                    can_crit: true,
                    target: EventSource,
                    counts_as_hit: false,
                },
                Effect::AdvanceNext {
                    fraction: 0.5,
                    target: EventSource,
                },
            ],
        )],
    );
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
) -> Result<(), String> {
    let m = &mut scene.mechanics;
    common(m, b, false)?;
    let level = growth(b.levels.talent + 2 * u8::from(b.eidolons >= 3));
    let mut form = vec![prop(
        Property::Bonus(Attribute::CritRate),
        0.4 + 0.01 * level,
    )];
    if b.traces.b1 {
        form.extend([
            prop(Property::EffectRes, 0.35),
            prop(Property::UltimateDamageBonus, 0.2),
        ]);
    }
    if b.eidolons >= 6 {
        form.push(prop(
            Property::ElementResistancePenetration(Element::Ice),
            0.3,
        ));
    }
    define(m, FORM, form, false)?;
    let moon = 0.22 + 0.022 * level + if b.eidolons >= 4 { 0.2 } else { 0. };
    define(m, MOON, vec![prop(Property::CritDamage, moon)], false)?;
    let requirements = m
        .action_modifier_requirements
        .entry(b.owner.clone())
        .or_default();
    for (action, active) in [
        ("jingliu.basic", false),
        ("jingliu.skill", false),
        ("jingliu.enhanced", true),
    ] {
        if requirements
            .insert(action.into(), (FORM.into(), active))
            .is_some()
        {
            return Err(format!("conflicting Jingliu action {action:?}"));
        }
    }
    listen(m, b, BattleEvent::TurnStart, true, vec![set(TURN, n(1.))]);
    listen(m, b, BattleEvent::WaveStart, false, vec![enter(b)]);
    // 最后一层耗尽后保留转魄，直至本回合的插入终结技全部处理完。
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        let mut effects = vec![when(
            Condition::All {
                conditions: vec![has(FORM, SelfUnit), check(SYZYGY, Comparison::Equal, 0.)],
            },
            vec![remove(FORM), remove(MOON), set(MOON, n(0.))],
        )];
        if event == BattleEvent::TurnEnd {
            effects.push(set(TURN, n(0.)));
        }
        listen(m, b, event, true, effects);
    }
    listen(
        m,
        b,
        BattleEvent::Death,
        true,
        vec![
            set(SYZYGY, n(0.)),
            set(COUNT, n(0.)),
            set(MOON, n(0.)),
            set(TURN, n(0.)),
        ],
    );
    if b.technique {
        technique(m, b)?;
    }
    scene.allies[index].actions = vec![
        normal(b, false),
        normal(b, true),
        enhanced(b),
        ultimate(b, vec![drain()], gain(b)),
    ];
    Ok(())
}
