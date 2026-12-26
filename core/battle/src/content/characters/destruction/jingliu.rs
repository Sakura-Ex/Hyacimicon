//! 4.7 强化镜流，技能 1121201–09、行迹 11212101–03、星魂 1121201–06。
pub(crate) use super::blade::splash;
use crate::{
    content::characters::{n, skill_growth_steps as growth},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, EventSource, SelfUnit};

const FORM: &str = "jingliu.transmigration";
const ENTER: &str = "jingliu.enter_transmigration";
/// 前台沿用本体的月光监听，后台独立登记同一槽。
pub(crate) const MOON_STACKS: VariableKey = VariableKey::new(3, MOON);
const MOON: &str = "jingliu.moonlight";
const SYZYGY: VariableKey = VariableKey::new(0, "jingliu.syzygy");
const COUNT: VariableKey = VariableKey::new(1, "jingliu.loss_count");
const TURN: VariableKey = VariableKey::new(2, "jingliu.natural_turn");
const FROZEN: &str = "jingliu.frozen";
const E1: &str = "jingliu.e1";
const E2: &str = "jingliu.e2";
const BOOST: &str = "jingliu.enhanced_bonus";
pub(crate) const OVERFLOW: &str = "jingliu.overflow";
const IGNORE: &str = "jingliu.defense_ignore";
const ICE: DamageElement = DamageElement::Fixed {
    element: Element::Ice,
};

