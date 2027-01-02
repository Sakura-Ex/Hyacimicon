//! 额外施放沿用战技本身，在原动作结束后检查权限并决定最终目标。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn request(id: Option<&str>, target: Target) -> Effect {
    Effect::Request {
        kind: RequestKind::ExtraSkill,
        action: id.map(str::to_owned),
        target,
    }
}

fn hook(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        event,
        subject: Some(UnitId(0).into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn scene(points: u8) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            energy_gain: 30.,
            ..action("skill", vec![damage(7., Target::AbilityTarget)])
        },
        Action {
            energy_gain: 30.,
            ..action("basic", vec![damage(10., Target::AbilityTarget)])
        },
    ];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 120.;
    s.max_actions = 4;
    s.ally_skill_points.initial = points;
    // 故意让额外施放也进入同一个监听，验证请求自身防止递归。
    s.mechanics.triggers.push(hook(
        BattleEvent::BeforeSkillUse,
        vec![request(Some("skill"), Target::SelfUnit)],
    ));
    s
}

fn count(key: &str) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Add {
            left: Expression::Variable { key: key.into() }.into(),
            right: Expression::Constant { value: 1. }.into(),
        },
        target: Target::SelfUnit,
    }
}

fn count_if(condition: Condition, key: &str) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![count(key)],
        else_effects: vec![],
    }
}

#[test]
fn regular_and_additional_casts_share_all_segments_and_only_pay_the_regular_cost() {
    for points in [0, 1, 3] {
        let mut s = scene(points);
        s.allies[0].actions[0].effects = vec![Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 5. },
            repeat_factor: 1.,
            effects: vec![damage(7., Target::ContextTarget)],
        }];
        let keys = ["skills", "extra", "follow", "payments", "turns"];
        s.mechanics
            .dynamic_values
            .insert(UnitId(0), keys.map(|key| (key.into(), 0.)).into());
        s.mechanics.triggers.extend([
            Trigger {
                action: Some("skill".into()),
                ..hook(
                    BattleEvent::ActionEnd,
                    vec![
                        count_if(
                            Condition::ActionKind {
                                kind: ActionKind::Skill,
                            },
                            "skills",
                        ),
                        count_if(Condition::ExtraSkill, "extra"),
                        count_if(
                            Condition::ActionKind {
                                kind: ActionKind::FollowUp,
                            },
                            "follow",
                        ),
                    ],
                )
            },
            hook(BattleEvent::SkillPointsSpent, vec![count("payments")]),
            hook(BattleEvent::TurnStart, vec![count("turns")]),
        ]);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.termination, Termination::AvBudgetExhausted);
        assert_eq!(r.actions, 2);
        assert_eq!(r.ally_skill_points, points.saturating_sub(1));
        let hero = state(&r, UnitId(0));
        close(hero.energy, 60.);
        close(
            state(&r, UnitId(1)).hp,
            if points == 0 { 955. } else { 930. },
        );
        let values = &hero.dynamic_values;
        close(values[&"skills".into()], if points == 0 { 1. } else { 2. });
        close(values[&"extra".into()], 1.);
        close(values[&"follow".into()], 0.);
        close(
            values[&"payments".into()],
            if points == 0 { 0. } else { 1. },
        );
        close(values[&"turns".into()], 1.);
    }
}

#[test]
fn negative_energy_cost_cannot_refund_an_extra_skill() {
    let mut s = scene(0);
    s.allies[0].actions[0].energy_cost = -170.;
    s.allies[0].actions[0].energy_gain = 0.;
    let error = simulate(&s, 42).unwrap_err();
    assert!(
        error.contains("energy_cost") && error.contains("UnitId(0)") && error.contains("skill")
    );
}

