//! 后台新蕊按每次生命变化分别记账。保命、战技与死龙共用同一个余额。
use super::*;

/// 死龙生命显示当前新蕊，空槽仍留一点生命。同步本身不派发扣血或治疗。
pub(super) fn sync() -> Effect {
    Effect::SetMemospriteHp {
        target: OwnedMemosprite,
        amount: Expr::Maximum {
            left: n(1.).into(),
            right: NEWBUD.read().into(),
        },
    }
}

/// 入场和每次入账后检查满槽。等待出手时继续接收保命扣费，避免重复请求晦翼。
pub(super) fn request(id: UnitId) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                compare(NEWBUD.read(), Comparison::GreaterEqual, MAX),
                compare(QUEUED.read(), Comparison::Equal, 0.),
                compare(CYCLING.read(), Comparison::Equal, 0.),
            ],
        },
        vec![
            QUEUED.set(n(1.)),
            Effect::RequestLinkedFollowUp {
                memosprite: id,
                action: WINGS.into(),
            },
        ],
    )
}

pub(super) fn gain(amount: Expr, id: UnitId) -> Effect {
    let balance = Expr::Minimum {
        left: n(MAX).into(),
        right: add(NEWBUD.read(), amount).into(),
    };
    when(
        compare(CYCLING.read(), Comparison::Equal, 0.),
        vec![NEWBUD.set(balance), sync(), request(id)],
    )
}

/// CountMemberRatio 每次统计在场的前后台角色，忆灵可贡献生命变化但不计人数。
fn record(id: UnitId, field: EventValue, loss: bool) -> Effect {
    let mut effects = vec![
        MEMBERS.set(n(0.)),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AllIncludingUnselectable,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![when(
                Condition::ContextTargetIsCharacter,
                vec![MEMBERS.set(add(MEMBERS.read(), n(1.)))],
            )],
        },
        RATIO.set(n(1.)),
    ];
    for (limit, ratio) in [(7., 1.2), (6., 1.4), (5., 1.7), (4., 2.2)] {
        effects.push(when(
            compare(MEMBERS.read(), Comparison::LessEqual, limit),
            vec![RATIO.set(n(ratio))],
        ));
    }
    effects.push(gain(mul(Expr::Event { field }, RATIO.read()), id));
    if loss {
        effects.extend([apply(BONUS, SelfUnit), apply(BONUS, OwnedMemosprite)]);
    }
    when(
        Condition::All {
            conditions: vec![
                Condition::EventTargetInTeam,
                Condition::EventTargetOnRow {
                    row: BattleRow::Front,
                },
                compare(CYCLING.read(), Comparison::Equal, 0.),
                compare(Expr::Event { field }, Comparison::Greater, 0.),
            ],
        },
        effects,
    )
}

fn status(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    property: Property,
    amount: f64,
    max_stacks: u32,
    lifetime: Option<(u32, TickUnit)>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties: vec![PropertyChange {
                    property,
                    value: n(amount),
                }],
                max_stacks,
                stack_mode: StackMode::AddBySource,
                lifetime: lifetime.map(|(ticks, unit)| Lifetime {
                    ticks,
                    unit,
                    event: BattleEvent::TurnEnd,
                }),
            },
            None,
        )
        .map_err(|id| format!("conflicting Castorice modifier {id}"))
}

/// 前台失血给本人和当前死龙叠加增伤，治疗按含溢出的治疗量记账。
/// 四魂覆盖开场队员及后续进入前台的忆灵。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    i: usize,
    id: UnitId,
) -> Result<(), String> {
    status(
        scene,
        BONUS,
        Property::DamageBonus,
        [0.2, 0.3, 0.4][i],
        3,
        Some((3, TickUnit::Source)),
    )?;
    status(
        scene,
        VULNERABLE,
        Property::Vulnerability,
        [0.15, 0.25, 0.4][i],
        1,
        Some((2, TickUnit::Owner)),
    )?;
    if b.eidolons >= 4 {
        status(
            scene,
            HEAL,
            Property::Bonus(Attribute::IncomingHealingBonus),
            0.2,
            1,
            None,
        )?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![front(apply(HEAL, ContextTarget))],
        );
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            scene.add_trigger(Trigger::new(
                b.owner,
                event,
                vec![when(
                    Condition::All {
                        conditions: vec![
                            Condition::EventTargetInTeam,
                            Condition::EventTargetOnRow {
                                row: BattleRow::Front,
                            },
                        ],
                    },
                    vec![apply(HEAL, Target::EventTarget)],
                )],
            ));
        }
    }
    if b.eidolons >= 6 {
        status(
            scene,
            PEN,
            Property::ElementResistancePenetration(Element::Quantum),
            0.2,
            1,
            None,
        )?;
        scene.add_opening(
            priority::EnterBattle::CharacterBuff,
            vec![apply(PEN, SelfUnit)],
        );
    }
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::UnitHpLost,
        vec![record(id, EventValue::HpLoss, true)],
    ));
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::Heal,
        vec![record(id, EventValue::Healing, false)],
    ));
    // 月茧荫蔽的身躯先用伤前余额保护一名前台角色，再按实际损失入账。
    // 全场共享一次机会，与账号持有遐蝶时的全局保命分别记次。
    scene.set_front_lethal_guard(NEWBUD, USED, [50_000., 30_000., 10_000.][i], vec![sync()])?;
    Ok(())
}
