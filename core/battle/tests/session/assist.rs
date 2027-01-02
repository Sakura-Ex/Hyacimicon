//! 助战的实付资源在登记者和选招者之间只结算一次。
mod payment;
use crate::common::*;
use battle_core::{
    decision::{DecisionPoint, Operation},
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

fn assist_scene() -> Scenario {
    let mut caster = unit(UnitId(1), 1.);
    let mut skill = action("assist", vec![damage(10., Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    caster.actions.push(skill);
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), caster],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s.ally_skill_points.initial = 1;
    s.mechanics.assist_skills.insert(
        UnitId(1),
        AssistSkill {
            action: "assist".into(),
            charges: "charges".into(),
            flag_turns: "flag".into(),
            self_use: "self".into(),
            partner_index: "partner".into(),
            partners: vec![UnitId(0)],
            user_energy: 4.,
            ..Default::default()
        },
    );
    s.mechanics
        .dynamic_values
        .insert(UnitId(1), [("charges".into(), 1.)].into());
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::EnergyGained,
        subject: None,
        action: None,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::SkillPoints {
            amount: Expression::Constant { value: -1. },
        }],
    });
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::SkillPointsSpent,
        subject: Some(UnitId(1).into()),
        action: Some("assist".into()),
        uses: 0,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::Energy {
            amount: 7.,
            target: Target::SelfUnit,
        }],
    });
    s
}

#[test]
fn an_assist_reserves_its_cost_before_the_users_energy_listeners() {
    let s = assist_scene();
    let mut session = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let (id, op) = (d.id, d.legal.iter().find(|op| op.actor == 1).cloned());
        session.submit(id, op).unwrap();
    }
    for r in [session.into_result().unwrap(), simulate(&s, 42).unwrap()] {
        assert_eq!((r.ally_skill_points, r.actions), (0, 1));
        close(state(&r, UnitId(0)).energy, 4.);
        close(state(&r, UnitId(1)).energy, 7.);
        close(state(&r, UnitId(2)).hp, 990.);
    }
}