#[test]
fn rechecks_skill_permission_and_energy_after_the_original_action() {
    for (lock, cost, casts) in [
        (Permission::Skill, 20., 1),
        (Permission::Action, 20., 1),
        (Permission::FollowUp, 31., 1),
        (Permission::FollowUp, 20., 2),
    ] {
        let mut s = scene(0);
        s.allies[0].actions[0].energy_cost = cost;
        let restrict = crate::common::restrict_turn(&mut s, "lock", lock, Target::SelfUnit, None);
        s.allies[0].actions[1].effects.push(restrict);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, casts, "{lock:?} with cost {cost}");
        close(
            state(&r, UnitId(0)).energy,
            if casts == 1 { 30. } else { 40. },
        );
        close(
            state(&r, UnitId(1)).hp,
            if casts == 1 { 990. } else { 983. },
        );
    }
}

#[test]
fn skips_unselectable_targets_and_spends_nothing_with_an_empty_pool() {
    for other in [false, true] {
        let mut s = scene(0);
        if other {
            s.waves[0].push(unit(UnitId(2), 1.));
        }
        let hide = crate::common::restrict_turn(
            &mut s,
            "hide",
            Permission::Target,
            Target::AbilityTarget,
            None,
        );
        s.allies[0].actions[1].effects.push(hide);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 990.);
        if other {
            assert_eq!(r.actions, 2);
            close(state(&r, UnitId(2)).hp, 993.);
        } else {
            assert_eq!(r.actions, 1);
            close(state(&r, UnitId(0)).energy, 30.);
        }
    }
}

#[test]
fn an_extra_skill_ignores_a_basic_with_the_same_name_in_either_order() {
    for reverse in [false, true] {
        let mut s = scene(0);
        s.allies[0].actions[1].id = "skill".into();
        if reverse {
            s.allies[0].actions.reverse();
        }
        let r = simulate(&s, 42).unwrap();
        assert_eq!((r.actions, r.ally_skill_points), (2, 0));
        close(state(&r, UnitId(0)).energy, 60.);
        close(state(&r, UnitId(1)).hp, 983.);
    }
}

#[test]
fn an_ally_extra_skill_uses_the_casters_skill_and_the_selected_teammate() {
    let owner = UnitId(0);
    let mut hero = unit(owner, 100.);
    hero.actions = vec![
        action("aid", vec![damage(90., Target::AllEnemies)]),
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action(
                "aid",
                vec![Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::Primary,
                        ..TargetSelection::new(TargetSide::Friendly)
                    },
                    effects: vec![Effect::Energy {
                        target: Target::ContextTarget,
                        amount: 7.,
                    }],
                }],
            )
        },
    ];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 1.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers.push(Trigger::new(
        owner,
        BattleEvent::BattleStart,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                exclude_self: true,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![request(Some("aid"), Target::ContextTarget)],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, owner).energy, 0.);
    close(state(&r, UnitId(1)).energy, 7.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

#[test]
fn rejects_missing_ambiguous_friendly_or_non_skill_requests() {
    for (id, target, message) in [
        (None, Target::SelfUnit, "requires an action ID"),
        (
            Some("unknown"),
            Target::SelfUnit,
            "unknown extra_skill action",
        ),
        (
            Some("basic"),
            Target::SelfUnit,
            "unique enemy-targeted skill",
        ),
        (Some("skill"), Target::AllAllies, "self_unit request"),
    ] {
        let mut s = scene(0);
        s.mechanics.triggers[0].effects = vec![request(id, target)];
        assert!(simulate(&s, 42).unwrap_err().contains(message));
    }
    let mut duplicate = scene(0);
    let copy = duplicate.allies[0].actions[0].clone();
    duplicate.allies[0].actions.push(copy);
    let mut friendly = scene(0);
    friendly
        .mechanics
        .ally_target_actions
        .insert(UnitId(0), ["skill".into()].into());
    let mut unbound = scene(0);
    unbound.allies[0].actions[0].effects = vec![damage(7., Target::AllEnemies)];
    for invalid in [duplicate, friendly, unbound] {
        assert!(simulate(&invalid, 42)
            .unwrap_err()
            .contains("unique enemy-targeted skill"));
    }
}

#[test]
fn rejects_another_owners_listener_and_requests_outside_a_cast() {
    let mut other = scene(0);
    other.allies.push(unit(UnitId(1), 1.));
    crate::common::number_enemies(&mut other);
    other.mechanics.triggers[0].owner = UnitId(1).into();
    let mut outside = scene(0);
    outside.mechanics.triggers[0].event = BattleEvent::TurnStart;
    for invalid in [other, outside] {
        assert!(simulate(&invalid, 42)
            .unwrap_err()
            .contains("caster's own basic attack or skill"));
    }
}

#[cfg(feature = "diagnostics")]
fn replay_primary(s: &Scenario, replacement: Option<UnitId>) -> Result<BattleResult, String> {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
    let draws: Vec<_> = replacement
        .into_iter()
        .map(|target| {
            json!({
                "step": 2, "actor": 0, "action": "skill",
                "result": {"kind": "uniform_enemy", "target": target}
            })
        })
        .collect();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version": 1,
        "steps": [
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"basic","target":1}},
            {"point":"insert","choice":{"kind":"skip"}}
        ],
        "random_outcomes": draws
    })).unwrap();
    Ok(replay(&file, 42, &script)?.battle_result().clone())
}