fn change(key: VariableKey, delta: f64) -> Effect {
    key.set(Expr::Add {
        left: key.read().into(),
        right: n(delta).into(),
    })
}
fn check(key: VariableKey, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: key.read(),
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
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
    timed: bool,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                properties,
                max_stacks: if id == MOON { 5 } else { 1 },
                stack_mode: StackMode::AddBySource,
                lifetime: timed.then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 1,
                }),
            },
            (id == FROZEN).then_some(StatusRule {
                kind: StatusKind::Control,
                dispellable: true,
                chance: Some(Chance::Base(1.)),
            }),
        )
        .map_err(|id| format!("conflicting Jingliu modifier {id:?}"))
}
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    scene.add_trigger(Trigger {
        owner: scene.owner().to_owned(),
        event,
        subject: own.then(|| scene.owner().to_owned()),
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

fn entry_condition() -> Condition {
    Condition::All {
        conditions: vec![
            check(SYZYGY, Comparison::GreaterEqual, 2.),
            Condition::Not {
                condition: has(FORM, SelfUnit).into(),
            },
            Condition::HasSelectableEnemy,
        ],
    }
}
fn entry_effects(b: &CharacterBuild) -> Vec<Effect> {
    vec![
        add(FORM),
        SYZYGY.set(Expr::Minimum {
            left: Expr::Add {
                left: SYZYGY.read().into(),
                right: n(if b.eidolons >= 6 { 3. } else { 1. }).into(),
            }
            .into(),
            right: n(syzygy_limit(b)).into(),
        }),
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
    ]
}
fn gain(b: &CharacterBuild) -> Vec<Effect> {
    vec![Effect::Conditional {
        condition: check(SYZYGY, Comparison::Less, syzygy_limit(b)),
        then_effects: vec![change(SYZYGY, 1.), Effect::request_insert_effects(ENTER)],
        else_effects: if b.traces.b3 {
            vec![add(OVERFLOW)]
        } else {
            vec![]
        },
    }]
}

fn loss(extra: Vec<Effect>) -> Vec<Effect> {
    let mut effects = vec![when(
        Condition::All {
            conditions: vec![
                has(FORM, SelfUnit),
                check(MOON_STACKS, Comparison::Less, 5.),
            ],
        },
        vec![change(MOON_STACKS, 1.), add(MOON)],
    )];
    effects.extend(extra);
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

fn common(
    scene: &mut CharacterSetup<'_>,
    keys: &[VariableKey],
    on_loss: Vec<Effect>,
) -> Result<(), String> {
    for &key in keys {
        scene.set_variable(key, 0.)?;
    }
    define(scene, E1, vec![prop(Property::CritDamage, 0.36)], true)?;
    define(scene, E2, vec![], false)?;
    define(scene, BOOST, vec![prop(Property::DamageBonus, 0.8)], false)?;
    define(scene, OVERFLOW, vec![], false)?;
    define(
        scene,
        IGNORE,
        vec![prop(Property::Bonus(Attribute::DefenseIgnore), 0.25)],
        false,
    )?;
    listen(
        scene,
        BattleEvent::AllyHpLostOncePerAttack,
        false,
        loss(on_loss),
    );
    Ok(())
}

pub(crate) fn install_ultimate(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    consumption: Vec<Effect>,
    award: Vec<Effect>,
) -> Result<(), String> {
    common(scene, &[MOON_STACKS], vec![])?;
    scene.set_actions(vec![ultimate(b, consumption, award)]);
    Ok(())
}

fn technique(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    define(
        scene,
        FROZEN,
        vec![prop(Property::Restrict(Permission::Action), 1.)],
        true,
    )?;
    let mut opening = gain(b);
    opening.push(Effect::Energy {
        amount: 15.,
        target: SelfUnit,
    });
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    // 朔望与能量仅在开战时获得，冻结每波判定一次。
    scene.add_wave_opening(
        priority::EnterBattle::CharacterBuff,
        vec![Effect::AddModifier {
            id: FROZEN.into(),
            stacks: n(1.),
            target: Target::AllEnemies,
        }],
    );
    // 在敌方回合开始阶段结算附伤。冻结阻止本次行动，回合收尾时应用半条行动距离。
    listen(
        scene,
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

pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let mut award = vec![COUNT.set(n(0.))];
    award.extend(gain(b));
    let on_loss = vec![
        change(COUNT, 1.),
        when(check(COUNT, Comparison::GreaterEqual, 20.), award),
    ];
    common(scene, &[MOON_STACKS, COUNT, SYZYGY, TURN], on_loss)?;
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
    define(scene, FORM, form, false)?;
    let moon = 0.22 + 0.022 * level + if b.eidolons >= 4 { 0.2 } else { 0. };
    define(scene, MOON, vec![prop(Property::CritDamage, moon)], false)?;
    for (action, active) in [
        ("jingliu.basic", false),
        ("jingliu.skill", false),
        ("jingliu.enhanced", true),
    ] {
        if !scene.require_action_modifier(action, FORM, active) {
            return Err(format!("conflicting Jingliu action {action:?}"));
        }
    }
    listen(scene, BattleEvent::TurnStart, true, vec![TURN.set(n(1.))]);
    // 达标时登记，实际入态在插入窗口。转阶段暂时失去目标或受控时，保留朔望等待复查。
    scene.set_insert_ability_priority(ENTER, InsertAbilityPriority::BuffSelf);
    listen(
        scene,
        BattleEvent::WaveStart,
        false,
        vec![Effect::request_insert_effects(ENTER)],
    );
    scene.add_persistent_listener(
        entry_condition(),
        PersistentResponse::InsertEffects {
            action: ENTER.into(),
        },
    );
    // 最后一层耗尽后保留转魄，直至本回合的插入终结技全部处理完。
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        let mut effects = vec![when(
            Condition::All {
                conditions: vec![has(FORM, SelfUnit), check(SYZYGY, Comparison::Equal, 0.)],
            },
            vec![remove(FORM), remove(MOON), MOON_STACKS.set(n(0.))],
        )];
        if event == BattleEvent::TurnEnd {
            effects.push(TURN.set(n(0.)));
        }
        listen(scene, event, true, effects);
    }
    listen(
        scene,
        BattleEvent::Death,
        true,
        vec![
            SYZYGY.set(n(0.)),
            COUNT.set(n(0.)),
            MOON_STACKS.set(n(0.)),
            TURN.set(n(0.)),
        ],
    );
    if b.technique {
        technique(scene, b)?;
    }
    scene.set_actions(vec![
        normal(b, false),
        normal(b, true),
        enhanced(b),
        ultimate(b, vec![drain()], gain(b)),
        Action::insert_effects(ENTER, entry_effects(b)),
    ]);
    Ok(())
}
