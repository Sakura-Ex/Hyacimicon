//! 4.7 S2 昔涟 141502。星级取 GridFightRoleStar 和 GridFightFrontSkill。
use crate::{
    characters::remembrance::cyrene as base,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

const WAVE: &str = "cw.cyrene.wave";
const RELEASE: &str = "cw.cyrene.release";
const RECORD: &str = "cw.cyrene.record";
const RELEASE_COST: f64 = 2.;
const PROGRESS: &str = "cw.cyrene.progress";
const COUNT: &str = "cw.cyrene.targets";
const RELEASING: &str = "cw.cyrene.releasing";
const SUMMON_HP: &str = "cw.cyrene.summon_hp";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn read(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target: SelfUnit,
        value,
    }
}

fn add(key: &str, amount: Expr) -> Effect {
    set(
        key,
        Expr::Add {
            left: read(key).into(),
            right: amount.into(),
        },
    )
}

fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}

fn request(action: &str) -> Effect {
    Effect::RequestUniqueFollowUp {
        action: action.into(),
        inherit_primary: false,
    }
}

fn insert(id: &str, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

fn ice(ratio: f64) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Insert,
        can_crit: true,
        target: AllEnemies,
    }
}

fn wave(i: usize, ice_ratio: f64) -> Action {
    insert(
        WAVE,
        vec![
            Effect::Repeat {
                count: n(5.),
                effects: vec![
                    ice(ice_ratio / 5.),
                    Effect::MaxHpTrueDamage {
                        ratio: [0.08, 0.16, 0.24][i] / 5.,
                        target: AllEnemies,
                    },
                ],
            },
            Effect::AttackFinish,
        ],
    )
}

fn record(rate: f64) -> Effect {
    when(
        vec![
            Condition::TeamDamageToEnemy,
            Condition::Not {
                condition: Box::new(Condition::HitAttackType {
                    attack_type: AttackType::TrueDamage,
                }),
            },
            Condition::Compare {
                left: read(RELEASING),
                comparison: Comparison::Equal,
                right: n(0.),
            },
        ],
        vec![add(
            RECORD,
            Expr::Multiply {
                left: Expr::Event {
                    field: EventValue::HpLoss,
                }
                .into(),
                right: n(rate).into(),
            },
        )],
    )
}

