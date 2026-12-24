//! 4.7 AvatarSkillConfig 120801–04/07、AvatarSkillTreeConfig 1208101–03、
//! AvatarRankConfig 与 Avatar_FuXuan_00_Ability。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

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
fn revoke(id: &str) -> Effect {
    Effect::RevokeModifier { id: id.into() }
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
    scene: &mut CharacterSetup<'_>,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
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
pub(crate) fn definition(properties: Vec<PropertyChange>, ticks: u32) -> ModifierDefinition {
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
    }
}

pub(crate) fn conflict(id: &str) -> String {
    format!("conflicting Fu Xuan modifier {id}")
}

pub(crate) fn define(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: u32,
) -> Result<(), String> {
    scene
        .register_modifier(id, definition(properties, ticks), None)
        .map_err(conflict)
}

/// 命中回复、死亡保护和六魂失血统计各自指定范围。
pub(crate) struct Protection {
    pub fraction: f64,
    pub heal_first: bool,
    pub attack_energy: f64,
    pub include_self: bool,
    pub loss_condition: Condition,
}

pub(crate) fn passives(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    rules: Protection,
) -> Result<(), String> {
    if b.eidolons >= 2 {
        scene
            .register_death_guard(
                GUARD,
                definition(vec![], 0),
                rules.fraction,
                rules.heal_first,
            )
            .map_err(conflict)?;
    }
    let amount = rules.attack_energy + if b.eidolons >= 4 { 5. } else { 0. };
    if amount > 0. {
        let mut conditions = vec![Condition::EventTargetInTeam, has(MATRIX, EventTarget)];
        if !rules.include_self {
            conditions.push(Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                }
                .into(),
            });
        }
        listen(
            scene,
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
        let conditions = vec![Condition::EventTargetInTeam, rules.loss_condition];
        let loss = Expr::Event {
            field: EventValue::HpLoss,
        };
        listen(
            scene,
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
    toughness: f64,
    after: Vec<Effect>,
) -> Action {
    let mut effects = hit(b, AllEnemies, ratio, toughness, true);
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

/// 阵和常驻减伤覆盖所有在场友方。阵主也要获得阵标记才能在本人回合计时。
fn field_allies(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::AllIncludingUnselectable,
            ..TargetSelection::new(TargetSide::Friendly)
        },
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
    ];
    let mut grants = vec![
        apply(MATRIX, ContextTarget),
        apply(KNOWLEDGE, ContextTarget),
    ];
    if b.traces.b3 {
        grants.push(apply(CONTROL, ContextTarget));
    }
    if b.eidolons >= 2 {
        grants.push(apply(GUARD, ContextTarget));
    }
    effects.push(field_allies(grants));
    effects
}

fn field(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, ratio: f64) -> Result<(), String> {
    scene
        .register_damage_share(MATRIX, definition(vec![], 0), 0.65)
        .map_err(conflict)?;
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
    define(scene, KNOWLEDGE, knowledge, 0)?;
    // 受限的队友和刚阵亡的阵主也可能持有阵。按施加来源撤销整套状态。
    let mut clear = vec![revoke(MATRIX), revoke(KNOWLEDGE)];
    if b.traces.b3 {
        scene
            .register_control_resist(CONTROL, definition(vec![], 0))
            .map_err(conflict)?;
        clear.push(revoke(CONTROL));
    }
    if b.eidolons >= 2 {
        clear.push(revoke(GUARD));
    }
    // 阵主阵亡时只能通过死亡事件目标写回自身变量，防止复活后再扣一次旧鉴知。
    let close = |target| {
        let mut effects = clear.clone();
        effects.extend([HP, TURNS].map(|key| Effect::SetDynamicValue {
            key: key.into(),
            target,
            value: n(0.),
        }));
        effects
    };
    // 最后一回合选招时旧阵仍有效。自动战斗只在此前的回合跳过续阵。
    const HOLD: &str = "fu_xuan.hold_skill";
    define(scene, HOLD, vec![], 1)?;
    listen(
        scene,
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
        scene,
        BattleEvent::TurnEnd,
        true,
        vec![when(
            vec![
                has(MATRIX, SelfUnit),
                compare(var(TURNS), Comparison::LessEqual, n(0.)),
            ],
            close(SelfUnit),
        )],
    );
    let mut death = close(EventTarget);
    death.extend([revoke(HOLD), revoke(AURA)]);
    listen(scene, BattleEvent::Death, true, death);
    scene.auto_skip_with_modifier(SKILL, HOLD);
    let mut entering = vec![apply(MATRIX, EventTarget), apply(KNOWLEDGE, EventTarget)];
    for (enabled, id) in [(b.traces.b3, CONTROL), (b.eidolons >= 2, GUARD)] {
        if enabled {
            entering.push(when(vec![has(id, SelfUnit)], vec![apply(id, EventTarget)]));
        }
    }
    for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
        listen(
            scene,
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
        scene,
        BattleEvent::Revive,
        true,
        vec![field_allies(vec![apply(AURA, ContextTarget)])],
    );
    Ok(())
}

/// 反转在完整动作后按实际已损生命结算。本人死亡时不能借此自救。
fn restore(scene: &mut CharacterSetup<'_>, ratio: f64) -> Action {
    const RESTORE: &str = "fu_xuan.restore";
    let hp = health(SelfUnit, TargetHealthField::Hp);
    scene.set_insert_ability_priority(RESTORE, InsertAbilityPriority::HealSelf);
    scene.add_persistent_listener(
        Condition::All {
            conditions: vec![
                compare(var(POINTS), Comparison::Greater, n(0.)),
                compare(hp.clone(), Comparison::Greater, n(0.)),
                compare(hp.clone(), Comparison::LessEqual, mul(Expr::MaxHp, 0.5)),
            ],
        },
        PersistentResponse::InsertEffects {
            action: RESTORE.into(),
        },
    );
    listen(
        scene,
        BattleEvent::HpLost,
        true,
        vec![Effect::request_insert_effects(RESTORE)],
    );
    Action::insert_effects(
        RESTORE,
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

pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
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
    define(
        scene,
        AURA,
        vec![prop(Property::DamageReduction, reduction)],
        0,
    )?;
    passives(
        scene,
        b,
        Protection {
            fraction: 0.7,
            heal_first: false,
            attack_energy: 0.,
            include_self: false,
            loss_condition: has(MATRIX, SelfUnit),
        },
    )?;
    field(scene, b, ratio)?;
    let mut opening = vec![
        set(POINTS, n(1.)),
        field_allies(vec![apply(AURA, ContextTarget)]),
    ];
    if b.technique || b.technique_uses > 0 {
        opening.extend(matrix(b, ratio, 2.));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    let restore = restore(scene, heal);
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
    scene.set_actions(vec![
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
        ultimate(b, damage, 2., 20., after),
        restore,
    ]);
    Ok(())
}
