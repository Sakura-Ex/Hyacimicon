//! 4.7 AvatarSkillConfig 120801–04/07、AvatarSkillTreeConfig 1208101–03、
//! AvatarRankConfig 与 Avatar_FuXuan_00_Ability。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventTarget, SelfUnit};

pub(crate) const MATRIX: &str = "fu_xuan_matrix";
pub(crate) const GUARD: &str = "fu_xuan_death_guard";
pub(crate) const POINTS: &str = "fu_xuan.huitian";
const CONTROL: &str = "fu_xuan_control_resist";
const LOSS: &str = "fu_xuan.hp_loss";
const AURA: &str = "fu_xuan.avoidance";
const TURNS: &str = "fu_xuan.turns";
const KNOWLEDGE: &str = "fu_xuan.knowledge";
const HP: &str = "fu_xuan.hp_bonus";
const SKILL: &str = "fu_xuan.skill";

pub(crate) fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
pub(crate) fn var(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}
pub(crate) fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}
pub(crate) fn mul(left: Expr, ratio: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(ratio).into(),
    }
}
pub(crate) fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
pub(crate) fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}
fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: AllAllies,
    }
}
pub(crate) fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
pub(crate) fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}
pub(crate) fn compare(left: Expr, comparison: Comparison, right: Expr) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right,
    }
}
pub(crate) fn health(target: Target, field: TargetHealthField) -> Expr {
    Expr::TargetHealth { target, field }
}
pub(crate) fn listen(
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
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects,
    });
}
pub(crate) fn prop(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
pub(crate) fn define(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: u32,
) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Fu Xuan modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            max_stacks: 1,
            stack_mode: StackMode::ReplaceBySource,
            burn_ratio: None,
            lifetime: (ticks > 0).then_some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks,
            }),
        },
    );
    Ok(())
}

pub(crate) fn passives(m: &mut Mechanics, b: &CharacterBuild, back: bool) -> Result<(), String> {
    if b.eidolons >= 2 {
        define(m, GUARD, vec![], 0)?;
        m.death_guards
            .insert(GUARD.into(), if back { 1. } else { 0.7 });
        if back {
            m.heal_first_death_guards.insert(GUARD.into());
        }
    }
    if back || b.eidolons >= 4 {
        let mut conditions = vec![Condition::EventTargetInTeam, has(MATRIX, EventTarget)];
        if !back {
            conditions.push(Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                }
                .into(),
            });
        }
        let amount = if back { 6. } else { 0. } + if b.eidolons >= 4 { 5. } else { 0. };
        listen(
            m,
            b,
            BattleEvent::UnitAttacked,
            false,
            vec![when(
                conditions,
                vec![Effect::RegenerateEnergy {
                    amount: n(amount),
                    target: SelfUnit,
                }],
            )],
        );
    }
    if b.eidolons >= 6 {
        let mut conditions = vec![Condition::EventTargetInTeam];
        if back {
            conditions.push(Condition::EventTargetOnRow {
                row: BattleRow::Front,
            });
        } else {
            conditions.push(has(MATRIX, SelfUnit));
        }
        let loss = Expr::Event {
            field: EventValue::HpLoss,
        };
        listen(
            m,
            b,
            BattleEvent::UnitHpLost,
            false,
            vec![when(
                conditions,
                vec![set(
                    LOSS,
                    Expr::Minimum {
                        left: add(var(LOSS), loss).into(),
                        right: mul(Expr::MaxHp, 1.2).into(),
                    },
                )],
            )],
        );
    }
    Ok(())
}

