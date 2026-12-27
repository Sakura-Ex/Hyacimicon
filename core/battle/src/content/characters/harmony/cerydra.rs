//! 刻律德菈的军功归属、充能、爵位晋升与奇袭结算。
mod generated_bonuses;
mod generated_keys;
mod generated_listeners;
mod generated_skills;
pub(crate) mod parameters;

use crate::{
    content::{
        characters::{
            attack_hit, n,
            support::{change, grant, has, revoke, when},
        },
        currency_wars::characters::harmony::cerydra::S2,
        prelude::*,
    },
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use generated_bonuses as bonus;
use generated_keys::*;
pub(crate) use generated_keys::{MERIT, SKILL};
use Target::{AbilityTarget, ContextTarget, EventSource, SelfUnit};

const COMBO: ModifierKey = ModifierKey::new("cerydra.combo");
const BASIC_BONUS: ModifierKey = ModifierKey::new("cerydra.peerage.basic");
const SUPPORT: ModifierKey = ModifierKey::new("cerydra.support");
const TRACES: ModifierKey = ModifierKey::new("cerydra.traces");

const ULTIMATE_USED: VariableKey = VariableKey::new(2, "cerydra.ultimate_used");

fn add(left: Expr, value: f64) -> Expr {
    Expr::Add {
        left: left.into(),
        right: n(value).into(),
    }
}

fn compare(key: VariableKey, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: key.read(),
        comparison,
        right: n(value),
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}

fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}

fn kind(kind: ActionKind) -> Condition {
    Condition::ActionKind { kind }
}

fn allies(area: TargetArea, count: Option<u16>, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            count,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    mut properties: Vec<PropertyChange>,
) -> Result<(), String> {
    properties.push(change(Property::ExcludeFromInheritance, 1.));
    scene.register_modifier(
        key.name(),
        ModifierDefinition {
            properties,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: (key == SPEED).then_some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: bonus::SPEED_TURNS as u32,
            }),
        },
        None,
    )?;
    Ok(())
}

fn conversion(target: Attribute, value: Expr) -> PropertyChange {
    PropertyChange {
        property: Property::Conversion {
            target,
            layer: Layer::Extra,
        },
        value,
    }
}

fn attack() -> Expr {
    Expr::Attribute {
        stat: Attribute::Attack,
        read: Read::Basic,
    }
}

fn traces(b: &CharacterBuild) -> Vec<PropertyChange> {
    let mut out = vec![];
    if b.traces.b1 {
        let steps = Expr::Floor {
            value: Expr::Divide {
                left: Expr::Maximum {
                    left: add(attack(), -bonus::ATTACK_THRESHOLD).into(),
                    right: n(0.).into(),
                }
                .into(),
                right: n(bonus::ATTACK_STEP).into(),
            }
            .into(),
        };
        out.push(conversion(
            Attribute::CritDamage,
            Expr::Minimum {
                left: Expr::Multiply {
                    left: steps.into(),
                    right: n(bonus::CRIT_DAMAGE_PER_STEP).into(),
                }
                .into(),
                right: n(bonus::CRIT_DAMAGE_CAP).into(),
            },
        ));
    }
    if b.traces.b2 {
        out.push(change(
            Property::Bonus(Attribute::CritRate),
            bonus::TRACE_CRIT_RATE,
        ));
    }
    out
}

