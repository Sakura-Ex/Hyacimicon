//! 符玄（1208）。穷观阵按受击者处理分摊与回能，回天在动作结算后检查生命。
mod generated_ai;
use crate::{
    content::characters::{
        n,
        support::{change as prop, grant as apply, revoke},
    },
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

pub(crate) const MATRIX: ModifierKey = ModifierKey::new("fu_xuan_matrix");
pub(crate) const GUARD: ModifierKey = ModifierKey::new("fu_xuan_death_guard");
pub(crate) const POINTS: VariableKey = VariableKey::new(0, "fu_xuan.huitian");
const CONTROL: ModifierKey = ModifierKey::new("fu_xuan_control_resist");
const LOSS: VariableKey = VariableKey::new(1, "fu_xuan.hp_loss");
const AURA: ModifierKey = ModifierKey::new("fu_xuan.avoidance");
pub(crate) const TURNS: VariableKey = VariableKey::new(3, "fu_xuan.turns");
const KNOWLEDGE: ModifierKey = ModifierKey::new("fu_xuan.knowledge");
pub(crate) const HP: VariableKey = VariableKey::new(2, "fu_xuan.hp_bonus");
const BASIC: ActionKey = ActionKey::new("fu_xuan.basic");
const ULTIMATE: ActionKey = ActionKey::new("fu_xuan.ultimate");
const SKILL: ActionKey = ActionKey::new("fu_xuan.skill");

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
fn active(id: ModifierKey) -> Condition {
    compare(
        Expr::ModifierStacks {
            id: id.into(),
            target: SelfUnit,
        },
        Comparison::Greater,
        n(0.),
    )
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
pub(crate) fn definition(properties: Vec<PropertyChange>, ticks: u32) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        max_stacks: 1,
        stack_mode: StackMode::ReplaceBySource,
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
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    ticks: u32,
) -> Result<(), String> {
    scene
        .register_modifier(id.name(), definition(properties, ticks), None)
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

/// 在穷观阵定义登记后调用。受击回能由直接持阵者触发，回复给施加阵法的符玄。
pub(crate) fn passives(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    rules: Protection,
) -> Result<(), String> {
    // 前后台的鉴知都读取施加者符玄的生命加成，回天次数也由本人持有。
    scene.declare_variable(POINTS)?;
    scene.declare_variable(HP)?;
    if b.eidolons >= 2 {
        scene
            .register_death_guard(
                GUARD.name(),
                definition(vec![], 0),
                rules.fraction,
                rules.heal_first,
            )
            .map_err(conflict)?;
    }
    let amount = rules.attack_energy + if b.eidolons >= 4 { 5. } else { 0. };
    if amount > 0. {
        let mut conditions = vec![Condition::EventTargetInTeam];
        if !rules.include_self {
            conditions.push(Condition::Not {
                condition: Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                }
                .into(),
            });
        }
        let effects = vec![when(
            conditions,
            vec![Effect::RegenerateEnergy {
                amount: n(amount),
                target: SelfUnit,
            }],
        )];
        scene.add_modifier_trigger(
            MATRIX.name(),
            ModifierTrigger {
                event: BattleEvent::UnitAttacked,
                effects,
            },
        )?;
    }
    if b.eidolons >= 6 {
        scene.declare_variable(LOSS)?;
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
                vec![LOSS.set(Expr::Minimum {
                    left: add(LOSS.read_or(0.), loss).into(),
                    right: mul(Expr::MaxHp, 1.2).into(),
                })],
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
            mul(LOSS.read_or(0.), 2.)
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

/// 构造终结技，在群攻结算后按当前形态处理回天次数与队友治疗。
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
        effects.push(LOSS.set(n(0.)));
    }
    effects.push(POINTS.set(Expr::Minimum {
        left: add(POINTS.read_or(0.), n(1.)).into(),
        right: n(cap).into(),
    }));
    effects.extend(after);
    Action {
        id: ULTIMATE.into(),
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
        HP.set(mul(
            Expr::Subtract {
                left: Expr::MaxHp.into(),
                right: HP.read_or(0.).into(),
            },
            ratio,
        )),
        TURNS.set(n(turns)),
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
    scene.declare_variable(TURNS)?;
    let mut knowledge = vec![
        PropertyChange {
            property: Property::MaxHpFlat,
            value: HP.read_or(0.),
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
            .register_control_resist(CONTROL.name(), definition(vec![], 0))
            .map_err(conflict)?;
        clear.push(revoke(CONTROL));
    }
    if b.eidolons >= 2 {
        clear.push(revoke(GUARD));
    }
    // 阵主阵亡时只能通过死亡事件目标写回自身变量，防止复活后再扣一次旧鉴知。
    let mut close = clear.clone();
    close.extend([HP.set(n(0.)), TURNS.set(n(0.))]);
    let mut death = clear;
    death.extend([HP, TURNS].map(|key| Effect::SetDynamicValue {
        key: key.into(),
        target: EventTarget,
        value: n(0.),
    }));
    // 最后一回合选招时旧阵仍有效。自动战斗只在此前的回合跳过续阵。
    const HOLD: ModifierKey = ModifierKey::new("fu_xuan.hold_skill");
    define(scene, HOLD, vec![], 1)?;
    listen(
        scene,
        BattleEvent::TurnStart,
        true,
        vec![when(
            vec![active(MATRIX)],
            vec![
                TURNS.set(add(TURNS.read_or(0.), n(-1.))),
                when(
                    vec![compare(TURNS.read_or(0.), Comparison::Greater, n(0.))],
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
                active(MATRIX),
                compare(TURNS.read_or(0.), Comparison::LessEqual, n(0.)),
            ],
            close,
        )],
    );
    death.extend([revoke(HOLD), revoke(AURA)]);
    listen(scene, BattleEvent::Death, true, death);
    scene.auto_skip_with_modifier(SKILL.name(), HOLD.name());
    let mut entering = vec![apply(MATRIX, EventTarget), apply(KNOWLEDGE, EventTarget)];
    for (enabled, id) in [(b.traces.b3, CONTROL), (b.eidolons >= 2, GUARD)] {
        if enabled {
            entering.push(when(vec![active(id)], vec![apply(id, EventTarget)]));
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
                    when(vec![active(MATRIX)], entering.clone()),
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
    const RESTORE: ActionKey = ActionKey::new("fu_xuan.restore");
    let hp = health(SelfUnit, TargetHealthField::Hp);
    scene.set_insert_ability_priority(RESTORE.name(), InsertAbilityPriority::HealSelf);
    scene.add_persistent_listener(
        Condition::All {
            conditions: vec![
                compare(POINTS.read_or(0.), Comparison::Greater, n(0.)),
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
            POINTS.set(add(POINTS.read_or(0.), n(-1.))),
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

/// 登记本体动作和穷观阵，启用秘技时在开场布阵。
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
    scene
        .register_damage_share(MATRIX.name(), definition(vec![], 0), 0.65)
        .map_err(conflict)?;
    passives(
        scene,
        b,
        Protection {
            fraction: 0.7,
            heal_first: false,
            attack_energy: 0.,
            include_self: false,
            loss_condition: active(MATRIX),
        },
    )?;
    field(scene, b, ratio)?;
    let mut opening = vec![
        POINTS.set(n(1.)),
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
            vec![active(MATRIX)],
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
    // Add10_Fuxuan_BuffBPSkill 是乘组，非刷新期为零，开启时乘 20。
    let basic = BASIC;

    generated_ai::install(scene, basic, SKILL, Element::Quantum);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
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
            id: BASIC.into(),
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
