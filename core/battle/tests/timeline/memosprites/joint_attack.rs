//! 连携如何计数由动作显式编排。技能数值取图鉴 encyclopedia-4.6.54-679438c4be1c，
//! 面板、结算顺序、费用和用于记录事件的能量变化为合成测试配置。
mod interruptions;

use super::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    expression::TargetHealthField,
};

fn linked(effects: Vec<Effect>) -> Effect {
    Effect::LinkedAttackInstance {
        memosprite: "sprite".into(),
        effects,
    }
}

fn hook(owner: &str, event: BattleEvent, subject: Option<&str>, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn energy(amount: f64, target: Target) -> Effect {
    Effect::Energy { amount, target }
}

fn joint(effects: Vec<Effect>) -> Scenario {
    let mut s = scene();
    s.max_av = 110.;
    s.allies[0].actions = vec![action("joint", effects)];
    s.mechanics.memosprites[0].unit.stats.speed = 1.;
    s.mechanics.memosprites[0].position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 2,
    };
    s.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::BattleStart,
        None,
        vec![summon()],
    ));
    s
}

fn quantum(ratio: f64) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Multiply {
            left: Expression::TargetHealth {
                target: Target::ActionCaster,
                field: TargetHealthField::MaxHp,
            }
            .into(),
            right: Expression::Constant { value: ratio }.into(),
        },
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type: AttackType::Direct,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn castorice_joint_skill_pays_once_and_uses_the_casters_max_hp_for_both_sources() {
    // characters-034，前台 1407020901「骸爪，冥龙之环拥」。按队员下标扣血，排除死龙。
    let mut effects: Vec<_> = (0..2)
        .map(|index| Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Ally(index),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::ConsumeHp {
                cost: HpCost::Current { ratio: 0.15 },
                minimum_hp: 1.,
                target: Target::ContextTarget,
            }],
        })
        .collect();
    effects.extend([
        Effect::AttackInstance {
            effects: vec![quantum(0.4)],
        },
        linked(vec![quantum(0.6)]),
    ]);
    let mut s = joint(effects);
    s.allies[0].initial_hp = 800.;
    s.allies[0].actions[0].kind = ActionKind::Skill;
    s.allies[0].actions[0].sp_cost = 1;
    s.ally_skill_points.initial = 2;
    let mut witness = unit("witness", 1.);
    witness.initial_hp = 500.;
    s.allies.push(witness);
    s.waves[0] = ["first", "second", "last"].map(|id| unit(id, 1.)).to_vec();
    for (enemy, hp) in s.waves[0].iter_mut().zip([500., 1200., 2000.]) {
        enemy.initial_hp = hp;
        enemy.stats.max_hp = 2000.;
    }
    for (id, bonus) in [
        ("owner", 0.25),
        ("sprite", 0.5),
        ("first", 0.),
        ("second", 0.),
        ("last", 0.),
    ] {
        s.mechanics.element_profiles.insert(
            id.into(),
            ElementProfile {
                damage_bonus: [(Element::Quantum, bonus)].into(),
                resistance: [(Element::Quantum, 0.)].into(),
            },
        );
    }
    for source in ["owner", "sprite"] {
        let record = |key: &str, field| Effect::SetDynamicValue {
            key: key.into(),
            value: Expression::Event { field },
            target: Target::SelfUnit,
        };
        s.mechanics.triggers.extend([
            hook(
                source,
                BattleEvent::Hit,
                Some(source),
                vec![energy(1., Target::EventSource)],
            ),
            hook(
                source,
                BattleEvent::Kill,
                Some(source),
                vec![energy(10., Target::EventSource)],
            ),
            hook(
                source,
                BattleEvent::AfterAttack,
                Some(source),
                vec![
                    energy(2., Target::ActionCaster),
                    record("attack", EventValue::AttackId),
                    record("hits", EventValue::HitIndex),
                    record("targets", EventValue::TargetCount),
                ],
            ),
        ]);
    }
    for (event, amount) in [
        (BattleEvent::ActionStart, 10.),
        (BattleEvent::ActionEnd, 10.),
        (BattleEvent::SkillPointsSpent, 10.),
        (BattleEvent::AfterAttack, 1.),
    ] {
        s.mechanics.triggers.push(hook(
            "witness",
            event,
            None,
            vec![energy(amount, Target::SelfUnit)],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    assert_eq!(r.ally_skill_points, 1);
    let owner = state(&r, "owner");
    let sprite = state(&r, "sprite");
    close(owner.hp, 680.);
    close(state(&r, "witness").hp, 425.);
    close(sprite.hp, 100.);
    close(state(&r, "witness").energy, 32.);
    // 主人 1000 × 40% × 1.25 = 500，忆灵 1000 × 60% × 1.5 = 900，各击杀一人。
    close(state(&r, "first").hp, 0.);
    close(state(&r, "second").hp, 0.);
    close(state(&r, "last").hp, 600.);
    close(owner.energy, 17.);
    close(sprite.energy, 12.);
    for (source, id, hits) in [(owner, 1., 3.), (sprite, 2., 2.)] {
        close(source.dynamic_values["attack"], id);
        close(source.dynamic_values["hits"], hits);
        close(source.dynamic_values["targets"], hits);
    }
}

#[test]
fn sprite_can_call_its_owner_and_resume_its_original_target_and_attack() {
    let mut s = joint(vec![]);
    s.max_av = 60.;
    s.allies[0].stats.speed = 1.;
    s.allies[0].stats.attack = 29.;
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.speed = 200.;
    sprite.stats.attack = 13.;
    sprite.actions = vec![action(
        "reply",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(1., Target::AbilityTarget),
                Effect::WithEnemyTargets {
                    selection: EnemyTargetSelection::All,
                    effects: vec![
                        linked(vec![
                            energy(2., Target::SelfUnit),
                            energy(3., Target::ActionCaster),
                            Effect::DynamicDamage {
                                scale: Scale::Attack,
                                ratio: Expression::Constant { value: 1. },
                                flat: Expression::TargetAttribute {
                                    target: Target::ActionCaster,
                                    stat: Attribute::Attack,
                                    read: Read::Total,
                                },
                                hits: 1,
                                can_crit: false,
                                target: Target::ContextTarget,
                            },
                        ]),
                        energy(1., Target::ContextTarget),
                    ],
                },
                damage(2., Target::AbilityTarget),
                energy(4., Target::SelfUnit),
            ],
        }],
    )];
    for source in ["owner", "sprite"] {
        s.mechanics.triggers.push(hook(
            source,
            BattleEvent::AfterAttack,
            Some(source),
            vec![Effect::DynamicEnergy {
                amount: Expression::Event {
                    field: EventValue::HitIndex,
                },
                target: Target::SelfUnit,
            }],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, "enemy").hp, 1000. - 1. - (29. + 13.) - 2.);
    close(state(&r, "enemy").energy, 1.);
    close(state(&r, "owner").energy, 2. + 1.);
    close(state(&r, "sprite").energy, 3. + 4. + 2.);
}