/// 登记军功和爵位的分项增益，返回每次风属性附加伤害的攻击倍率。
fn buffs(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    base: &generated_skills::Params,
    back: Option<&S2>,
) -> Result<f64, String> {
    let (crit, pen, ratio, mut extra) = match back {
        Some(s) => (s.crit, s.pen, s.attack, s.additional),
        None => (base.crit, base.pen, base.attack, base.additional),
    };
    let mut merit = vec![conversion(
        Attribute::Attack,
        Expr::Multiply {
            left: attack().into(),
            right: n(ratio).into(),
        },
    )];
    let mut peerage = vec![
        change(Property::SkillCritDamage, crit),
        change(Property::SkillResistancePenetration, pen),
    ];
    let basic = vec![
        change(Property::BasicCritDamage, crit),
        change(Property::BasicResistancePenetration, pen),
    ];
    let mut support = vec![];
    if let Some(s) = back {
        merit.push(change(Property::CritDamage, s.merit_crit));
    }
    if b.eidolons >= 1 {
        merit.push(change(
            Property::Bonus(Attribute::DefenseIgnore),
            bonus::E1_MERIT,
        ));
        peerage.push(change(Property::SkillDefenseIgnore, bonus::E1_PEERAGE));
        if back.is_some() {
            peerage.push(change(Property::BasicDefenseIgnore, bonus::E1_PEERAGE));
        }
    }
    if b.eidolons >= 2 {
        merit.push(change(Property::DamageBonus, bonus::E2_MERIT));
        support.push(change(Property::DamageBonus, bonus::E2_SUPPORT));
    }
    if b.eidolons >= 6 {
        let pen = change(
            Property::Bonus(Attribute::ResistancePenetration),
            bonus::E6_PEN,
        );
        merit.push(pen.clone());
        support.push(pen);
        extra += bonus::E6_ADDITIONAL;
    }
    define(scene, MERIT, merit)?;
    define(scene, PEERAGE, peerage)?;
    define(scene, BASIC_BONUS, basic)?;
    define(scene, COMBO, vec![])?;
    define(scene, SUPPORT, support)?;
    define(
        scene,
        SPEED,
        vec![change(
            Property::Bonus(Attribute::Speed),
            bonus::SPEED_BONUS,
        )],
    )?;
    Ok(extra)
}

/// 充能至少六点时晋升一次。晋升解除控制，已经持有爵位时保留当前状态。
fn promote(target: Target) -> Effect {
    when(
        all(vec![
            compare(CHARGE, Comparison::GreaterEqual, 6.),
            not(has(PEERAGE, target)),
        ]),
        vec![
            grant(PEERAGE, target),
            when(has(COMBO, target), vec![grant(BASIC_BONUS, target)]),
            Effect::Dispel {
                kind: StatusKind::Control,
                target,
                count: None,
            },
        ],
    )
}

fn charge(amount: f64) -> Effect {
    CHARGE.set(Expr::Minimum {
        left: add(CHARGE.read(), amount).into(),
        right: n(8.).into(),
    })
}

fn clear_merit(reset_charge: Effect) -> Vec<Effect> {
    vec![
        revoke(PEERAGE),
        revoke(BASIC_BONUS),
        revoke(MERIT),
        revoke(SUPPORT),
        reset_charge,
    ]
}

/// 切换军功持有者并清空旧充能。对同一持有者再次施放战技时沿用原有层数。
fn assign(target: Target) -> Vec<Effect> {
    let mut effects = clear_merit(CHARGE.set(n(0.)));
    effects.extend([
        grant(MERIT, target),
        when(not(has(MERIT, SelfUnit)), vec![grant(SUPPORT, SelfUnit)]),
    ]);
    effects
}

/// 生成作用于所选队友的战技效果。后台对已有军功的目标额外获得两点充能。
pub(crate) fn skill_effects(b: &CharacterBuild, back: bool) -> Vec<Effect> {
    let target = AbilityTarget;
    let mut out = vec![];
    if !back && b.traces.b3 {
        out.extend([grant(SPEED, SelfUnit), grant(SPEED, target)]);
    }
    if b.eidolons >= 1 {
        out.push(Effect::Energy {
            amount: bonus::E1_ENERGY,
            target,
        });
    }
    out.push(Effect::Conditional {
        condition: has(MERIT, target),
        then_effects: if back { vec![charge(2.)] } else { vec![] },
        else_effects: assign(target),
    });
    out.extend([charge(1.), promote(target)]);
    out
}

/// 每次攻击从本次命中的存活敌人中选一名结算附伤。本体的次数由终结技刷新。
fn pursued(ratio: f64, back: bool) -> Effect {
    let mut effects = vec![Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Pursued,
        can_crit: true,
        target: ContextTarget,
        counts_as_hit: false,
    }];
    if !back {
        effects.insert(0, REMAINING.set(add(REMAINING.read(), -1.)));
    }
    let hit = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AttackTargets,
            order: TargetOrder::Random,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    };
    if back {
        hit
    } else {
        when(compare(REMAINING, Comparison::Greater, 0.), vec![hit])
    }
}

