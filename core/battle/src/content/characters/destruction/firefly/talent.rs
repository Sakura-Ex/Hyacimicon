//! 天赋按当前生命重算减伤。完全燃烧期间固定采用最大值，退出时重读生命。
use super::*;

fn prop(property: Property, value: Expr) -> PropertyChange {
    PropertyChange { property, value }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    let weak = id == FIRE_WEAKNESS;
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                lifetime: weak.then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: if id == SUPER { 3 } else { 1 },
            },
            weak.then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Firefly modifier {id}"))
}

/// 行迹按攻击力基本区的整十点换算，避免额外区转化互相放大。
fn conversion() -> Expr {
    let attack = Expr::Attribute {
        stat: Attribute::Attack,
        read: Read::Basic,
    };
    let excess = Expr::Maximum {
        left: n(0.).into(),
        right: add(attack, n(-1800.)).into(),
    };
    times(
        Expr::Floor {
            value: Expr::Divide {
                left: excess.into(),
                right: n(10.).into(),
            }
            .into(),
        },
        0.008,
    )
}

fn reduction(max: f64) -> Expr {
    let ratio = Expr::Divide {
        left: Expr::TargetHealth {
            target: SelfUnit,
            field: TargetHealthField::Hp,
        }
        .into(),
        right: Expr::MaxHp.into(),
    };
    times(
        Expr::Minimum {
            left: n(1.).into(),
            right: times(add(n(1.), times(ratio, -1.)), 1.25).into(),
        },
        max,
    )
}

fn statuses(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    permanent: bool,
) -> Result<(), String> {
    let bonus = 2 * u8::from(b.eidolons >= 5);
    let ult = growth(b.levels.ultimate + bonus);
    let talent = growth(b.levels.talent + bonus);
    let max = 0.2 + 0.02 * talent;
    let mut active = vec![
        prop(Property::Bonus(Attribute::Speed), n(30. + 3. * ult)),
        prop(Property::DamageReduction, n(max)),
        prop(
            Property::EffectRes,
            n(0.1 + 0.02 * talent + if b.eidolons >= 4 { 0.5 } else { 0. }),
        ),
    ];
    if b.traces.b1 {
        active.push(prop(Property::Bonus(Attribute::BreakEffect), n(0.25)));
    }
    if b.eidolons >= 6 {
        active.push(prop(
            Property::ElementResistancePenetration(Element::Fire),
            n(0.2),
        ));
    }
    register(scene, COMBUSTION, active)?;
    if !permanent {
        register(
            scene,
            GUARD,
            vec![prop(Property::DamageReduction, reduction(max))],
        )?;
    }
    register(
        scene,
        VULNERABLE,
        vec![prop(Property::BreakVulnerability, n(0.1 + 0.01 * ult))],
    )?;
    register(scene, FIRE_WEAKNESS, vec![])?;
    scene.register_weaknesses(FIRE_WEAKNESS, vec![Element::Fire]);
    if b.eidolons >= 1 {
        register(
            scene,
            PIERCE,
            vec![prop(Property::Bonus(Attribute::DefenseIgnore), n(0.15))],
        )?;
    }
    if b.traces.b2 {
        register(scene, SUPER, vec![prop(Property::AttackSuperBreak, n(0.5))])?;
    }
    if b.traces.b3 {
        register(
            scene,
            CONVERSION,
            vec![prop(
                Property::conversion(Attribute::BreakEffect),
                conversion(),
            )],
        )?;
    }
    Ok(())
}

fn own(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, event, effects)
    }
}

/// 二魂在自然回合开始时重置。一次扩散可按击破人数多次延长计时条，额外回合只申请一次。
fn on_hit(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, permanent: bool) {
    let owner = scene.owner().to_owned();
    let mut rewards = vec![];
    if b.eidolons >= 2 {
        scene.add_trigger(own(&owner, BattleEvent::TurnStart, vec![EXTRA.set(n(0.))]));
        rewards.push(when(
            compare(EXTRA.read(), Comparison::Equal, 0.),
            vec![
                EXTRA.set(n(1.)),
                Effect::RequestExtraTurn {
                    priority: InsertActionPriority::Chain,
                },
            ],
        ));
    }
    for event in [BattleEvent::EnemyDefeated, BattleEvent::Break] {
        if event == BattleEvent::Break && b.traces.b1 && !permanent {
            rewards.push(when(
                compare(DELAYS.read(), Comparison::Less, 3.),
                vec![
                    // 剩余行动值由计时条维护，延长次数记在流萤本人槽中。
                    timer(add(REMAINING_AV.read(), n(1000. / 70.))),
                    DELAYS.set(add(DELAYS.read(), n(1.))),
                ],
            ));
        }
        if rewards.is_empty() {
            continue;
        }
        for action in [ENHANCED_BASIC, ENHANCED_SKILL] {
            let source = Condition::All {
                conditions: vec![
                    burning(),
                    Condition::EventSourceInTeam,
                    Condition::Not {
                        condition: Box::new(Condition::EventSourceIsTeammate),
                    },
                ],
            };
            scene.add_trigger(Trigger {
                action: Some(action.into()),
                ..Trigger::new(&owner, event, vec![when(source, rewards.clone())])
            });
        }
    }
}

/// 开战能量保底只执行一次。复活时恢复常驻效果，死亡时取消尚未到期的倒计时。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    permanent: bool,
) -> Result<(), String> {
    statuses(scene, b, permanent)?;
    scene.declare_variable(REMAINING_AV)?;
    scene.set_variable(DELAYS, 0.)?;
    scene.set_variable(EXTRA, 0.)?;
    let owner = scene.owner().to_owned();
    let mut opening = vec![];
    if b.traces.b3 {
        opening.push(grant(CONVERSION, SelfUnit));
    }
    if permanent {
        opening.push(grant(COMBUSTION, SelfUnit));
    } else {
        opening.push(grant(GUARD, SelfUnit));
        scene.add_trigger(own(
            &owner,
            BattleEvent::HpChanged,
            vec![when(
                Condition::Not {
                    condition: Box::new(burning()),
                },
                vec![grant(GUARD, SelfUnit)],
            )],
        ));
        scene.add_trigger(own(
            &owner,
            BattleEvent::Death,
            vec![timer(n(0.)), remove(COMBUSTION)],
        ));
        scene.add_trigger(Trigger::on_timer(
            &owner,
            TIMER,
            vec![remove(COMBUSTION), grant(GUARD, SelfUnit)],
        ));
    }
    scene.add_trigger(own(&owner, BattleEvent::Revive, opening.clone()));
    let energy = Expr::TargetEnergy { target: SelfUnit };
    opening.push(when(
        compare(energy.clone(), Comparison::Less, 120.),
        vec![Effect::DynamicEnergy {
            amount: add(n(120.), times(energy.clone(), -1.)),
            target: SelfUnit,
        }],
    ));
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    scene.add_trigger(own(
        &owner,
        BattleEvent::EnergyGained,
        vec![when(
            compare(energy, Comparison::GreaterEqual, 240.),
            vec![Effect::Dispel {
                kind: StatusKind::Debuff,
                count: None,
                target: SelfUnit,
            }],
        )],
    ));
    on_hit(scene, b, permanent);
    Ok(())
}
