//! 新蕊的获取、死龙供血和遗世冥域。治疗额度按受疗者分别累计，任意动作结束后重置。
use super::*;

const SPEED: ModifierKey = ModifierKey::new("castorice/speed");
const HEAL: ModifierKey = ModifierKey::new("castorice/healing");
const PEN: ModifierKey = ModifierKey::new("castorice/quantum_penetration");
const RES_DOWN: ModifierKey = ModifierKey::new("castorice/resistance_down");
const COUNT: VariableKey = VariableKey::new(3, "castorice/members");
const RATE: VariableKey = VariableKey::new(4, "castorice/rate");
const AMOUNT: VariableKey = VariableKey::new(5, "castorice/converted");
/// 每位受疗者本次行动内已转化的点数。
const HEALED: VariableKey = VariableKey::new(6, "castorice/healed");

/// 交给终结技资源入口统一处理普通上限和昔涟祝福的临时上限。
pub(super) fn gain(amount: Expr) -> Effect {
    Effect::UltimateResource {
        amount,
        target: SelfUnit,
    }
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    property: Option<(Property, f64)>,
) -> Result<(), String> {
    let talent = key == TALENT;
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: if talent {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks: if talent { 3 } else { 1 },
                lifetime: talent.then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 3,
                }),
                properties: property
                    .into_iter()
                    .map(|(property, value)| PropertyChange {
                        property,
                        value: n(value),
                    })
                    .collect(),
            },
            None,
        )
        .map_err(|id| format!("duplicate Castorice modifier {id}"))
}

/// S2 在实际获得新蕊时重新统计前后台在场角色。忆灵不计入人数。
fn roster_gain(kit: &Kit, amount: Expr) -> Vec<Effect> {
    if !kit.front {
        return vec![gain(amount)];
    }
    let mut effects = vec![
        set(COUNT.name(), n(0.)),
        set(RATE.name(), n(1.)),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![when(
                Condition::ContextTargetIsCharacter,
                vec![set(COUNT.name(), add(var(COUNT.name()), n(1.)))],
            )],
        },
    ];
    for (i, bonus) in kit.extra.iter().enumerate() {
        effects.push(when(
            Condition::Compare {
                left: var(COUNT.name()),
                comparison: if i == 0 {
                    Comparison::LessEqual
                } else {
                    Comparison::Equal
                },
                right: n((4 + i) as f64),
            },
            vec![set(RATE.name(), n(1. + bonus))],
        ));
    }
    effects.push(gain(mul(amount, var(RATE.name()))));
    effects
}

/// 龙在场时将损血补给龙，S2 在补给前计算超过龙血上限的部分。
/// 行迹的治疗转化独立于损血，不享受小队人数加成。
fn convert(kit: &Kit, amount: Expr, loss: bool) -> Effect {
    let mut supply = vec![];
    if kit.front && loss {
        let excess = Expr::Maximum {
            left: n(0.).into(),
            right: sub(add(hp(OwnedMemosprite), amount.clone()), n(kit.maximum)).into(),
        };
        supply.push(set(OVERFLOW.name(), add(var(OVERFLOW.name()), excess)));
    }
    supply.push(Effect::SupplyMemospriteHp {
        target: OwnedMemosprite,
        amount: amount.clone(),
    });
    Effect::Conditional {
        condition: has(FIELD, SelfUnit),
        then_effects: vec![when(has(DRAGON, OwnedMemosprite), supply)],
        else_effects: if loss {
            roster_gain(kit, amount)
        } else {
            vec![gain(amount)]
        },
    }
}

fn eligible() -> Condition {
    Condition::All {
        conditions: vec![
            Condition::EventTargetInTeam,
            Condition::Compare {
                left: Expr::ModifierStacks {
                    id: DRAGON.into(),
                    target: EventTarget,
                },
                comparison: Comparison::Equal,
                right: n(0.),
            },
        ],
    }
}

/// 以施加治疗量计算转化，包括溢出治疗。每名受疗者上限为通常新蕊上限的 12%。
fn healing(scene: &mut CharacterSetup<'_>, kit: &Kit) {
    let used = Expr::TargetVariable {
        key: HEALED.into(),
        target: EventTarget,
        default: 0.,
    };
    let amount = min(
        Expr::Event {
            field: EventValue::Healing,
        },
        sub(n(kit.maximum * 0.12), used.clone()),
    );
    listen(
        scene,
        BattleEvent::Heal,
        None,
        vec![when(
            eligible(),
            vec![
                set(AMOUNT.name(), amount),
                Effect::SetDynamicValue {
                    key: HEALED.into(),
                    target: EventTarget,
                    value: min(
                        n(kit.maximum * 0.12),
                        add(
                            used,
                            Expr::Event {
                                field: EventValue::Healing,
                            },
                        ),
                    ),
                },
                convert(kit, var(AMOUNT.name()), false),
            ],
        )],
    );
    listen(
        scene,
        BattleEvent::ActionEnd,
        None,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::SetDynamicValue {
                target: ContextTarget,
                key: HEALED.into(),
                value: n(0.),
            }],
        }],
    );
}