fn hit(
    b: &CharacterBuild,
    target: Target,
    ratio: f64,
    toughness: f64,
    ultimate: bool,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: if ultimate && b.eidolons >= 6 {
            mul(var(LOSS), 2.)
        } else {
            n(0.)
        },
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type: if ultimate {
            AttackType::Ultimate
        } else {
            AttackType::Direct
        },
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| toughness > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: toughness,
            element: Element::Quantum,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

pub(crate) fn ultimate(
    b: &CharacterBuild,
    ratio: f64,
    cap: f64,
    back: bool,
    after: Vec<Effect>,
) -> Action {
    let mut effects = hit(b, AllEnemies, ratio, if back { 0. } else { 20. }, true);
    effects.push(Effect::AttackFinish);
    if b.eidolons >= 6 {
        effects.push(set(LOSS, n(0.)));
    }
    effects.push(set(
        POINTS,
        Expr::Minimum {
            left: add(var(POINTS), n(1.)).into(),
            right: n(cap).into(),
        },
    ));
    effects.extend(after);
    Action {
        id: "fu_xuan.ultimate".into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 135.,
        energy_gain: 5.,
        effects,
    }
}

fn matrix(b: &CharacterBuild, ratio: f64, turns: f64) -> Vec<Effect> {
    // 刷新时扣除上一轮鉴知，避免反复施放把生命加成叠回自身。
    let mut effects = vec![
        set(
            HP,
            mul(
                Expr::Subtract {
                    left: Expr::MaxHp.into(),
                    right: var(HP).into(),
                },
                ratio,
            ),
        ),
        set(TURNS, n(turns)),
        apply(MATRIX, AllAllies),
        apply(KNOWLEDGE, AllAllies),
    ];
    if b.traces.b3 {
        effects.push(apply(CONTROL, AllAllies));
    }
    if b.eidolons >= 2 {
        effects.push(apply(GUARD, AllAllies));
    }
    effects
}

fn field(m: &mut Mechanics, b: &CharacterBuild, ratio: f64) -> Result<(), String> {
    define(m, MATRIX, vec![], 0)?;
    m.damage_shares.insert(MATRIX.into(), 0.65);
    let mut knowledge = vec![
        PropertyChange {
            property: Property::MaxHpFlat,
            value: var(HP),
        },
        prop(Property::Bonus(Attribute::CritRate), 2. * ratio),
    ];
    if b.eidolons >= 1 {
        knowledge.push(prop(Property::CritDamage, 0.3));
    }
    define(m, KNOWLEDGE, knowledge, 0)?;
    let mut clear = vec![
        remove(MATRIX),
        remove(KNOWLEDGE),
        set(HP, n(0.)),
        set(TURNS, n(0.)),
    ];
    if b.traces.b3 {
        define(m, CONTROL, vec![], 0)?;
        m.control_resists.insert(CONTROL.into());
        clear.push(remove(CONTROL));
    }
    if b.eidolons >= 2 {
        clear.push(remove(GUARD));
    }
    // 最后一回合选招时旧阵仍有效。自动战斗只在此前的回合跳过续阵。
    const HOLD: &str = "fu_xuan.hold_skill";
    define(m, HOLD, vec![], 1)?;
    listen(
        m,
        b,
        BattleEvent::TurnStart,
        true,
        vec![when(
            vec![has(MATRIX, SelfUnit)],
            vec![
                set(TURNS, add(var(TURNS), n(-1.))),
                when(
                    vec![compare(var(TURNS), Comparison::Greater, n(0.))],
                    vec![apply(HOLD, SelfUnit)],
                ),
            ],
        )],
    );
    listen(
        m,
        b,
        BattleEvent::TurnEnd,
        true,
        vec![when(
            vec![
                has(MATRIX, SelfUnit),
                compare(var(TURNS), Comparison::LessEqual, n(0.)),
            ],
            clear.clone(),
        )],
    );
    clear.push(remove(AURA));
    listen(m, b, BattleEvent::Death, true, clear);
    m.auto_skip_with_modifier
        .entry(b.owner.clone())
        .or_default()
        .insert(SKILL.into(), HOLD.into());
    let mut entering = vec![apply(MATRIX, EventTarget), apply(KNOWLEDGE, EventTarget)];
    for (enabled, id) in [(b.traces.b3, CONTROL), (b.eidolons >= 2, GUARD)] {
        if enabled {
            entering.push(when(vec![has(id, SelfUnit)], vec![apply(id, EventTarget)]));
        }
    }
    for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
        listen(
            m,
            b,
            event,
            false,
            vec![when(
                vec![Condition::EventTargetInTeam],
                vec![
                    apply(AURA, EventTarget),
                    when(vec![has(MATRIX, SelfUnit)], entering.clone()),
                ],
            )],
        );
    }
    listen(
        m,
        b,
        BattleEvent::Revive,
        true,
        vec![apply(AURA, AllAllies)],
    );
    Ok(())
}

