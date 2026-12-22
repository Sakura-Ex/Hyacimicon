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

fn release(ice_ratio: f64) -> Action {
    // 插入开始时固定分母，期间暂停记录，防止冰伤回填。执行成功才扣行动次数。
    insert(
        RELEASE,
        vec![
            add(PROGRESS, n(-2.)),
            set(RELEASING, n(1.)),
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
            Effect::Repeat {
                count: n(3.),
                effects: vec![
                    ice(ice_ratio / 3.),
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
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    ids: &std::collections::BTreeMap<String, u32>,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Cyrene requires 1 to 3 stars".into()),
    };
    let threshold = scene
        .mechanics
        .trait_status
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
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Cyrene panel")?;
    panel.front.base = [175., 245., 400.][i];
    panel.front.bonus += strength;
    panel.base_correction = 0.;
    panel.correction_per_eidolon = 0.;
    // GridFightTraitLayer 200602 只提高羁绊成员自身的强度与生命。
    if power > 0. {
        let m = &mut scene.mechanics;
        if m.modifier_definitions.contains_key(SUMMON_HP) || m.status_rules.contains_key(SUMMON_HP)
        {
            return Err(format!("conflicting Cyrene modifier {SUMMON_HP}"));
        }
        m.modifier_definitions.insert(
            SUMMON_HP.into(),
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
        );
        for event in [BattleEvent::BattleStart, BattleEvent::Revive] {
            m.triggers.push(Trigger {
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
    base::install_front(
        scene,
        index,
        input,
        ids,
        base::Field {
            base_ratio: [0.12, 0.16, 0.20][i],
            include_back: true,
        },
    )?;

    let actions = &mut scene.allies[index].actions;
    let triggers = &mut scene.mechanics.triggers;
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
    triggers.push(Trigger {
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
    triggers.push(trigger(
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
    actions.push(wave(i, ice_ratio));
    for event in [BattleEvent::WaveStart, BattleEvent::EnemyPhaseChanged] {
        triggers.push(trigger(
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
        actions.push(release(ice_ratio));
        triggers.push(trigger(
            BattleEvent::DamageResolved,
            vec![record([0.08, 0.16, 0.32][i] + 0.08 * power)],
        ));
        triggers.push(Trigger {
            subject: Some(format!("{}/cyrene", input.owner)),
            ..trigger(
                BattleEvent::ActionEnd,
                vec![
                    add(PROGRESS, n(1.)),
                    when(
                        vec![
                            Condition::Compare {
                                left: read(PROGRESS),
                                comparison: Comparison::GreaterEqual,
                                right: n(2.),
                            },
                            Condition::HasSelectableEnemy,
                        ],
                        vec![request(RELEASE)],
                    ),
                ],
            )
        });
    }
    Ok(())
}
