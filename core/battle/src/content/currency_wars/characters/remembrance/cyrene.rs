//! 4.8.0 TurnBasedGameData@1d1c113d0，S2 昔涟 141502。星级取 GridFightRoleStar 和 GridFightFrontSkill。
use crate::{
    content::characters::remembrance::cyrene as base,
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

const WAVE: ActionKey = ActionKey::new("cw.cyrene.wave");
const RELEASE: ActionKey = ActionKey::new("cw.cyrene.release");
const RECORD: VariableKey = VariableKey::new(0, "cw.cyrene.record");
const RELEASE_COST: f64 = 2.;
const PROGRESS: VariableKey = VariableKey::new(1, "cw.cyrene.progress");
const COUNT: VariableKey = VariableKey::new(2, "cw.cyrene.targets");
const RELEASING: VariableKey = VariableKey::new(3, "cw.cyrene.releasing");
const SUMMON_HP: ModifierKey = ModifierKey::new("cw.cyrene.summon_hp");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn add(key: VariableKey, amount: Expr) -> Effect {
    key.set(Expr::Add {
        left: key.read_or(0.).into(),
        right: amount.into(),
    })
}
fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}

fn request(action: ActionKey) -> Effect {
    Effect::RequestUniqueFollowUp {
        action: action.into(),
        inherit_primary: false,
    }
}

fn insert(id: ActionKey, effects: Vec<Effect>) -> Action {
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
                left: RELEASING.read_or(0.),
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

/// SkillPC03_Insert 在首段冰伤前记录存活敌人数，三段 PC03_Hit 共用该分母。
/// 释放前锁定存活敌人数，三段冰伤和真实伤害各自重新选择仍存活的目标。
fn release(ice_ratio: f64) -> Action {
    // OnStart 只统计一次 AllEnemy。各段真伤重新选取存活目标，归零者的份额不转给其他敌人。
    insert(
        RELEASE,
        vec![
            add(PROGRESS, n(-RELEASE_COST)),
            RELEASING.set(n(1.)),
            COUNT.set(n(1.)),
            Effect::WithEnemyTargets {
                selection: EnemyTargetSelection::All,
                effects: vec![COUNT.set(Expr::TargetContext {
                    field: TargetContextField::TargetIndex,
                })],
            },
            Effect::Repeat {
                count: n(3.),
                effects: vec![
                    ice(ice_ratio / 3.),
                    Effect::TrueDamage {
                        amount: Expr::Divide {
                            left: RECORD.read_or(0.).into(),
                            right: Expr::Multiply {
                                left: COUNT.read_or(0.).into(),
                                right: n(3.).into(),
                            }
                            .into(),
                        },
                        target: AllEnemies,
                    },
                ],
            },
            RECORD.set(n(0.)),
            RELEASING.set(n(0.)),
            Effect::AttackFinish,
        ],
    )
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let owner = scene.owner();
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
                SUMMON_HP.name(),
                ModifierDefinition {
                    properties: vec![PropertyChange {
                        property: Property::MaxHpRatio,
                        value: n(0.2),
                    }],
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                    lifetime: None,
                },
                None,
            )
            .map_err(|id| format!("conflicting Cyrene modifier {id}"))?;
        let hp = vec![Effect::AddModifier {
            id: SUMMON_HP.into(),
            target: SelfUnit,
            stacks: n(1.),
        }];
        scene.add_opening(priority::EnterBattle::CharacterBuff, hp.clone());
        scene.add_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(owner, BattleEvent::Revive, hp)
        });
    }
    let sprite = scene.next_memosprite_id();
    base::install_with_field(
        scene,
        input,
        team,
        base::Field {
            base_ratio: [0.12, 0.16, 0.20][i],
            include_back: true,
        },
    )?;

    let trigger = |event, effects| Trigger::new(owner, event, effects);
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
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
    scene.set_insert_ability_priority(WAVE.name(), InsertAbilityPriority::Attack);
    let entry = vec![when(
        vec![Condition::HasSelectableEnemy],
        vec![
            Effect::Dispel {
                kind: StatusKind::Control,
                count: None,
                target: SelfUnit,
            },
            request(WAVE),
        ],
    )];
    scene.add_wave_opening(priority::EnterBattle::CharacterInsert, entry.clone());
    scene.add_trigger(trigger(BattleEvent::EnemyPhaseChanged, entry));
    if power > 0. {
        // 魔灵行动由昔涟监听。召唤羁绊生效时，记录、进度和释放计数都存入昔涟的槽。
        for key in [RECORD, PROGRESS, COUNT, RELEASING] {
            scene.declare_variable(key)?;
        }
        scene.add_action(release(ice_ratio));
        scene.set_insert_ability_priority(RELEASE.name(), InsertAbilityPriority::Attack);
        // 魔灵的本次行动可能打空唯一目标。进度和伤害记录保留至释放实际开始，
        // 其中包括转阶段时先入队的开波攻击造成的有效伤害。
        let ready = Condition::Compare {
            left: PROGRESS.read_or(0.),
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
            subject: Some(sprite.into()),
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