#[cfg(feature = "diagnostics")]
#[test]
fn keeps_the_manual_primary_without_drawing_or_opening_an_extra_turn() {
    let mut s = scene(0);
    s.max_actions = 2;
    let mut low = unit(UnitId(2), 1.);
    low.initial_hp = 100.;
    s.waves[0].push(low);
    let r = replay_primary(&s, None).unwrap();
    close(state(&r, UnitId(1)).hp, 983.);
    close(state(&r, UnitId(2)).hp, 100.);
    close(r.elapsed_av, 100.);
    let order: Vec<_> = r
        .events
        .iter()
        .filter(|e| {
            e.kind.ends_with("turn_start") || matches!(e.kind.as_str(), "action" | "action_end")
        })
        .map(|e| (e.kind.as_str(), e.action.as_deref()))
        .collect();
    assert_eq!(
        order,
        [
            ("normal_turn_start", None),
            ("action", Some("basic")),
            ("action_end", Some("basic")),
            ("action", Some("skill")),
            ("action_end", Some("skill")),
        ]
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn draws_after_refill_and_rejects_a_dead_or_locked_recorded_target() {
    let mut s = scene(0);
    s.max_actions = 2;
    s.mechanics.queue_capacity = Some(3);
    s.waves[0][0].initial_hp = 10.;
    let mut hidden = unit(UnitId(2), 1.);
    hidden.initial_hp = 50.;
    s.waves[0].extend([hidden, unit(UnitId(3), 1.), unit(UnitId(4), 1.)]);
    let hide = crate::common::restrict_turn(
        &mut s,
        "hide",
        Permission::Target,
        Target::EnemyLowestHp,
        None,
    );
    s.allies[0].actions[1].effects.push(hide);
    for target in [UnitId(1), UnitId(2)] {
        let err = replay_primary(&s, Some(target)).unwrap_err();
        assert!(err.contains("illegal uniform_enemy target"), "{err}");
    }
    for selected in [UnitId(3), UnitId(4)] {
        let r = replay_primary(&s, Some(selected)).unwrap();
        assert!(!state(&r, UnitId(1)).alive);
        close(state(&r, UnitId(2)).hp, 50.);
        close(state(&r, selected).hp, 993.);
        close(state(&r, UnitId(0)).energy, 60.);
    }
}

#[test]
fn extra_skill_copies_keep_both_flags_and_terminate_without_consuming_the_budget() {
    for limit in [14, 40] {
        let mut s = scene(1);
        s.max_actions = limit;
        s.mechanics.dynamic_values.insert(
            UnitId(0),
            ["copies", "extra", "payments", "both"]
                .map(|key| (key.into(), 0.))
                .into(),
        );
        s.mechanics.triggers.extend([
            hook(BattleEvent::BeforeActionCopy, vec![Effect::CopyAction]),
            hook(BattleEvent::SkillPointsSpent, vec![count("payments")]),
            hook(
                BattleEvent::ActionEnd,
                vec![
                    count_if(Condition::CopiedAction, "copies"),
                    count_if(Condition::ExtraSkill, "extra"),
                    count_if(
                        Condition::All {
                            conditions: vec![Condition::ExtraSkill, Condition::CopiedAction],
                        },
                        "both",
                    ),
                ],
            ),
        ]);
        let r = simulate(&s, 42).unwrap();
        // 普通战技和它的副本各请求一次额外战技，额外战技本身仍能被复制。
        assert_eq!(r.actions, 6);
        assert_eq!(r.termination, Termination::AvBudgetExhausted);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, UnitId(1)).hp, 958.);
        let v = &state(&r, UnitId(0)).dynamic_values;
        for (key, n) in [
            ("copies", 3.),
            ("extra", 4.),
            ("payments", 1.),
            ("both", 2.),
        ] {
            close(v[&key.into()], n);
        }
    }
}