fn write(key: &str, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

#[test]
fn assist_listeners_observe_the_whole_payment_in_marker_order() {
    use Expression::{Constant, Event, TargetEnergy, Variable};
    let owner = UnitId(1);
    let mut s = assist_scene();
    s.allies[1].initial_energy = 10.;
    s.allies[1].actions[1].energy_cost = 10.;
    s.mechanics.dynamic_values.insert(
        owner,
        [
            ("self".into(), 1.),
            ("partner".into(), 0.),
            ("charges".into(), 1.),
        ]
        .into(),
    );
    // 每个步骤读取上一步保存的变量，同时核对通知顺序和第一步看到的余额。
    let copy = |to: &str, from: &str| write(to, Variable { key: from.into() });
    let energy = TargetEnergy {
        target: Target::SelfUnit,
    };
    s.mechanics.triggers = vec![
        Trigger::on_dynamic_value_change(
            owner,
            "self",
            vec![
                copy("remaining", "charges"),
                copy("index", "partner"),
                write("energy", energy),
                Effect::SkillPoints {
                    amount: Constant { value: -1. },
                },
            ],
        ),
        Trigger::on_dynamic_value_change(owner, "partner", vec![copy("matched", "index")]),
        Trigger::on_dynamic_value_change(
            owner,
            "charges",
            vec![
                copy("ready", "matched"),
                write(
                    "spent",
                    Event {
                        field: EventValue::DynamicValueDelta,
                    },
                ),
                Effect::Energy {
                    amount: -10.,
                    target: Target::SelfUnit,
                },
            ],
        ),
        Trigger::new(
            owner,
            BattleEvent::SkillPointsSpent,
            vec![copy("points", "ready")],
        ),
        Trigger::new(
            owner,
            BattleEvent::EnergySpent,
            vec![
                copy("paid", "points"),
                write(
                    "cost",
                    Event {
                        field: EventValue::EnergyDelta,
                    },
                ),
            ],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    #[cfg(feature = "diagnostics")]
    {
        let trace = battle_core::diagnostics::simulate(&s, 42, true)
            .unwrap()
            .events;
        let payment: Vec<_> = trace
            .iter()
            .filter(|e| matches!(e.kind.as_str(), "assist" | "energy_cost"))
            .map(|e| (e.kind.as_str(), e.amount))
            .collect();
        assert_eq!(payment, [("assist", None), ("energy_cost", Some(10.))]);
    }
    let caster = state(&r, owner);
    assert_eq!((r.ally_skill_points, caster.energy), (0, 0.));
    let v = &caster.dynamic_values;
    assert_eq!((v[&"remaining".into()], v[&"energy".into()]), (0., 0.));
    assert_eq!(
        (v[&"spent".into()], v[&"paid".into()], v[&"cost".into()]),
        (-1., 1., -10.)
    );
    assert_eq!(state(&r, UnitId(2)).hp, 990.);
}

#[test]
fn extra_assist_pays_energy_once_and_preserves_its_charge_and_identity() {
    let owner = UnitId(1);
    let mut s = assist_scene();
    s.max_actions = 2;
    s.ally_skill_points.initial = 0;
    let caster = &mut s.allies[1];
    caster.stats.speed = 200.;
    caster.initial_energy = 10.;
    caster.actions[0] = action(
        "call",
        vec![Effect::Request {
            kind: RequestKind::ExtraSkill,
            action: Some("assist".into()),
            target: Target::SelfUnit,
        }],
    );
    caster.actions[1].energy_cost = 10.;
    caster.actions[1].effects.push(Effect::Conditional {
        condition: Condition::ExtraSkill,
        then_effects: vec![write("extra", Expression::Constant { value: 1. })],
        else_effects: vec![],
    });
    s.mechanics
        .dynamic_values
        .get_mut(&owner)
        .unwrap()
        .insert("self".into(), 0.);
    s.mechanics.triggers = vec![Trigger::on_dynamic_value_change(
        owner,
        "self",
        vec![
            write(
                "balance",
                Expression::TargetEnergy {
                    target: Target::SelfUnit,
                },
            ),
            Effect::Energy {
                amount: -10.,
                target: Target::SelfUnit,
            },
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    let caster = state(&r, owner);
    let v = &caster.dynamic_values;
    assert_eq!((caster.energy, v[&"balance".into()]), (0., 0.));
    assert_eq!((v[&"charges".into()], v[&"extra".into()]), (1., 1.));
    assert_eq!(state(&r, UnitId(2)).hp, 990.);
}

#[test]
fn assist_is_offered_only_when_a_full_charge_can_be_spent_above_the_floor() {
    for (initial, offered) in [(1., false), (2., true)] {
        let mut s = assist_scene();
        let owner = UnitId(1);
        s.mechanics
            .dynamic_values
            .entry(owner)
            .or_default()
            .insert("charges".into(), initial);
        s.mechanics
            .resource_limits
            .entry(owner)
            .or_default()
            .insert(
                "charges".into(),
                ResourceLimit {
                    domain: ResourceDomain::Integer,
                    minimum: 1.,
                    maximum: ResourceMaximum::Fixed(2.),
                },
            );
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected a turn choice")
        };
        assert_eq!(
            d.legal.contains(&Operation {
                actor: 1,
                action: 1
            }),
            offered
        );
        let result = simulate(&s, 42).unwrap();
        assert_eq!(state(&result, owner).dynamic_values[&"charges".into()], 1.);
        assert_eq!(result.ally_skill_points, u8::from(!offered));
    }
}

#[test]
fn a_request_only_skill_cannot_be_selected_through_an_assist() {
    let mut s = assist_scene();
    s.mechanics
        .request_only_actions
        .insert(UnitId(1), ["assist".into()].into());
    // 分别让队友和登记者先行动。两人都只能主动选择等待。
    for (speed, actor) in [(1., 0), (200., 1)] {
        s.allies[1].stats.speed = speed;
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected a turn choice")
        };
        assert_eq!(d.legal, [Operation { actor, action: 0 }]);
        let result = simulate(&s, 42).unwrap();
        assert_eq!(result.ally_skill_points, 1);
        close(
            state(&result, UnitId(1)).dynamic_values[&"charges".into()],
            1.,
        );
    }

    // 明确请求该技能仍可执行。
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::Request {
            kind: RequestKind::ExtraSkill,
            action: Some("assist".into()),
            target: Target::SelfUnit,
        }],
    ));
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(2)).hp, 990.);
    assert_eq!(result.ally_skill_points, 1);
}