/// 每段冰伤后按当前存活敌人数均分本段真伤。生命归零、等待转阶段的敌人也从分母中移除。
fn release(ice_ratio: f64) -> Action {
    // 释放期间暂停记录，防止冰伤回填。没有目标时分母保底为一，真伤名单为空。
    insert(
        RELEASE,
        vec![
            add(PROGRESS, n(-RELEASE_COST)),
            set(RELEASING, n(1.)),
            Effect::Repeat {
                count: n(3.),
                effects: vec![
                    ice(ice_ratio / 3.),
                    set(COUNT, n(1.)),
                    Effect::WithEnemyTargets {
                        selection: EnemyTargetSelection::All,
                        effects: vec![set(
                            COUNT,
                            Expr::TargetContext {
                                field: TargetContextField::TargetIndex,
                            },
                        )],
                    },
                    Effect::TrueDamage {
                        amount: Expr::Divide {
                            left: read(RECORD).into(),
                            right: Expr::Multiply {
                                left: read(COUNT).into(),
                                right: n(3.).into(),
                            }
                            .into(),
                        },
                        target: AllEnemies,
                    },
                ],
            },
            set(RECORD, n(0.)),
            set(RELEASING, n(0.)),
            Effect::AttackFinish,
        ],
    )
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Cyrene requires 1 to 3 stars".into()),
    };
    let threshold = scene
        .trait_status()
        .iter()
        .find(|t| t.id == Some(200602))
        .map_or(0, |t| t.active_threshold);
    let (strength, power) = match threshold {
        0 => (0., 0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        x => return Err(format!("invalid summon threshold {x}")),
    };
    scene
        .set_panel_base(Some([175., 245., 400.][i]), None, 0., 0.)
        .map_err(|_| "missing Cyrene panel")?;
    scene.add_front_strength(strength);
    // GridFightTraitLayer 200602 只提高羁绊成员自身的强度与生命。
    if power > 0. {
        scene
            .register_modifier(
                SUMMON_HP,
                ModifierDefinition {
                    properties: vec![PropertyChange {
                        property: Property::MaxHpRatio,
                        value: n(0.2),
                    }],
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                    burn_ratio: None,
                },
                None,
            )
            .map_err(|id| format!("conflicting Cyrene modifier {id}"))?;
        for event in [BattleEvent::BattleStart, BattleEvent::Revive] {
            scene.add_trigger(Trigger {
                owner: input.owner.clone(),
                event,
                subject: (event == BattleEvent::Revive).then(|| input.owner.clone()),
                action: None,
                uses: 0,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::AddModifier {
                    id: SUMMON_HP.into(),
                    target: SelfUnit,
                    stacks: n(1.),
                }],
            });
        }
    }
    base::install_with_field(
        scene,
        input,
        team,
        base::Field {
            base_ratio: [0.12, 0.16, 0.20][i],
            include_back: true,
        },
    )?;

    let trigger = |event, effects| Trigger {
        owner: input.owner.clone(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    };
    scene.add_trigger(Trigger {
        subject: Some(input.owner.clone()),
        action: Some(base::ULTIMATE.into()),
        ..trigger(
            BattleEvent::BeforeSkillUse,
            vec![when(
                vec![Condition::Not {
                    condition: Box::new(Condition::HasModifier {
                        id: base::RIPPLE.into(),
                        target: SelfUnit,
                    }),
                }],
                vec![Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::RosterRow(BattleRow::Back),
                        ..TargetSelection::new(TargetSide::Friendly)
                    },
                    effects: vec![Effect::ActivateUltimate {
                        target: ContextTarget,
                    }],
                }],
            )],
        )
    });
    let back = |roster_only| Condition::EventSourceOnRow {
        row: BattleRow::Back,
        roster_only,
    };
    scene.add_trigger(trigger(
        BattleEvent::ActionEnd,
        vec![when(
            vec![
                Condition::EventSourceInTeam,
                back(false),
                Condition::Not {
                    condition: Box::new(back(true)),
                },
            ],
            base::gain(1.),
        )],
    ));

    let ice_ratio = [0.3, 0.4, 0.5][i];
    scene.add_action(wave(i, ice_ratio));
    for event in [BattleEvent::WaveStart, BattleEvent::EnemyPhaseChanged] {
        scene.add_trigger(trigger(
            event,
            vec![when(
                vec![Condition::HasSelectableEnemy],
                vec![
                    Effect::Dispel {
                        kind: StatusKind::Control,
                        count: None,
                        target: SelfUnit,
                    },
                    request(WAVE),
                ],
            )],
        ));
    }
    if power > 0. {
        scene.add_action(release(ice_ratio));
        // 魔灵的本次行动可能打空唯一目标。进度和伤害记录保留至释放实际开始，
        // 其中包括转阶段时先入队的开波攻击造成的有效伤害。
        let ready = Condition::Compare {
            left: read(PROGRESS),
            comparison: Comparison::GreaterEqual,
            right: n(RELEASE_COST),
        };
        scene.add_persistent_listener(
            ready.clone(),
            PersistentResponse::FollowUp {
                action: RELEASE.into(),
            },
        );
        scene.add_trigger(trigger(
            BattleEvent::DamageResolved,
            vec![record([0.08, 0.16, 0.32][i] + 0.08 * power)],
        ));
        scene.add_trigger(Trigger {
            subject: Some(format!("{}/cyrene", input.owner)),
            ..trigger(
                BattleEvent::ActionEnd,
                vec![
                    add(PROGRESS, n(1.)),
                    when(
                        vec![ready, Condition::HasSelectableEnemy],
                        vec![request(RELEASE)],
                    ),
                ],
            )
        });
    }
    Ok(())
}