#[test]
fn each_counter_uses_its_own_attacker_and_the_original_queued_follow_up_still_waits() {
    let mut s = joint(vec![
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AbilityTarget)],
        },
        linked(vec![damage(20., Target::AbilityTarget)]),
        Effect::RequestLinkedFollowUp {
            memosprite: "sprite".into(),
            action: "assist".into(),
        },
    ]);
    let follow = |id: &str, amount| Action {
        kind: ActionKind::FollowUp,
        ..action(id, vec![damage(amount, Target::AbilityTarget)])
    };
    s.mechanics.memosprites[0]
        .unit
        .actions
        .push(follow("assist", 30.));
    s.waves[0][0]
        .actions
        .extend([follow("first", 7.), follow("second", 8.)]);
    let counter = |id: &str| Effect::RequestCounter { action: id.into() };
    s.mechanics.triggers.push(Trigger {
        action: Some("joint".into()),
        ..hook(
            "enemy",
            BattleEvent::AfterBeingAttacked,
            Some("enemy"),
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expression::Event {
                        field: EventValue::AttackId,
                    },
                    comparison: Comparison::Equal,
                    right: Expression::Constant { value: 1. },
                },
                then_effects: vec![counter("first")],
                else_effects: vec![counter("second")],
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 4);
    close(state(&r, "owner").hp, 993.);
    close(state(&r, "sprite").hp, 92.);
    close(state(&r, "enemy").hp, 940.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_partner_only_skill_binds_the_manual_target_but_a_listener_attack_has_no_primary() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let mut s = joint(vec![linked(vec![damage(10., Target::AbilityTarget)])]);
    s.waves[0][0].initial_hp = 100.;
    s.waves[0].extend([unit("chosen", 1.), unit("other", 1.)]);
    s.max_actions = 3;
    let mut hunter = unit("hunter", 1.);
    hunter.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("chase", vec![damage(100., Target::AbilityTarget)])
    });
    s.allies.push(hunter);
    s.mechanics.triggers.extend([
        Trigger {
            uses: 1,
            ..hook(
                "sprite",
                BattleEvent::AttackStart,
                Some("sprite"),
                vec![Effect::AttackInstance {
                    effects: vec![damage(5., Target::AllEnemies)],
                }],
            )
        },
        hook(
            "hunter",
            BattleEvent::AfterAttack,
            Some("sprite"),
            vec![Effect::RequestFollowUpOnAllyAttack {
                action: "chase".into(),
            }],
        ),
    ]);
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1,
        "steps":[
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"normal_turn","choice":{"kind":"action","actor":"owner","action":"joint","target":"chosen"}},
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"insert","choice":{"kind":"skip"}}
        ],
        "random_outcomes":[
            {"step":2,"actor":"hunter","action":"chase","result":{"kind":"uniform_enemy","target":"other"}}
        ]
    })).unwrap();
    let replay = replay(&file, 42, &script).unwrap();
    let r = replay.battle_result();
    close(state(r, "enemy").hp, 95.);
    close(state(r, "chosen").hp, 885.);
    close(state(r, "other").hp, 895.);
}