/// 按持有者的施放事件检查复制资格、发放充能，并在复制动作结束后结算爵位。
fn listeners(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    back: bool,
    ratio: f64,
) -> Result<(), String> {
    let listen = |scene: &mut CharacterSetup<'_>, event, effects| {
        scene.add_modifier_trigger(MERIT.name(), ModifierTrigger { event, effects })
    };
    let eligible = Condition::Any {
        conditions: vec![
            kind(ActionKind::Skill),
            all(vec![kind(ActionKind::Basic), has(COMBO, EventSource)]),
        ],
    };
    listen(
        scene,
        BattleEvent::BeforeActionCopy,
        vec![when(
            all(vec![has(PEERAGE, EventSource), eligible]),
            vec![Effect::CopyAction],
        )],
    )?;
    listen(
        scene,
        BattleEvent::BeforeSkillUse,
        vec![when(
            all(vec![
                Condition::Any {
                    conditions: vec![kind(ActionKind::Basic), kind(ActionKind::Skill)],
                },
                not(Condition::CopiedAction),
            ]),
            vec![charge(1.), promote(EventSource)],
        )],
    )?;
    if !back && b.traces.b3 {
        scene.add_modifier_trigger(
            generated_listeners::RECOVER_ENERGY_PARENT.name(),
            generated_listeners::recover_energy(),
        )?;
    }
    if !back && b.traces.b2 {
        listen(
            scene,
            BattleEvent::BeforeSkillUse,
            vec![when(
                all(vec![
                    kind(ActionKind::Ultimate),
                    compare(ULTIMATE_USED, Comparison::Equal, 0.),
                    compare(CHARGE, Comparison::Less, 8.),
                ]),
                vec![
                    ULTIMATE_USED.set(n(1.)),
                    charge(bonus::ULTIMATE_CHARGE),
                    promote(EventSource),
                ],
            )],
        )?;
    }
    listen(
        scene,
        BattleEvent::AttackCompleted,
        vec![pursued(ratio, back)],
    )?;
    listen(
        scene,
        BattleEvent::ActionEnd,
        vec![when(
            all(vec![Condition::CopiedAction, has(PEERAGE, EventSource)]),
            vec![
                CHARGE.set(add(CHARGE.read(), -6.)),
                revoke(PEERAGE),
                revoke(BASIC_BONUS),
            ],
        )],
    )?;
    listen(
        scene,
        BattleEvent::FormExit,
        vec![Effect::Conditional {
            condition: compare(CHARGE, Comparison::GreaterEqual, 6.),
            then_effects: vec![promote(EventSource)],
            else_effects: vec![revoke(PEERAGE), revoke(BASIC_BONUS)],
        }],
    )?;
    let owner = scene.owner();
    scene.add_trigger(Trigger::new(
        owner,
        BattleEvent::Death,
        vec![when(
            all(vec![
                has(SUPPORT, SelfUnit),
                not(has(MERIT, Target::AllAllies)),
            ]),
            clear_merit(CHARGE.set(n(0.))),
        )],
    ));
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(
            owner,
            BattleEvent::Death,
            clear_merit(Effect::SetDynamicValue {
                key: CHARGE.into(),
                value: n(0.),
                target: Target::EventTarget,
            }),
        )
    });
    Ok(())
}

/// 重置附伤次数。没有军功持有者时先授予首位前台角色，再获得两点充能。
fn ultimate(b: &CharacterBuild, base_ratio: f64) -> Vec<Effect> {
    let mut effects = vec![
        REMAINING.set(n(20.)),
        when(
            not(has(MERIT, Target::AllAllies)),
            vec![allies(
                TargetArea::RosterRow(BattleRow::Front),
                Some(1),
                assign(ContextTarget),
            )],
        ),
        charge(2.),
        allies(
            TargetArea::AllIncludingUnselectable,
            None,
            vec![when(
                has(MERIT, ContextTarget),
                vec![promote(ContextTarget)],
            )],
        ),
    ];
    let ratio = base_ratio
        + if b.eidolons >= 4 {
            bonus::E4_ULTIMATE
        } else {
            0.
        };
    effects.extend(attack_hit(
        Element::Wind,
        Target::AllEnemies,
        AttackType::Ultimate,
        n(ratio),
        20.,
        b.break_damage,
    ));
    effects.push(Effect::AttackFinish);
    effects
}

