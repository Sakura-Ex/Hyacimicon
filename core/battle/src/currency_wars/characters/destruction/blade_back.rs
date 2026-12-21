//! 4.7 S2 后台刃 120502。dfdfe3337 的 GridFightRoleStar、BackBESkillConfig、
//! BackRoleRank、RankAttachment 和 BattleEvent_GridFight_S2_Ren_00 的 Ability、Config。
use crate::{
    characters::destruction::blade::{consume, hit, splash},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const BASIC: &str = "blade.basic";
const ULT: &str = "blade.ultimate";
const FOLLOW: &str = "blade.follow";
const CHARGE: &str = "blade.charge";
const SNAPSHOT: &str = "blade.back.loss_snapshot";
const TOTAL: &str = "blade.back.front_loss";
const PENDING: &str = "blade.back.pending_ultimate";
const ABOVE: &str = "blade.back.above_half";
const PASSIVE: &str = "blade.back.passive";
const REVIVE: &str = "blade.back.revive";
const RANK4: &str = "blade.back.rank4";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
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
fn cmp(left: Expr, comparison: Comparison, right: Expr) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right,
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn hp() -> Expr {
    Expr::TargetHealth {
        target: SelfUnit,
        field: TargetHealthField::Hp,
    }
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn actions(input: &CharacterBuild, i: usize, cost: f64) -> [Action; 3] {
    // Skill11 主目标两段，邻位一段。三个后台动作均无 ModifySPNew。
    let mut basic = vec![consume(0.1)];
    for _ in 0..2 {
        basic.extend(hit(
            input,
            AbilityTarget,
            AttackType::Direct,
            [1.7, 2.125, 3.06][i] / 2.,
            n(0.),
            10.,
        ));
    }
    basic.push(splash(hit(
        input,
        ContextTarget,
        AttackType::Direct,
        [0.7, 0.875, 1.26][i],
        n(0.),
        10.,
    )));
    basic.push(Effect::AttackFinish);

    // Skill03 在伤害前截取累计失血，主副目标共用同一个上限。
    let loss = Expr::Minimum {
        left: Expr::AccumulatedHpLoss.into(),
        right: mul(Expr::MaxHp, n([1.2, 1.5, 2.16][i])).into(),
    };
    let mut ult = vec![
        set(SNAPSHOT, loss),
        set(
            PENDING,
            Expr::Maximum {
                left: n(0.).into(),
                right: add(var(PENDING), n(-1.)).into(),
            },
        ),
    ];
    ult.extend(hit(
        input,
        AbilityTarget,
        AttackType::Ultimate,
        [2., 2.5, 3.6][i],
        mul(var(SNAPSHOT), n([1.6, 2., 2.88][i])),
        20.,
    ));
    ult.push(splash(hit(
        input,
        ContextTarget,
        AttackType::Ultimate,
        [0.8, 1., 1.44][i],
        mul(var(SNAPSHOT), n([0.8, 1., 1.44][i])),
        20.,
    )));
    ult.extend([
        Effect::ResetHpLoss { target: SelfUnit },
        set(SNAPSHOT, n(0.)),
        Effect::AttackFinish,
    ]);

    // Passive1Atk 在三段结算后清空，追击自身的耗血发生在满层时。
    let mut follow = vec![consume(0.1)];
    let ratio = [1.8, 2.25, 3.24][i] + if input.eidolons >= 6 { 0.5 } else { 0. };
    for share in [0.33, 0.33, 0.34] {
        follow.extend(hit(
            input,
            AllEnemies,
            AttackType::Insert,
            ratio * share,
            n(0.),
            10. * share,
        ));
    }
    follow.extend([Effect::AttackFinish, set(CHARGE, n(0.))]);
    let action = |id: &str, kind, energy_cost, effects| Action {
        id: id.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost,
        energy_gain: 0.,
        effects,
    };
    [
        action(BASIC, ActionKind::Basic, 0., basic),
        action(ULT, ActionKind::Ultimate, cost, ult),
        action(FOLLOW, ActionKind::FollowUp, 0., follow),
    ]
}

// Ability 1095、1560–1662 分别累计前台受击和主动耗血，含忆灵。敌方也有前排。
fn record(field: EventValue) -> Effect {
    let mut conditions = vec![
        Condition::EventTargetInTeam,
        Condition::EventTargetOnRow {
            row: BattleRow::Front,
        },
    ];
    if field == EventValue::Damage {
        for attack_type in [AttackType::TrueDamage, AttackType::Dot] {
            conditions.push(Condition::Not {
                condition: Condition::HitAttackType { attack_type }.into(),
            });
        }
    }
    when(
        Condition::All { conditions },
        vec![set(TOTAL, add(var(TOTAL), Expr::Event { field }))],
    )
}

// 1670–1872 行动开始清零，结束时将两项合计转为一次耗血，上限按本次行动计算。
fn settle() -> Effect {
    let steps = Expr::Floor {
        value: Expr::Divide {
            left: Expr::Maximum {
                left: n(0.).into(),
                right: add(Expr::MaxHp, n(-12000.)).into(),
            }
            .into(),
            right: n(1000.).into(),
        }
        .into(),
    };
    let value = Expr::Minimum {
        left: mul(var(TOTAL), add(n(1.), mul(steps, n(0.01)))).into(),
        right: mul(Expr::MaxHp, n(0.25)).into(),
    };
    when(
        cmp(var(TOTAL), Comparison::Greater, n(0.)),
        vec![
            Effect::ConsumeHp {
                cost: HpCost::Amount { value },
                minimum_hp: 0.,
                target: SelfUnit,
            },
            set(TOTAL, n(0.)),
        ],
    )
}

fn release_ultimate() -> Effect {
    when(
        Condition::All {
            conditions: vec![
                Condition::HasSelectableEnemy,
                cmp(var(PENDING), Comparison::Greater, n(0.)),
            ],
        },
        vec![Effect::Request {
            kind: RequestKind::FreeUltimate,
            action: Some(ULT.into()),
            target: SelfUnit,
        }],
    )
}

fn revive(rank4: bool) -> Effect {
    let mut effects = vec![
        Effect::SetHpFraction {
            fraction: 1.,
            target: SelfUnit,
        },
        apply(REVIVE, SelfUnit),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 0,
                },
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![apply(REVIVE, ContextTarget)],
        },
        set(PENDING, add(var(PENDING), n(1.))),
    ];
    if rank4 {
        effects.push(set(ABOVE, n(1.)));
    }
    effects.push(release_ultimate());
    when(
        cmp(hp(), Comparison::Less, mul(Expr::MaxHp, n(0.01))),
        effects,
    )
}