#[test]
fn inactive_and_controlled_partners_do_not_steal_a_live_partners_attack() {
    for mode in ["absent", "dismissed", "dead", "blocked", "follow_up"] {
        let mut s = joint(vec![linked(vec![damage(9., Target::AbilityTarget)])]);
        let effect = match mode {
            "absent" => {
                s.mechanics.triggers.clear();
                None
            }
            "dismissed" => Some(Effect::DismissMemosprite {
                id: "sprite".into(),
            }),
            "dead" => Some(damage(200., Target::SelfUnit)),
            _ => {
                let lock = if mode == "blocked" {
                    "action"
                } else {
                    "follow_up"
                };
                Some(
                    s.register_status(
                        &format!("status 1 lock 4.7\ncontrol turns=1 {lock}"),
                        Target::SelfUnit,
                    )
                    .unwrap(),
                )
            }
        };
        if let Some(effect) = effect {
            s.mechanics.triggers.push(hook(
                "sprite",
                BattleEvent::MemospriteEnter,
                Some("sprite"),
                vec![effect],
            ));
        }
        s.mechanics.triggers.push(Trigger {
            action: Some("joint".into()),
            ..hook(
                "owner",
                BattleEvent::AttackStart,
                Some("sprite"),
                vec![energy(1., Target::SelfUnit)],
            )
        });
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1, "{mode}");
        // 连携是原动作中的攻击。仅禁用追加攻击时仍可参与。
        let expected = if mode == "follow_up" { 1. } else { 0. };
        close(state(&r, "owner").energy, expected);
        close(state(&r, "enemy").hp, 1000. - 9. * expected);
    }
}

#[test]
fn lost_primary_cancels_the_bound_partner_attack_without_selecting_a_survivor() {
    let mut s = joint(vec![
        Effect::AttackInstance {
            effects: vec![damage(30., Target::AbilityTarget)],
        },
        linked(vec![
            energy(5., Target::ActionCaster),
            damage(20., Target::AbilityTarget),
        ]),
    ]);
    s.waves[0][0].initial_hp = 20.;
    s.waves[0].push(unit("other", 1.));
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "enemy").alive);
    close(state(&r, "other").hp, 1000.);
    close(state(&r, "owner").energy, 0.);
}

#[test]
fn caster_reference_expires_with_the_action() {
    let mut s = joint(vec![energy(3., Target::ActionCaster)]);
    s.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::TurnEnd,
        Some("owner"),
        vec![energy(7., Target::ActionCaster)],
    ));
    close(state(&simulate(&s, 42).unwrap(), "owner").energy, 3.);
    s.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::TurnEnd,
        Some("owner"),
        vec![Effect::DynamicEnergy {
            amount: Expression::TargetHealth {
                target: Target::ActionCaster,
                field: TargetHealthField::MaxHp,
            },
            target: Target::SelfUnit,
        }],
    ));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("missing action caster"));
}

#[test]
fn foreign_actions_listeners_and_recursive_linked_sources_cannot_impersonate_the_caster() {
    let assist = linked(vec![damage(10., Target::AbilityTarget)]);
    let mut foreign = joint(vec![]);
    let mut outsider = unit("outsider", 150.);
    outsider.actions = vec![action("other", vec![assist.clone()])];
    foreign.allies.push(outsider);
    assert!(simulate(&foreign, 42)
        .unwrap_err()
        .contains("invalid linked attack requester"));

    let mut listener = joint(vec![damage(10., Target::AbilityTarget)]);
    listener.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::AfterAttack,
        Some("owner"),
        vec![assist.clone()],
    ));
    let recursive = joint(vec![linked(vec![assist.clone()])]);
    let mut summon = joint(vec![]);
    summon
        .mechanics
        .traditional_summons
        .push(TraditionalSummon {
            owner: "owner".into(),
            id: "traditional".into(),
            stats: unit("traditional", 150.).stats,
            action: Action {
                kind: ActionKind::FollowUp,
                ..action("borrow", vec![assist.clone()])
            },
        });
    let mut counter = joint(vec![]);
    let line = |row| BattlePosition::Line { row, slot: 0 };
    counter.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("counter", vec![damage(20., Target::AbilityTarget)])
    });
    counter.allies.push(unit("front", 1.));
    counter.mechanics.ally_positions = vec![line(BattleRow::Back), line(BattleRow::Front)];
    counter.waves[0][0].stats.speed = 150.;
    counter.waves[0][0].actions = vec![action("enemy_hit", vec![damage(1., Target::AllEnemies)])];
    counter.mechanics.triggers.push(hook(
        "owner",
        BattleEvent::AfterFrontCharacterAttacked,
        None,
        vec![Effect::RequestCounterOnAllyAttacked {
            action: "counter".into(),
            on_invalid: CounterFallback::Cancel,
            on_queued: vec![assist],
        }],
    ));
    for s in [listener, recursive, counter, summon] {
        let err = simulate(&s, 42).unwrap_err();
        assert!(err.contains("requires the caster's own action"), "{err}");
    }
}
