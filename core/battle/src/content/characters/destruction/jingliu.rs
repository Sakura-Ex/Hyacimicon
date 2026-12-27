//! 强化镜流（1212）。朔望决定转魄的进入与退出，月色按队友实际损失的生命累计。
mod generated_ai;
use super::blade::splash;
use crate::{
    content::characters::{
        n, skill_growth_steps as growth,
        support::{change as prop, grant, when},
    },
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, EventSource, SelfUnit};

const BASIC: ActionKey = ActionKey::new("jingliu.basic");
const SKILL: ActionKey = ActionKey::new("jingliu.skill");
pub(crate) const ENHANCED: ActionKey = ActionKey::new("jingliu.enhanced");
const ULTIMATE: ActionKey = ActionKey::new("jingliu.ultimate");
const ENTER: ActionKey = ActionKey::new("jingliu.enter_transmigration");
pub(crate) const FORM: ModifierKey = ModifierKey::new("jingliu.transmigration");
pub(crate) const MOON: ModifierKey = ModifierKey::new("jingliu.moonlight");
pub(crate) const MOON_LIMIT: u32 = 5;
pub(crate) const SYZYGY: VariableKey = VariableKey::new(0, "jingliu.syzygy");
const COUNT: VariableKey = VariableKey::new(1, "jingliu.loss_count");
const TURN: VariableKey = VariableKey::new(2, "jingliu.natural_turn");
const FROZEN: ModifierKey = ModifierKey::new("jingliu.frozen");
const E1: ModifierKey = ModifierKey::new("jingliu.e1");
const E2: ModifierKey = ModifierKey::new("jingliu.e2");
const BOOST: ModifierKey = ModifierKey::new("jingliu.enhanced_bonus");
pub(crate) const OVERFLOW: ModifierKey = ModifierKey::new("jingliu.overflow");
const IGNORE: ModifierKey = ModifierKey::new("jingliu.defense_ignore");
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
fn has(id: ModifierKey, target: Target) -> Condition {
    Condition::OwnerHasModifier {
        id: id.into(),
        target,
    }
}
/// 撤销自身持有的指定状态。
pub(crate) fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}
fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    timed: bool,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks: if id == MOON { MOON_LIMIT } else { 1 },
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
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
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
        grant(FORM, SelfUnit),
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
            vec![grant(OVERFLOW, SelfUnit)]
        } else {
            vec![]
        },
    }]
}

/// 条件成立且月色未满时追加一层，层数取自镜流自身的月色状态。
pub(crate) fn gain_moon(condition: Condition) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                condition,
                Condition::Compare {
                    left: Expr::ModifierStacks {
                        id: MOON.into(),
                        target: SelfUnit,
                    },
                    comparison: Comparison::Less,
                    right: n(f64::from(MOON_LIMIT)),
                },
            ],
        },
        vec![grant(MOON, SelfUnit)],
    )
}

fn loss(extra: Vec<Effect>) -> Vec<Effect> {
    let mut effects = vec![gain_moon(has(FORM, SelfUnit))];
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
    ratio: Expr,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio,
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
        vec![remove(OVERFLOW), grant(IGNORE, SelfUnit)],
    )];
    if b.eidolons >= 1 {
        effects.push(grant(E1, SelfUnit));
    }
    effects
}
/// 开始强化攻击，消耗二魂提供的下一次强化战技增益。
pub(crate) fn before_attack(b: &CharacterBuild) -> Vec<Effect> {
    let mut effects = start(b);
    if b.eidolons >= 2 {
        effects.push(when(
            has(E2, SelfUnit),
            vec![remove(E2), grant(BOOST, SelfUnit)],
        ));
    }
    effects
}
/// 在攻击结束后撤销当次穿防和强化增益。
pub(crate) fn after_attack() -> Vec<Effect> {
    vec![remove(IGNORE), remove(BOOST)]
}
/// 按当前段权重分配一魂的主目标额外伤害。
fn extra_hit_part(b: &CharacterBuild, weight: f64) -> Vec<Effect> {
    if b.eidolons < 1 {
        return vec![];
    }
    hit(b, AbilityTarget, AttackType::Direct, n(0.8 * weight), 0.)
}