fn speed() -> Effect {
    Effect::Conditional {
        condition: Condition::Compare {
            left: hp(SelfUnit),
            comparison: Comparison::GreaterEqual,
            right: mul(Expr::MaxHp, n(0.5)),
        },
        then_effects: vec![apply(SPEED, SelfUnit)],
        else_effects: vec![remove(SPEED, SelfUnit)],
    }
}

/// 主人增伤由死龙动态继承。遗世冥域在敌方逐个降低抗性，换波和补位时补挂。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    kit: &Kit,
    id: &str,
) -> Result<(), String> {
    for key in [COUNT, RATE, AMOUNT] {
        scene.set_variable(key, 0.)?;
    }
    register(scene, DRAGON, None)?;
    register(scene, FIELD, None)?;
    register(
        scene,
        RES_DOWN,
        Some((Property::Bonus(Attribute::Resistance), -kit.resistance)),
    )?;
    register(scene, TALENT, Some((Property::DamageBonus, kit.talent)))?;
    let mut enter = vec![
        apply(DRAGON, EventTarget),
        apply(FIELD, SelfUnit),
        apply(RES_DOWN, Target::EnemyAuraRecipients),
    ];
    let mut exit = vec![
        remove(FIELD, SelfUnit),
        remove(RES_DOWN, Target::EnemyAuraRecipients),
    ];
    for event in [
        BattleEvent::EnemyEntered,
        BattleEvent::EnemyPhaseChanged,
        BattleEvent::Revive,
    ] {
        listen(
            scene,
            event,
            None,
            vec![when(
                Condition::All {
                    conditions: vec![has(FIELD, SelfUnit), not(Condition::EventTargetInTeam)],
                },
                vec![apply(RES_DOWN, EventTarget)],
            )],
        );
    }
    // 主人阵亡后无法再监听死龙退场，提前撤回境界。即时复活且龙仍在场时恢复。
    listen(
        scene,
        BattleEvent::Death,
        Some(&b.owner),
        vec![
            remove(FIELD, Target::DefeatedSelf),
            remove(RES_DOWN, Target::EnemyAuraRecipients),
        ],
    );
    listen(
        scene,
        BattleEvent::Revive,
        Some(&b.owner),
        vec![when(
            has(DRAGON, OwnedMemosprite),
            vec![
                apply(FIELD, SelfUnit),
                apply(RES_DOWN, Target::EnemyAuraRecipients),
            ],
        )],
    );
    if kit.front {
        exit.extend(roster_gain(kit, mul(n(kit.overflow), var(OVERFLOW.name()))));
        exit.push(set(OVERFLOW.name(), n(0.)));
    }
    if b.eidolons >= 2 {
        enter.extend([
            set(REFUND.name(), n(kit.maximum * 0.3)),
            Effect::Advance {
                target: SelfUnit,
                fraction: 1.,
            },
        ]);
        exit.push(set(REFUND.name(), n(0.)));
    }
    listen(scene, BattleEvent::MemospriteEnter, Some(id), enter);
    listen(scene, BattleEvent::MemospriteExit, Some(id), exit);
    listen(
        scene,
        BattleEvent::UnitHpLost,
        None,
        vec![when(
            eligible(),
            vec![convert(
                kit,
                Expr::Event {
                    field: EventValue::HpLoss,
                },
                true,
            )],
        )],
    );
    listen(
        scene,
        if kit.front {
            BattleEvent::UnitHpLost
        } else {
            BattleEvent::AllyHpLostOncePerAttack
        },
        None,
        // 天赋叠层的 OnHPChange 也监听死龙自身耗血，只有供血路径排除死龙。
        vec![when(
            Condition::EventTargetInTeam,
            vec![apply(TALENT, SelfUnit)],
        )],
    );
    if b.traces.b1 {
        healing(scene, kit);
    }
    let mut opening = vec![];
    if b.traces.b2 {
        scene.ensure_base_speed(scene.unit().stats.speed);
        register(scene, SPEED, Some((Property::SpeedAddedRatio, 0.4)))?;
        opening.push(speed());
        listen(scene, BattleEvent::HpChanged, Some(&b.owner), vec![speed()]);
    }
    if b.eidolons >= 4 {
        register(
            scene,
            HEAL,
            Some((Property::Bonus(Attribute::IncomingHealingBonus), 0.2)),
        )?;
        let party = |effect| Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![effect],
        };
        opening.push(party(apply(HEAL, ContextTarget)));
        listen(
            scene,
            BattleEvent::Death,
            Some(&b.owner),
            vec![
                party(remove(HEAL, ContextTarget)),
                remove(HEAL, Target::DefeatedSelf),
            ],
        );
        listen(
            scene,
            BattleEvent::Revive,
            None,
            vec![when(
                Condition::EventTargetInTeam,
                vec![party(apply(HEAL, ContextTarget))],
            )],
        );
        listen(
            scene,
            BattleEvent::MemospriteEnter,
            None,
            vec![apply(HEAL, EventTarget)],
        );
    }
    if b.eidolons >= 6 {
        register(
            scene,
            PEN,
            Some((
                Property::ElementResistancePenetration(Element::Quantum),
                0.2,
            )),
        )?;
        opening.push(apply(PEN, SelfUnit));
    }
    if !opening.is_empty() {
        scene.add_opening(priority::EnterBattle::BeforeBattle, opening);
    }
    Ok(())
}