fn follow_up(cap: f64) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                Condition::HasSelectableEnemy,
                Condition::CanFollowUp,
                cmp(var(CHARGE), Comparison::GreaterEqual, n(cap)),
            ],
        },
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    )
}

fn on_loss(cap: f64, rank4: bool) -> Vec<Effect> {
    // 26–30 的锁血在 HpLost 内处理，保留已记录的实际失血；700 的 SetHP 随后回满。
    let mut effects = vec![Effect::RestoreEventHp { fraction: 0.001 }];
    if rank4 {
        effects.push(when(
            Condition::All {
                conditions: vec![
                    cmp(var(ABOVE), Comparison::Greater, n(0.)),
                    cmp(hp(), Comparison::LessEqual, mul(Expr::MaxHp, n(0.5))),
                ],
            },
            vec![set(ABOVE, n(0.)), apply(RANK4, SelfUnit)],
        ));
    }
    effects.push(revive(rank4));
    effects.push(when(
        Condition::All {
            conditions: vec![
                Condition::EventFlag {
                    flag: EventFlag::HpConsumption,
                },
                cmp(var(CHARGE), Comparison::Less, n(cap)),
            ],
        },
        vec![set(CHARGE, add(var(CHARGE), n(1.))), follow_up(cap)],
    ));
    effects
}

fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Blade requires 1 to 3 stars".into()),
    };
    let unit = &mut scene.allies[index];
    let owner = &unit.id;
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Blade panel")?;
    panel.front.base = [175., 245., 400.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 0.5;
    panel.correction_per_eidolon = 0.05;
    let rank4 = input.eidolons >= 4;
    let cap = if input.eidolons >= 6 { 4. } else { 5. };
    let vars = m.dynamic_values.entry(owner.clone()).or_default();
    for key in [CHARGE, TOTAL, PENDING, SNAPSHOT] {
        if vars.insert(key.into(), 0.).is_some() {
            return Err(format!("conflicting Blade variable {key}"));
        }
    }
    if rank4 && vars.insert(ABOVE.into(), 1.).is_some() {
        return Err("conflicting Blade half HP state".into());
    }
    let mut register = |id: &str, properties, max_stacks| -> Result<(), String> {
        if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
            return Err(format!("conflicting Blade modifier {id}"));
        }
        m.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                properties,
                max_stacks,
                stack_mode: StackMode::AddBySource,
                lifetime: None,
                burn_ratio: None,
            },
        );
        Ok(())
    };
    // 基础生命和速度使用组装面板。StageAbility 再按 Skill11 第四项提高后台速度。
    let mut passive = vec![
        bonus(Property::DamageBonus, 0.4),
        PropertyChange {
            property: Property::Conversion {
                target: Attribute::Speed,
                layer: Layer::Extra,
            },
            value: mul(
                Expr::Attribute {
                    stat: Attribute::Speed,
                    read: Read::Basic,
                },
                n([0.6, 1., 1.4][i]),
            ),
        },
    ];
    if input.eidolons >= 1 {
        passive.push(bonus(Property::DamageBonus, 0.2));
    }
    if input.eidolons >= 2 {
        passive.push(bonus(Property::Bonus(Attribute::CritRate), 0.15));
    }
    for rank in [3, 5] {
        if input.eidolons >= rank {
            passive.push(bonus(
                Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                0.08,
            ));
        }
    }
    register(PASSIVE, passive, 1)?;
    register(
        REVIVE,
        vec![bonus(Property::DamageBonus, [0.1, 0.15, 0.2][i])],
        u32::MAX,
    )?;
    if rank4 {
        register(RANK4, vec![bonus(Property::MaxHpRatio, 0.2)], 2)?;
    }
    let trigger = |event, subject: Option<&str>, effects| Trigger {
        owner: owner.clone(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        effects,
        uses: 0,
        expires_on: None,
        duration: 0,
    };
    let opening = vec![consume(0.5), apply(PASSIVE, SelfUnit)];
    m.triggers.extend([
        trigger(BattleEvent::BattleStart, None, opening.clone()),
        trigger(BattleEvent::Revive, Some(owner), opening),
        trigger(BattleEvent::HpLost, Some(owner), on_loss(cap, rank4)),
        trigger(BattleEvent::ActionStart, None, vec![set(TOTAL, n(0.))]),
        trigger(
            BattleEvent::DamageResolved,
            None,
            vec![record(EventValue::Damage)],
        ),
        trigger(
            BattleEvent::HpConsumed,
            None,
            vec![record(EventValue::HpConsumed)],
        ),
        trigger(BattleEvent::ActionEnd, None, vec![settle()]),
    ]);
    if rank4 {
        m.triggers.push(trigger(
            BattleEvent::Heal,
            None,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::TargetIsSelf,
                        },
                        cmp(hp(), Comparison::Greater, mul(Expr::MaxHp, n(0.5))),
                    ],
                },
                vec![set(ABOVE, n(1.))],
            )],
        ));
    }
    // 自身回满和增伤不依赖敌人存活。清波或受控时保留待释放次数与满层充能。
    for event in [
        BattleEvent::TurnStart,
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        m.triggers.push(trigger(
            event,
            None,
            vec![release_ultimate(), revive(rank4), follow_up(cap)],
        ));
    }
    m.automatic_allies.insert(owner.clone());
    m.trigger_only_ultimates.insert(owner.clone());
    unit.actions.extend(actions(input, i, unit.max_energy));
    Ok(())
}