fn segmented_assist() -> Scenario {
    let mut s = assist_scene();
    s.waves[0].push(unit(UnitId(3), 1.));
    s.waves[0][0].initial_hp = 800.;
    s.allies[1].actions[1].effects.extend([
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(30., Target::AbilityTarget),
    ]);
    s.mechanics
        .assist_skills
        .get_mut(&UnitId(1))
        .unwrap()
        .other_effects
        .push(Effect::Energy {
            target: Target::SelfUnit,
            amount: 5.,
        });
    s
}

fn replace_assist_role(s: &mut Scenario, id: usize) -> Effect {
    s.allies[id].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    Effect::ConsumeHp {
        target: Target::SelfUnit,
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
    }
}

#[test]
fn assist_completion_keeps_bonus_scripts_with_the_original_caster() {
    for during_bonus in [false, true] {
        let mut s = assist_scene();
        s.mechanics.triggers.clear();
        let revive = replace_assist_role(&mut s, 1);
        let rule = s.mechanics.assist_skills.get_mut(&UnitId(1)).unwrap();
        rule.other_effects = vec![Effect::Energy {
            target: Target::AllEnemies,
            amount: 3.,
        }];
        rule.partner_effects = vec![Effect::Energy {
            target: Target::AllEnemies,
            amount: 11.,
        }];
        if during_bonus {
            rule.other_effects.push(revive);
        } else {
            s.allies[1].actions[1].effects.push(revive);
        }
        let result = simulate(&s, 42).unwrap();
        assert_eq!((result.ally_skill_points, result.actions), (0, 1));
        close(state(&result, UnitId(1)).hp, 500.);
        close(state(&result, UnitId(2)).hp, 990.);
        close(
            state(&result, UnitId(2)).energy,
            if during_bonus { 3. } else { 0. },
        );
    }
}

#[test]
fn assist_completion_cannot_pay_handover_energy_to_the_next_life() {
    let mut s = assist_scene();
    let revive = replace_assist_role(&mut s, 0);
    s.mechanics.triggers = vec![Trigger {
        subject: Some(UnitId(1).into()),
        uses: 1,
        ..Trigger::new(UnitId(0), BattleEvent::DynamicValueChanged, vec![revive])
    }];
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(0)).hp, 500.);
    close(state(&result, UnitId(0)).energy, 0.);
    close(state(&result, UnitId(2)).hp, 990.);
}

#[test]
fn assist_completion_keeps_the_paid_cast_but_releases_a_replaced_users_turn() {
    let mut s = segmented_assist();
    s.max_actions = 3;
    s.max_av = 105.;
    s.mechanics
        .assist_skills
        .get_mut(&UnitId(1))
        .unwrap()
        .extra_turn = true;
    let revive = replace_assist_role(&mut s, 0);
    s.mechanics.triggers[0].effects = vec![revive];
    let mut manual = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = manual.advance().unwrap() {
        let (id, op) = match d.point {
            DecisionPoint::Insert => (d.id, None),
            DecisionPoint::NormalTurn => (
                d.id,
                Some(d.legal.iter().find(|op| op.actor == 1).unwrap().clone()),
            ),
            other => panic!("stale control after revival: {other:?}"),
        };
        manual.submit(id, op).unwrap();
    }
    for result in [manual.into_result().unwrap(), simulate(&s, 42).unwrap()] {
        assert_eq!((result.ally_skill_points, result.actions), (0, 1));
        close(state(&result, UnitId(0)).hp, 500.);
        close(state(&result, UnitId(1)).energy, 12.);
        close(state(&result, UnitId(2)).hp, 760.);
        close(state(&result, UnitId(3)).hp, 990.);
    }
}