fn skill_ratio(b: &CharacterBuild) -> f64 {
    0.75 + 0.075 * growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5))
}
fn normal(b: &CharacterBuild, action: ActionKey) -> Action {
    let basic = action == BASIC;
    let mut effects = vec![];
    if basic {
        let level = b.levels.basic + u8::from(b.eidolons >= 5);
        for w in [0.3, 0.7] {
            effects.extend(hit(
                b,
                AbilityTarget,
                AttackType::Direct,
                n(w * (0.25 + 0.05 * f64::from(level - 1))),
                10. * w,
            ));
        }
    } else {
        effects.extend(hit(
            b,
            AbilityTarget,
            AttackType::Direct,
            n(skill_ratio(b)),
            20.,
        ));
    }
    effects.push(Effect::AttackFinish);
    if !basic {
        effects.extend(gain(b));
    }
    Action {
        id: action.into(),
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

/// 按五段权重依次加入主目标、相邻目标和一魂附伤。倍率函数接收当前段占比。
pub(crate) fn enhanced_hits(
    b: &CharacterBuild,
    effects: &mut Vec<Effect>,
    ratios: impl Fn(f64) -> (Expr, Expr),
) {
    for weight in [0.1, 0.1, 0.1, 0.2, 0.5] {
        let (main, adjacent) = ratios(weight);
        effects.extend(hit(
            b,
            AbilityTarget,
            AttackType::Direct,
            main,
            20. * weight,
        ));
        effects.push(splash(hit(
            b,
            ContextTarget,
            AttackType::Direct,
            adjacent,
            10. * weight,
        )));
        effects.extend(extra_hit_part(b, weight));
    }
    effects.push(Effect::AttackFinish);
}

fn enhanced(b: &CharacterBuild) -> Action {
    let mut effects = vec![drain()];
    effects.extend(before_attack(b));
    let ratio = skill_ratio(b);
    enhanced_hits(b, &mut effects, |w| (n(ratio * w), n(ratio * w * 0.5)));
    effects.extend(after_attack());
    effects.push(change(SYZYGY, -1.));
    Action {
        id: ENHANCED.into(),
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
    effects.extend(hit(b, AbilityTarget, AttackType::Ultimate, n(ratio), 20.));
    effects.push(splash(hit(
        b,
        ContextTarget,
        AttackType::Ultimate,
        n(ratio * 0.5),
        20.,
    )));
    if b.eidolons >= 1 {
        effects.extend(hit(b, AbilityTarget, AttackType::Ultimate, n(0.8), 0.));
    }
    effects.extend([Effect::AttackFinish, remove(IGNORE)]);
    if b.eidolons >= 2 {
        effects.push(grant(E2, SelfUnit));
    }
    effects.extend(award);
    Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects,
    }
}

fn common(scene: &mut CharacterSetup<'_>, on_loss: Vec<Effect>) -> Result<(), String> {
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

pub(crate) fn automatic(scene: &mut CharacterSetup<'_>, base: bool, back: bool) {
    let enhanced = ActionKey::new("jingliu.enhanced");
    scene.register_blast(
        enhanced,
        Element::Ice,
        generated_ai::ENHANCED_WEIGHTS,
        back,
        SingleAttackScoring::Health,
    );
    if back {
        return;
    }
    let ultimate = ActionKey::new("jingliu.ultimate");
    scene.register_blast(
        ultimate,
        Element::Ice,
        generated_ai::ULT_WEIGHTS,
        false,
        SingleAttackScoring::Health,
    );
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.auto_precheck(&[], &[enhanced, ultimate], true);
    if base {
        let basic = ActionKey::new("jingliu.basic");
        let skill = ActionKey::new("jingliu.skill");
        generated_ai::install(scene, basic, skill);
        // 正式选敌只比较相对高低，单攻和弱点击破按 100:30 同比缩放。
        scene.prefer_common_attack(basic, Element::Ice, generated_ai::BASIC_TARGET, false);
        scene.prefer_common_attack(skill, Element::Ice, generated_ai::SKILL_TARGET, false);
        scene.auto_blast_attack(
            skill,
            AutoBlastAttack {
                attack: basic.into(),
                precheck: Some(
                    [generated_ai::BASIC_PRE, [0, 0, 0]].map(|weights| BlastScoring {
                        element: Element::Ice,
                        weights,
                        single: SingleAttackScoring::Health,
                        prefer_lowest_hp: false,
                    }),
                ),
                // 战技基础分为 70，从固定 100 分中扣去 30，再加战技点项。
                by_sp: generated_ai::BY_SP.to_vec(),
            },
        );
    }
}

/// 将终结技绑定到调用方提供的扣血和朔望获取效果。
pub(crate) fn install_ultimate(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    consumption: Vec<Effect>,
    award: Vec<Effect>,
) -> Result<(), String> {
    common(scene, vec![])?;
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

/// 登记强化本体的普通与转魄动作，并在插入窗口结束后检查是否退出转魄。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let mut award = vec![COUNT.set(n(0.))];
    award.extend(gain(b));
    let on_loss = vec![
        change(COUNT, 1.),
        when(check(COUNT, Comparison::GreaterEqual, 20.), award),
    ];
    for key in [SYZYGY, COUNT, TURN] {
        scene.set_variable(key, 0.)?;
    }
    common(scene, on_loss)?;
    automatic(scene, true, false);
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
    for (action, active) in [(BASIC, false), (SKILL, false), (ENHANCED, true)] {
        if !scene.require_action_modifier(action.name(), FORM.name(), active) {
            return Err(format!("conflicting Jingliu action {action:?}"));
        }
    }
    listen(scene, BattleEvent::TurnStart, true, vec![TURN.set(n(1.))]);
    // 达标时登记，实际入态在插入窗口。转阶段暂时失去目标或受控时，保留朔望等待复查。
    scene.set_insert_ability_priority(ENTER.name(), InsertAbilityPriority::BuffSelf);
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
            vec![remove(FORM), remove(MOON)],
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
        vec![SYZYGY.set(n(0.)), COUNT.set(n(0.)), TURN.set(n(0.))],
    );
    if b.technique {
        technique(scene, b)?;
    }
    scene.set_actions(vec![
        normal(b, SKILL),
        normal(b, BASIC),
        enhanced(b),
        ultimate(b, vec![drain()], gain(b)),
        Action::insert_effects(ENTER, entry_effects(b)),
    ]);
    Ok(())
}