fn restore(ratio: f64) -> Effect {
    let hp = health(SelfUnit, TargetHealthField::Hp);
    when(
        vec![
            compare(var(POINTS), Comparison::Greater, n(0.)),
            compare(hp.clone(), Comparison::Greater, n(0.)),
            compare(hp.clone(), Comparison::LessEqual, mul(Expr::MaxHp, 0.5)),
            Condition::CanFollowUp,
        ],
        vec![
            set(POINTS, add(var(POINTS), n(-1.))),
            Effect::DynamicHeal {
                amount: mul(
                    Expr::Subtract {
                        left: Expr::MaxHp.into(),
                        right: hp.into(),
                    },
                    ratio,
                ),
                target: SelfUnit,
            },
        ],
    )
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    b: &CharacterBuild,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    let e3 = 2 * u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let s = usize::from(b.levels.skill + e3 - 1);
    let t = usize::from(b.levels.talent + e3 - 1);
    let u = usize::from(b.levels.ultimate + 2 * e5 - 1);
    let ratio = [
        0.03, 0.033, 0.036, 0.039, 0.042, 0.045, 0.04875, 0.0525, 0.05625, 0.06, 0.063, 0.066,
    ][s];
    let reduction = [
        0.1, 0.108, 0.116, 0.124, 0.132, 0.14, 0.15, 0.16, 0.17, 0.18, 0.188, 0.196,
    ][t];
    let heal = [
        0.8, 0.81, 0.82, 0.83, 0.84, 0.85, 0.8625, 0.875, 0.8875, 0.9, 0.91, 0.92,
    ][t];
    let damage = [
        0.6, 0.64, 0.68, 0.72, 0.76, 0.8, 0.85, 0.9, 0.95, 1., 1.04, 1.08,
    ][u];
    define(m, AURA, vec![prop(Property::DamageReduction, reduction)], 0)?;
    passives(m, b, false)?;
    field(m, b, ratio)?;
    let mut opening = vec![set(POINTS, n(1.)), apply(AURA, AllAllies)];
    if b.technique || b.technique_uses > 0 {
        opening.extend(matrix(b, ratio, 2.));
    }
    opening.push(restore(heal));
    listen(m, b, BattleEvent::BattleStart, false, opening);
    for event in [BattleEvent::HpLost, BattleEvent::TurnStart] {
        listen(m, b, event, true, vec![restore(heal)]);
    }
    let mut skill = vec![];
    if b.traces.b1 {
        skill.push(when(
            vec![has(MATRIX, SelfUnit)],
            vec![Effect::RegenerateEnergy {
                amount: n(20.),
                target: SelfUnit,
            }],
        ));
    }
    skill.extend(matrix(b, ratio, 3.));
    let mut after = vec![];
    if b.traces.b2 {
        after.push(Effect::WithTargets {
            selection: TargetSelection {
                exclude_self: true,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::DynamicHeal {
                amount: add(mul(Expr::MaxHp, 0.05), n(133.)),
                target: ContextTarget,
            }],
        });
    }
    after.push(restore(heal));
    scene.allies[index].actions = vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 30.,
            effects: skill,
        },
        Action {
            id: "fu_xuan.basic".into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: hit(
                b,
                AbilityTarget,
                0.2 + 0.05 * f64::from(b.levels.basic + e5),
                10.,
                false,
            ),
        },
        ultimate(b, damage, 2., false, after),
    ];
    Ok(())
}
