//! 行迹与一魂。固定削韧使用实际攻击者的击破面板，独立于战技的效率加成。
use super::*;

const GIFT: ModifierKey = ModifierKey::new("dahlia/gift");
const SUPPORT: ModifierKey = ModifierKey::new("dahlia/support");
const RECEIVED: ModifierKey = ModifierKey::new("dahlia/received");
const SPEED: ModifierKey = ModifierKey::new("dahlia/speed");
const IMPLANTED: ModifierKey = ModifierKey::new("dahlia/implanted");
const REFUND: ModifierKey = ModifierKey::new("dahlia/refund");
const SPENT: ModifierKey = ModifierKey::new("dahlia/spent");

/// 开场和受保护时分别快照。只读取基本区，排除其他属性转换的贡献。
fn gift(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let value = add(
        n(0.5),
        times(
            0.24,
            add(
                n(b.break_damage.map_or(0., |p| p.break_effect)),
                Expr::Attribute {
                    stat: Attribute::BreakEffect,
                    read: Read::Basic,
                },
            ),
        ),
    );
    let property = Property::Snapshot {
        target: Attribute::BreakEffect,
        layer: Layer::Extra,
    };
    for (id, duration) in [(GIFT, 1), (SUPPORT, 3)] {
        register(
            scene,
            id,
            vec![PropertyChange {
                property,
                value: value.clone(),
            }],
            turns(duration),
            false,
        )?;
    }
    let grant = |id| Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![when(
            Condition::ContextTargetIsCharacter,
            vec![remove(GIFT, ContextTarget), apply(id, ContextTarget)],
        )],
    };
    register(scene, RECEIVED, vec![], None, false)?;
    listen(
        scene,
        BattleEvent::TurnStart,
        false,
        vec![remove(RECEIVED, SelfUnit)],
    );
    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![when(not(has(RECEIVED, SelfUnit)), vec![grant(GIFT)])],
    );
    for event in [BattleEvent::Heal, BattleEvent::ShieldGained] {
        listen(
            scene,
            event,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::TargetIsSelf,
                        },
                        Condition::EventSourceIsTeammate,
                        not(has(RECEIVED, SelfUnit)),
                    ],
                },
                vec![apply(RECEIVED, SelfUnit), grant(SUPPORT)],
            )],
        );
    }
    Ok(())
}

/// 火属性施加者按整次攻击回能一次，每个植入目标单独结算固定削韧。
fn refund() -> Effect {
    let max = Expr::TargetMaxEnergy {
        target: EventSource,
    };
    let room = Expr::Subtract {
        left: times(0.5, max.clone()).into(),
        right: Expr::TargetEnergy {
            target: EventSource,
        }
        .into(),
    };
    Effect::DynamicEnergy {
        amount: Expr::Maximum {
            left: n(0.).into(),
            right: Expr::Minimum {
                left: times(0.1, max).into(),
                right: room.into(),
            }
            .into(),
        },
        target: EventSource,
    }
}

fn fire_hit(profile: Option<BreakDamage>) -> Effect {
    let mut effects = vec![remove(REFUND, EventSource), refund()];
    if let Some(break_damage) = profile {
        effects.push(Effect::ForEachAttackTarget {
            effects: vec![when(
                has(IMPLANTED, ContextTarget),
                vec![Effect::FixedElementalToughness {
                    source: EventSource,
                    amount: n(20.),
                    element: Element::Fire,
                    ignore_weakness: 0.,
                    break_damage,
                    target: ContextTarget,
                }],
            )],
        });
    }
    effects.push(remove(IMPLANTED, AllEnemies));
    when(has(REFUND, EventSource), effects)
}

/// 一魂的固定削韧按目标韧性上限计算，每条生命单独记一次。
fn first_hit(element: Element, break_damage: BreakDamage) -> Effect {
    let amount = Expr::Minimum {
        left: n(300.).into(),
        right: Expr::Maximum {
            left: n(10.).into(),
            right: times(
                0.25,
                Expr::TargetMaxToughness {
                    target: ContextTarget,
                },
            )
            .into(),
        }
        .into(),
    };
    when(
        has(PARTNER, EventSource),
        vec![Effect::ForEachAttackTarget {
            effects: vec![when(
                not(has(SPENT, ContextTarget)),
                vec![
                    apply(SPENT, ContextTarget),
                    Effect::FixedElementalToughness {
                        source: EventSource,
                        amount,
                        element,
                        ignore_weakness: 1.,
                        break_damage,
                        target: ContextTarget,
                    },
                ],
            )],
        }],
    )
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    if !kit.back && b.traces.b1 {
        gift(scene, b)?;
    }
    let trace = !kit.back && b.traces.b3;
    let rank = b.eidolons >= 1;
    if trace {
        scene.prepare_ally_speeds();
        register(
            scene,
            SPEED,
            vec![prop(Property::SpeedAddedRatio, 0.3)],
            turns(2),
            false,
        )?;
        register(scene, IMPLANTED, vec![], None, false)?;
        register(scene, REFUND, vec![], None, false)?;
        let fire_sources = scene
            .participants()
            .filter(|(_, unit)| team.elements.get(&unit.id) == Some(&Element::Fire))
            .map(|(_, unit)| {
                allies(
                    TargetArea::Ally(unit.id),
                    vec![when(
                        Condition::ContextTargetIsEventSource,
                        vec![apply(IMPLANTED, EventTarget), apply(REFUND, EventSource)],
                    )],
                )
            })
            .collect();
        listen(
            scene,
            BattleEvent::WeaknessApplied,
            false,
            vec![when(
                Condition::EventSourceInTeam,
                vec![
                    apply(SPEED, EventSource),
                    when(Condition::InAction, fire_sources),
                ],
            )],
        );
    }
    if rank {
        register(scene, SPENT, vec![], None, false)?;
        listen(
            scene,
            BattleEvent::Revive,
            false,
            vec![remove(SPENT, EventTarget)],
        );
        listen(
            scene,
            BattleEvent::EnemyPhaseChanged,
            false,
            vec![remove(SPENT, EventSource)],
        );
    }
    let mut triggers = vec![];
    for (_, unit) in scene.participants() {
        let element = team.elements.get(&unit.id).copied();
        let profile = team.break_profiles.get(&unit.id).copied();
        let mut effects = vec![];
        if trace && element == Some(Element::Fire) {
            effects.push(fire_hit(profile));
        }
        if let (true, Some(element), Some(profile)) = (rank, element, profile) {
            effects.push(first_hit(element, profile));
        }
        if !effects.is_empty() {
            let mut trigger = Trigger::new(
                scene.owner(),
                BattleEvent::AfterAttack,
                vec![when(Condition::TeamAttackHitEnemy, effects)],
            );
            trigger.subject = Some(unit.id.into());
            triggers.push(trigger);
        }
    }
    scene.add_triggers(triggers);
    Ok(())
}