/// 由前台成员的战力占比和阵位修正计算授勋基础分，结算时另加本人军功的刷新分。
pub(crate) fn set_merit_targets(
    scene: &mut CharacterSetup<'_>,
    team: &Team,
    adjust: impl Fn(UnitId, Option<usize>, f64) -> f64,
) {
    let power = |id| {
        team.input
            .scores
            .get(&id)
            .map_or(0., |s| s.carry_weight.max(0.))
    };
    let total: f64 = scene.participants().map(|(_, u)| power(u.id)).sum();
    let weights = scene
        .participants()
        .filter(|(i, _)| scene.line_row(*i) == Some(BattleRow::Front))
        .map(|(i, u)| {
            let share = if total > 0. { power(u.id) / total } else { 0. };
            let base = 1000. * (60. + 40. * share);
            (u.id, adjust(u.id, scene.line_slot(i), base))
        })
        .collect();
    scene.set_ally_target(SKILL.name(), Some(weights));
    scene.ally_score_modifier(SKILL, MERIT, 10., 1.);
}

fn targeting(scene: &mut CharacterSetup<'_>, team: &Team) {
    let owner = scene.owner();
    set_merit_targets(scene, team, |id, _, base| {
        let tag = team
            .input
            .scores
            .get(&id)
            .map(|score| score.damage_carry)
            .or_else(|| team.damage_carry.get(&id).copied().flatten())
            .unwrap_or(if id == owner { 0. } else { 1. })
            .clamp(0., 100.);
        let factor = if tag < 10. {
            0.01 + 0.099 * tag
        } else {
            tag * 0.1
        };
        base * factor
    });
    scene.auto_precheck(&[SKILL], &[BASIC], true);
    scene.auto_skip_with_modifier(SKILL.name(), SUPPORT.name());
    scene.auto_skip_below_sp(SKILL, 3);
    scene.prefer_common_attack(BASIC, Element::Wind, [20, 60], false);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAndBuff);
}

/// 处理开场行迹与秘技。显式指定的秘技接收者必须是参战前台角色。
fn opening(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, team: &Team) -> Result<(), String> {
    if b.traces.b1 || b.traces.b2 {
        define(scene, TRACES, traces(b))?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![grant(TRACES, SelfUnit)],
        );
    }
    if b.technique {
        let area = if let Some(target) = team.input.cerydra_target {
            if !scene
                .participants()
                .any(|(i, u)| u.id == target && scene.line_row(i) == Some(BattleRow::Front))
            {
                return Err(format!("invalid Cerydra technique target {target}"));
            }
            TargetArea::Ally(target)
        } else {
            TargetArea::RosterRow(BattleRow::Front)
        };
        let effects = vec![Effect::Request {
            kind: RequestKind::ExtraSkill,
            action: Some(SKILL.into()),
            target: ContextTarget,
        }];
        scene.add_opening(
            priority::EnterBattle::CharacterInsert,
            vec![allies(area, Some(1), effects)],
        );
    }
    Ok(())
}

/// 安装军功和奇袭规则。后台通过专属行动施放战技，前台使用本体动作。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    back: Option<S2>,
) -> Result<(), String> {
    scene.set_variable(CHARGE, 0.)?;
    let base = generated_skills::resolve(b);
    let ratio = buffs(scene, b, &base, back.as_ref())?;
    listeners(scene, b, back.is_some(), ratio)?;
    if let Some(s) = back {
        let marks = s
            .combo
            .iter()
            .map(|&id| {
                allies(
                    TargetArea::AllyIncludingUnselectable(id),
                    None,
                    vec![grant(COMBO, ContextTarget)],
                )
            })
            .collect();
        scene.add_opening(priority::EnterBattle::CharacterBuff, marks);
        return Ok(());
    }

    scene.set_variable(REMAINING, 20.)?;
    if b.traces.b2 {
        scene.set_variable(ULTIMATE_USED, 0.)?;
    }
    opening(scene, b, team)?;
    targeting(scene, team);
    let mut basic = attack_hit(
        Element::Wind,
        AbilityTarget,
        AttackType::Direct,
        n(base.basic),
        base.basic_stance,
        b.break_damage,
    );
    basic.push(Effect::AttackFinish);
    scene.set_actions(vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            energy_cost: 0.,
            energy_gain: 30.,
            sp_cost: base.skill_sp_cost,
            sp_gain: 0,
            effects: skill_effects(b, false),
        },
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            energy_cost: 0.,
            energy_gain: 20.,
            sp_cost: 0,
            sp_gain: base.basic_sp_gain,
            effects: basic,
        },
        Action {
            id: ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            energy_cost: 130.,
            energy_gain: 5.,
            sp_cost: 0,
            sp_gain: 0,
            effects: ultimate(b, base.ultimate),
        },
    ]);
    Ok(())
}