#[test]
fn an_opted_in_extra_skill_copy_can_schedule_exactly_one_more_generation() {
    for (points, expected, copied_extras, hp) in [(0, 5, 2., 962.), (1, 10, 4., 930.)] {
        let mut s = scene(points);
        s.max_actions = 50;
        s.mechanics
            .dynamic_values
            .insert(UnitId(0), [("copied_extras".into(), 0.)].into());
        s.mechanics.triggers.extend([
            Trigger {
                action: Some("skill".into()),
                ..hook(BattleEvent::BeforeActionCopy, vec![Effect::CopyAction])
            },
            hook(
                BattleEvent::BeforeSkillUse,
                vec![
                    Effect::RequestExtraSkillFromCopy,
                    Effect::RequestExtraSkillFromCopy,
                ],
            ),
            hook(
                BattleEvent::ActionEnd,
                vec![count_if(
                    Condition::All {
                        conditions: vec![Condition::ExtraSkill, Condition::CopiedAction],
                    },
                    "copied_extras",
                )],
            ),
        ]);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, expected);
        assert_eq!(r.termination, Termination::AvBudgetExhausted);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, UnitId(1)).hp, hp);
        close(
            state(&r, UnitId(0)).dynamic_values[&"copied_extras".into()],
            copied_extras,
        );
    }
}

#[test]
fn a_party_choice_queues_one_extra_skill_on_the_selected_ally() {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
    };
    let user = UnitId(0);
    let recipient = UnitId(1);
    let mut s = scenario(
        vec![unit(user, 100.), unit(recipient, 1.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_av = 105.;
    s.max_actions = 5;
    s.ally_skill_points.initial = 0;
    let repeat = request(Some("aid"), Target::ContextTarget);
    s.allies[0].actions = vec![
        action(
            "assign",
            vec![Effect::ChoosePartyMember {
                effects: vec![repeat.clone()],
            }],
        ),
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action(
                "aid",
                vec![
                    Effect::Energy {
                        target: Target::AbilityTarget,
                        amount: 7.,
                    },
                    Effect::WithTargets {
                        selection: TargetSelection::new(TargetSide::Friendly),
                        effects: vec![repeat],
                    },
                ],
            )
        },
    ];
    s.mechanics
        .ally_target_actions
        .insert(user, ["aid".into()].into());
    let mut b = BattleSession::new(&s, 42).unwrap();
    let mut selections = 0;
    while let BattleStep::Decision(d) = b.advance().unwrap() {
        let id = d.id;
        match d.point {
            DecisionPoint::Insert => b.submit(id, None).unwrap(),
            DecisionPoint::NormalTurn => {
                let op = d.legal[0].clone();
                b.submit(id, Some(op)).unwrap();
            }
            DecisionPoint::SegmentTarget => {
                selections += 1;
                let op = d.legal[0].clone();
                b.submit_targeted(id, op, recipient).unwrap();
            }
            DecisionPoint::ExtraTurn => panic!("extra skill opened an extra turn"),
        }
    }
    let r = b.into_result().unwrap();
    assert_eq!((selections, r.actions, r.ally_skill_points), (1, 2, 0));
    close(state(&r, user).energy, 0.);
    close(state(&r, recipient).energy, 7.);
}