#[test]
fn an_assist_allows_manual_retargeting_and_applies_the_reward_once() {
    let mut s = segmented_assist();
    // 登记者自动行动时，助战的选招权仍归当前队员。
    s.mechanics.automatic_allies.insert(UnitId(1));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing turn")
        };
        if d.point == DecisionPoint::NormalTurn {
            break (
                d.id,
                d.legal.iter().find(|op| op.actor == 1).unwrap().clone(),
            );
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    };
    session.submit(id, Some(op)).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("assisted skill skipped target selection")
    };
    assert_eq!(d.point, DecisionPoint::SegmentTarget);
    let (id, op) = (d.id, d.legal[0].clone());
    close(d.observation.units[1].energy, 7.);
    let mut other = session.fork().unwrap();
    for (game, target) in [(&mut session, UnitId(3)), (&mut other, UnitId(2))] {
        game.submit_targeted(id, op.clone(), target).unwrap();
        let BattleStep::Finished(r) = game.advance().unwrap() else {
            panic!("expected a complete assist")
        };
        assert_eq!((r.ally_skill_points, r.actions), (0, 1));
        close(state(r, UnitId(0)).energy, 4.);
        close(state(r, UnitId(1)).energy, 12.);
        close(
            state(r, UnitId(3)).hp,
            if target == UnitId(3) { 960. } else { 990. },
        );
    }
}

#[test]
fn a_segmented_assist_follows_the_users_control_setting() {
    for caster_is_automatic in [false, true] {
        let mut s = segmented_assist();
        s.mechanics.automatic_allies.insert(UnitId(0));
        if caster_is_automatic {
            s.mechanics.automatic_allies.insert(UnitId(1));
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            assert_eq!(d.point, DecisionPoint::Insert);
            let id = d.id;
            session.submit(id, None).unwrap();
        }
        let r = session.into_result().unwrap();
        close(state(&r, UnitId(2)).hp, 760.);
        close(state(&r, UnitId(3)).hp, 990.);
        close(state(&r, UnitId(1)).energy, 12.);
    }
}

#[test]
fn a_friendly_assist_keeps_the_committed_primary_for_an_area_attack() {
    let mut s = assist_scene();
    s.mechanics
        .ally_target_actions
        .insert(UnitId(1), ["assist".into()].into());
    s.allies[1].actions[1].effects.insert(
        0,
        Effect::Energy {
            target: Target::AbilityTarget,
            amount: 20.,
        },
    );
    for target in [UnitId(0), UnitId(1)] {
        let mut session = BattleSession::new(&s, 42).unwrap();
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            let (id, op) = (d.id, d.legal.iter().find(|o| o.actor == 1).cloned());
            if let Some(op) = op {
                assert!(session
                    .legal_primary_targets(id, &op)
                    .unwrap()
                    .contains(&target));
                session.submit_targeted(id, op, target).unwrap();
            } else {
                session.submit(id, None).unwrap();
            }
        }
        let r = session.into_result().unwrap();
        close(
            state(&r, UnitId(0)).energy,
            if target == UnitId(0) { 24. } else { 4. },
        );
        close(
            state(&r, UnitId(1)).energy,
            if target == UnitId(1) { 27. } else { 7. },
        );
        close(state(&r, UnitId(2)).hp, 990.);
    }
}

#[test]
fn a_self_assist_preserves_the_extra_turn_across_all_segments() {
    let mut s = segmented_assist();
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        }],
    });
    let extra_bonus = Effect::Conditional {
        condition: Condition::ExtraTurn,
        then_effects: vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 10.,
        }],
        else_effects: vec![],
    };
    let effects = &mut s.allies[1].actions[1].effects;
    effects.insert(0, extra_bonus.clone());
    effects.push(extra_bonus);
    let r = simulate(&s, 42).unwrap();
    assert_eq!((r.ally_skill_points, r.actions), (0, 1));
    close(state(&r, UnitId(1)).energy, 27.);
}

fn lethal_handover() -> Scenario {
    let mut s = assist_scene();
    s.mechanics
        .ally_target_actions
        .insert(UnitId(1), ["assist".into()].into());
    s.mechanics.ally_target_weights.insert(
        UnitId(1),
        [("assist".into(), [(UnitId(0), 1.)].into())].into(),
    );
    s.allies[1].actions[1].effects.insert(
        0,
        Effect::Energy {
            target: Target::AbilityTarget,
            amount: 20.,
        },
    );
    s.mechanics.triggers[0].effects = vec![Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
        target: Target::SelfUnit,
    }];
    s
}

fn targeted_assist(s: &Scenario) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let (id, op) = (d.id, d.legal.iter().find(|o| o.actor == 1).cloned());
        if let Some(op) = op {
            session.submit_targeted(id, op, UnitId(0)).unwrap();
        } else {
            session.submit(id, None).unwrap();
        }
    }
    session.into_result().unwrap()
}

fn check_handover(r: BattleResult) {
    assert!(!state(&r, UnitId(0)).alive);
    close(state(&r, UnitId(1)).energy, 7.);
    close(state(&r, UnitId(2)).hp, 990.);
    assert_eq!((r.ally_skill_points, r.actions), (0, 1));
}

#[test]
fn an_assist_keeps_its_area_hit_if_the_selected_ally_dies_during_payment() {
    let s = lethal_handover();
    check_handover(targeted_assist(&s));
}

#[test]
fn a_paid_assist_retains_the_primary_for_dynamic_values_after_death() {
    let mut s = lethal_handover();
    s.mechanics.ally_target_weights.clear();
    s.allies[1].actions[1].effects[0] = Effect::DynamicEnergy {
        target: Target::AbilityTarget,
        amount: Expression::TargetMaxEnergy {
            target: Target::AbilityTarget,
        },
    };
    check_handover(targeted_assist(&s));
}

#[test]
fn a_front_only_assist_cannot_retarget_the_backline_during_payment() {
    let mut s = lethal_handover();
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
    ];
    check_handover(simulate(&s, 42).unwrap());
}

#[test]
fn queued_and_interactive_extra_turns_settle_the_same_assist() {
    for preselected in [false, true] {
        for (charges, free, expected) in [
            (0., false, (1, 1000., 0., false)),
            (1., false, (0, 990., 0., true)),
            (0., true, (0, 990., 0., true)),
        ] {
            let mut s = assist_scene();
            let owner = UnitId(1);
            s.max_av = 10.;
            s.allies[1].actions.remove(0);
            let rule = s.mechanics.assist_skills.get_mut(&owner).unwrap();
            rule.self_free = free;
            rule.self_effects = vec![write("bonus", Expression::Constant { value: 1. })];
            s.mechanics
                .dynamic_values
                .insert(owner, [("charges".into(), charges)].into());
            s.mechanics.triggers = vec![Trigger::new(
                owner,
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: preselected.then(|| "assist".into()),
                    target: Target::SelfUnit,
                }],
            )];
            let r = simulate(&s, 42).unwrap();
            let fields = &state(&r, owner).dynamic_values;
            assert_eq!(
                (
                    r.ally_skill_points,
                    state(&r, UnitId(2)).hp,
                    fields[&"charges".into()],
                    fields.contains_key(&"bonus".into())
                ),
                expected,
                "preselected={preselected} charges={charges} free={free}"
            );
        }
    }
}

#[test]
fn assist_options_respect_the_partner_limit_after_spending_a_charge() {
    let mut s = assist_scene();
    let owner = UnitId(1);
    s.mechanics
        .dynamic_values
        .entry(owner)
        .or_default()
        .insert("partner".into(), 0.);
    s.mechanics
        .resource_limits
        .entry(owner)
        .or_default()
        .insert(
            "partner".into(),
            ResourceLimit {
                domain: ResourceDomain::Integer,
                minimum: 0.,
                maximum: ResourceMaximum::Variable("charges".into()),
            },
        );
    for (charges, available, points) in [(1., false, 1), (2., true, 0)] {
        s.mechanics
            .dynamic_values
            .get_mut(&owner)
            .unwrap()
            .insert("charges".into(), charges);
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected the first ally to select an action")
        };
        let (id, op) = (d.id, d.legal.iter().find(|op| op.actor == 1).cloned());
        assert_eq!(op.is_some(), available);
        if let Some(op) = op {
            session.submit(id, Some(op)).unwrap();
        }
        let result = simulate(&s, 42).unwrap();
        assert_eq!(result.ally_skill_points, points);
        let fields = &state(&result, owner).dynamic_values;
        assert_eq!(fields[&"partner".into()], f64::from(available));
        assert_eq!(fields[&"charges".into()], 1.);
    }
}
