//! 独立验证复制窗口、目标重选、动作额度和费用。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::{simulate, BattleSession},
    model::*,
};
const ACTOR: UnitId = UnitId(0);
const FIRST: UnitId = UnitId(1);
const SECOND: UnitId = UnitId(2);
fn scene() -> Scenario {
    scene_with(vec![Effect::CopyAction, Effect::CopyAction])
}
fn scene_with(window: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(ACTOR, 100.)],
        vec![vec![unit(FIRST, 1.), unit(SECOND, 1.)]],
    );
    s.ally_skill_points.initial = 1;
    s.max_actions = 2;
    s.max_av = 110.;
    let mut skill = action(
        "strike",
        vec![Effect::Conditional {
            condition: Condition::CopiedAction,
            then_effects: vec![damage(7., Target::AbilityTarget)],
            else_effects: vec![damage(50., Target::AbilityTarget)],
        }],
    );
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    skill.energy_gain = 10.;
    s.allies[0].actions = vec![skill];
    s.mechanics
        .register_trigger(Trigger::new(ACTOR, BattleEvent::BeforeActionCopy, window));
    s
}
fn replace_caster() -> Effect {
    Effect::ConsumeHp {
        target: Target::SelfUnit,
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
    }
}

fn caster_with_revival(window: Vec<Effect>) -> Scenario {
    let mut s = scene_with(window);
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.75,
        av_penalty: 0.,
    });
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s
}

#[test]
fn copy_window_cannot_hand_the_unpaid_action_to_the_revived_caster() {
    for request in [false, true] {
        let mut window = Vec::new();
        if request {
            window.push(Effect::CopyAction);
        }
        window.push(replace_caster());
        let r = simulate(&caster_with_revival(window), 42).unwrap();
        close(state(&r, ACTOR).hp, 750.);
        assert_eq!(r.actions, 0);
        assert_eq!(r.ally_skill_points, 1);
        close(state(&r, FIRST).hp, 1000.);
    }
}

#[test]
fn paid_cast_keeps_its_cost_but_cannot_hit_or_reward_the_revived_caster() {
    for event in [
        BattleEvent::ActionStart,
        BattleEvent::SkillPointsSpent,
        BattleEvent::BeforeSkillUse,
    ] {
        let mut s = caster_with_revival(vec![]);
        s.mechanics
            .register_trigger(Trigger::new(ACTOR, event, vec![replace_caster()]));
        // 第三方仍能观察本次已提交的扣费与结束，两个时点各派发一次。
        for (notice, amount) in [
            (BattleEvent::SkillPointsSpent, 1.),
            (BattleEvent::ActionEnd, 10.),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(ACTOR.into()),
                ..Trigger::new(
                    FIRST,
                    notice,
                    vec![Effect::Energy {
                        target: Target::SelfUnit,
                        amount,
                    }],
                )
            });
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ACTOR).hp, 750.);
        assert_eq!(r.actions, 1);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, FIRST).energy, 11.);
        close(state(&r, FIRST).hp, 1000.);
        close(state(&r, ACTOR).energy, 0.);
    }
}

#[test]
fn a_completed_copy_cannot_charge_the_new_life_for_its_original() {
    let mut s = caster_with_revival(vec![Effect::CopyAction]);
    s.allies[0].actions[0].effects.push(replace_caster());
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ACTOR).hp, 750.);
    assert_eq!(r.actions, 1);
    assert_eq!(r.ally_skill_points, 1);
    close(state(&r, FIRST).hp, 993.);
    close(state(&r, ACTOR).energy, 0.);
}

#[test]
fn a_committed_turn_segment_stops_at_the_next_choice_when_the_caster_changes_life() {
    let mut s = caster_with_revival(vec![]);
    s.allies[0].actions[0].effects = vec![
        damage(10., Target::AbilityTarget),
        replace_caster(),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(20., Target::AbilityTarget),
    ];
    let mut session = BattleSession::new(&s, 42).unwrap();
    while let battle_core::engine::BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        let op = match d.point {
            battle_core::decision::DecisionPoint::Insert => None,
            battle_core::decision::DecisionPoint::NormalTurn => Some(d.legal[0].clone()),
            other => panic!("unexpected decision {other:?}"),
        };
        session.submit(id, op).unwrap();
    }
    for r in [session.into_result().unwrap(), simulate(&s, 42).unwrap()] {
        assert_eq!(r.actions, 1);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, ACTOR).hp, 750.);
        close(state(&r, ACTOR).energy, 0.);
        close(state(&r, FIRST).hp + state(&r, SECOND).hp, 1990.);
    }
}

#[test]
fn requests_coalesce_and_only_original_pays() {
    let r = simulate(&scene(), 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, ACTOR).energy, 20.);
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, FIRST).hp + state(&r, SECOND).hp, 1943.);
}
#[test]
fn lethal_copy_precedes_original_and_rebinds_the_survivor() {
    let mut s = scene();
    s.waves[0][0].initial_hp = 5.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, FIRST).hp, 0.);
    close(state(&r, SECOND).hp, 950.);
}
#[test]
fn self_target_actions_do_not_open_the_copy_window() {
    let mut s = scene();
    s.mechanics
        .self_target_actions
        .insert(ACTOR, ["strike".into()].into());
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, ACTOR).energy, 10.);
    s.mechanics
        .self_target_actions
        .insert(ACTOR, ["missing".into()].into());
    let Err(error) = BattleSession::new(&s, 42) else {
        panic!("unknown self-targeted action was accepted")
    };
    assert!(
        error.contains("invalid self target action") && error.contains("missing"),
        "{error}"
    );
}
#[test]
fn copy_effect_outside_the_window_is_rejected() {
    let mut s = scene();
    s.allies[0].actions[0].effects = vec![Effect::CopyAction];
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        "copy_action requires before_action_copy"
    );
}

fn debit() -> Effect {
    Effect::SkillPoints {
        amount: battle_core::expression::Expression::Constant { value: -1. },
    }
}
#[test]
fn an_unpaid_action_cannot_overdraw_after_a_listener_without_a_copy() {
    let mut s = scene_with(vec![debit()]);
    s.max_av = 101.;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 0);
    assert_eq!(r.actions, 0);
    close(state(&r, ACTOR).energy, 0.);
    close(state(&r, FIRST).hp, 1000.);
}
#[test]
fn copied_preselected_and_interactive_extra_turns_pay_only_when_the_original_runs() {
    for limit in [1, 2] {
        for selected in [true, false] {
            let mut s = scene();
            s.max_actions = limit;
            s.max_av = 50.;
            let extra = if selected {
                Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: Some("strike".into()),
                    target: Target::SelfUnit,
                }
            } else {
                Effect::RequestExtraTurn {
                    priority: InsertActionPriority::Normal,
                }
            };
            s.mechanics.register_trigger(Trigger::new(
                ACTOR,
                BattleEvent::BattleStart,
                vec![extra],
            ));
            s.mechanics.register_trigger(Trigger::new(
                ACTOR,
                BattleEvent::SkillPointsSpent,
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 5.,
                }],
            ));
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.actions, limit, "preselected={selected}");
            assert_eq!(
                r.ally_skill_points,
                if limit == 1 { 1 } else { 0 },
                "limit={limit} preselected={selected}"
            );
            close(state(&r, ACTOR).energy, if limit == 1 { 10. } else { 25. });
        }
    }
}
#[test]
fn repeating_an_enemy_hit_preserves_copy_eligibility() {
    for repeat in [false, true] {
        let mut s = scene();
        let hit = damage(7., Target::EnemyLowestHp);
        s.allies[0].actions[0].effects = if repeat {
            vec![Effect::Repeat {
                count: battle_core::expression::Expression::Constant { value: 1. },
                effects: vec![hit],
            }]
        } else {
            vec![hit]
        };
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2, "repeat={repeat}");
        close(state(&r, FIRST).hp + state(&r, SECOND).hp, 1986.);
    }
}

#[test]
fn enemy_selection_does_not_depend_on_how_the_hits_are_grouped() {
    use battle_core::expression::Expression;
    for e in [
        damage(7., Target::EnemyLowestHp),
        Effect::WithTargets {
            selection: TargetSelection {
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(7., Target::ContextTarget)],
        },
        Effect::PreselectedVolley {
            count: Expression::Constant { value: 1. },
            opening: vec![],
            effects: vec![damage(7., Target::ContextTarget)],
        },
        Effect::Conditional {
            condition: Condition::HasSelectableEnemy,
            then_effects: vec![damage(7., Target::EnemyLowestHp)],
            else_effects: vec![],
        },
    ] {
        let mut s = scene();
        s.allies[0].actions[0].effects = vec![e];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2, "{:?}", s.allies[0].actions[0].effects);
        close(state(&r, FIRST).hp + state(&r, SECOND).hp, 1986.);
        assert_eq!(r.ally_skill_points, 0);
    }
}

#[test]
fn nested_energy_listener_cannot_open_a_copy_on_behalf_of_the_outer_listener() {
    let mut s = scene_with(vec![Effect::Energy {
        target: Target::SelfUnit,
        amount: 2.,
    }]);
    s.allies[0].actions[0].energy_gain = 0.;
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(ACTOR, BattleEvent::EnergyGained, vec![Effect::CopyAction])
    });
    assert_eq!(
        simulate(&s, 42).unwrap_err(),
        "copy_action requires before_action_copy"
    );
}

#[test]
fn selecting_teammates_to_restore_energy_is_not_an_enemy_attack() {
    let mut s = scene();
    s.allies[0].initial_hp = 400.;
    s.allies[0].actions[0].effects = vec![Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 2.,
        }],
    }];
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, ACTOR).energy, 12.);
}

#[test]
fn an_ally_selection_preserves_nested_enemy_hits_without_copying_friendly_only_actions() {
    for offensive in [false, true] {
        let mut s = scene();
        let effect = if offensive {
            damage(7., Target::AllEnemies)
        } else {
            Effect::Energy {
                amount: 3.,
                target: Target::ContextTarget,
            }
        };
        s.allies[0].actions[0].effects = vec![Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            effects: vec![effect],
        }];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, if offensive { 2 } else { 1 });
        for id in [FIRST, SECOND] {
            close(state(&r, id).hp, if offensive { 986. } else { 1000. });
        }
        close(state(&r, ACTOR).energy, if offensive { 20. } else { 13. });
    }
}

#[test]
fn losing_an_optional_target_before_either_cast_still_allows_later_reselection() {
    for after_copy in [false, true] {
        for needs_opening in [true, false] {
            let mut s = scene();
            let hide = crate::common::restrict_turn(
                &mut s,
                "hide",
                Permission::PrimaryTarget,
                Target::AllEnemies,
                None,
            );
            let effects = &mut s.allies[0].actions[0].effects;
            effects.clear();
            if needs_opening {
                effects.push(damage(3., Target::AbilityTarget));
            }
            effects.extend([
                Effect::RemoveModifier {
                    id: "cw/status/hide".into(),
                    target: Target::AllEnemies,
                    from_any_source: true,
                },
                Effect::SelectNextEnemy {
                    target: Target::EnemyLowestHp,
                },
                damage(7., Target::AbilityTarget),
            ]);
            if after_copy {
                effects.push(Effect::Conditional {
                    condition: Condition::CopiedAction,
                    then_effects: vec![hide],
                    else_effects: vec![],
                });
            } else {
                s.mechanics.register_trigger(Trigger::new(
                    ACTOR,
                    BattleEvent::BeforeActionCopy,
                    vec![hide],
                ));
            }

            let r = simulate(&s, 42).unwrap();
            let (casts, damage, remaining) = if needs_opening {
                if after_copy {
                    (1, 10., 1)
                } else {
                    (0, 0., 1)
                }
            } else {
                (2, 14., 0)
            };
            assert_eq!(
                (r.actions, r.ally_skill_points),
                (casts, remaining),
                "after_copy={after_copy} needs_opening={needs_opening}"
            );
            close(state(&r, FIRST).hp + state(&r, SECOND).hp, 2000. - damage);
        }
    }
}

#[test]
fn copied_segments_leave_the_original_selection_available_on_both_branches() {
    use battle_core::{decision::DecisionPoint, engine::BattleStep};
    let mut s = scene();
    s.allies[0].actions[0].effects = vec![
        damage(7., Target::AbilityTarget),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(7., Target::AbilityTarget),
    ];
    let mut b = BattleSession::new(&s, 42).unwrap();
    let (id, op) = loop {
        let BattleStep::Decision(d) = b.advance().unwrap() else {
            panic!("missing segment")
        };
        let id = d.id;
        match d.point {
            DecisionPoint::Insert => b.submit(id, None).unwrap(),
            DecisionPoint::NormalTurn => {
                let op = d.legal[0].clone();
                b.submit_targeted(id, op, SECOND).unwrap();
            }
            DecisionPoint::SegmentTarget => break (id, d.legal[0].clone()),
            DecisionPoint::ExtraTurn => panic!("unexpected extra turn"),
        }
    };
    let mut default_target = b.fork().unwrap();
    default_target.submit(id, Some(op.clone())).unwrap();
    b.submit_targeted(id, op, FIRST).unwrap();
    for (session, first, second) in [(&mut b, 993., 979.), (&mut default_target, 1000., 972.)] {
        let BattleStep::Finished(r) = session.advance().unwrap() else {
            panic!("unexpected additional selection")
        };
        assert_eq!((r.actions, r.ally_skill_points), (2, 0));
        close(state(r, FIRST).hp, first);
        close(state(r, SECOND).hp, second);
    }
}

#[test]
fn a_copy_neither_charges_energy_nor_dispatches_its_payment() {
    for limit in [1, 2] {
        let mut s = scene();
        s.max_actions = limit;
        s.allies[0].initial_energy = 20.;
        let skill = &mut s.allies[0].actions[0];
        skill.energy_cost = 20.;
        skill.energy_gain = 0.;
        s.mechanics.register_trigger(Trigger::new(
            ACTOR,
            BattleEvent::EnergySpent,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 5.,
            }],
        ));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, limit);
        assert_eq!(r.ally_skill_points, if limit == 1 { 1 } else { 0 });
        close(state(&r, ACTOR).energy, if limit == 1 { 20. } else { 5. });
    }
}

#[test]
fn explicit_skill_audience_overrides_enemy_damage_for_copy_eligibility() {
    for audience in [
        SkillAudience::Caster,
        SkillAudience::SingleAlly,
        SkillAudience::Team,
        SkillAudience::Opponent,
    ] {
        let mut s = scene();
        let mut profile = BattleProfile::new(1, None, battle_core::elements::Element::Physical);
        profile.audiences.insert("strike".into(), audience);
        s.mechanics.battle_profiles.insert(ACTOR, profile);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            r.actions,
            if audience == SkillAudience::Opponent {
                2
            } else {
                1
            }
        );
        assert_eq!(r.ally_skill_points, 0);
    }
}

#[test]
fn revival_penalty_rechecks_the_deadline_before_each_cast() {
    for unit_first in [false, true] {
        // 自然回合、临场选招的额外回合、预选战技的额外回合。
        for request in [None, Some(None), Some(Some("strike"))] {
            let mut s = scene();
            s.waves[0].truncate(1);
            s.waves[0][0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.,
                av_penalty: 50.,
            });
            s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
            s.mechanics.unit_before_cycle = unit_first;
            s.max_av = if request.is_some() { 50. } else { 150. };
            s.allies[0].actions[0].effects = vec![damage(1000., Target::AllEnemies)];
            let end = if let Some(name) = request {
                s.mechanics.register_trigger(Trigger::new(
                    ACTOR,
                    BattleEvent::BattleStart,
                    vec![Effect::Request {
                        kind: RequestKind::ExtraTurn,
                        action: name.map(str::to_owned),
                        target: Target::SelfUnit,
                    }],
                ));
                BattleEvent::ExtraTurnEnd
            } else {
                BattleEvent::TurnEnd
            };
            s.mechanics.register_trigger(Trigger::new(
                ACTOR,
                end,
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 7.,
                }],
            ));
            let r = simulate(&s, 42).unwrap();
            close(r.penalty_av, 50.);
            if unit_first {
                assert_eq!(r.termination, Termination::EnemiesDefeated);
                assert_eq!(r.actions, 2);
                assert_eq!(r.ally_skill_points, 0);
                close(state(&r, FIRST).hp, 0.);
            } else {
                assert_eq!(r.termination, Termination::AvBudgetExhausted);
                assert_eq!(r.actions, 1);
                assert_eq!(r.ally_skill_points, 1);
                close(state(&r, FIRST).hp, 1000.);
                // 保留副本回能，随后结清回合结束事件。
                close(state(&r, ACTOR).energy, 17.);
            }
        }
    }
}

#[test]
fn a_copy_can_continue_the_turn_after_it_disables_the_original_skill() {
    for request in [None, Some(None), Some(Some("setup"))] {
        for (resume, limit, expected) in [(false, 3, 1), (true, 1, 1), (true, 3, 2)] {
            let mut s = scenario(vec![unit(ACTOR, 100.)], vec![vec![unit(FIRST, 1.)]]);
            s.max_av = if request.is_some() { 50. } else { 110. };
            s.max_actions = limit;
            s.ally_skill_points.initial = 1;
            let stance = crate::common::war_buff(&mut s, "stance", &[]);
            let mut mark = crate::common::war_buff(&mut s, "focus", &[]);
            if let Effect::AddModifier { target, .. } = &mut mark {
                *target = Target::AbilityTarget;
            }
            let mut setup = action("setup", vec![mark, stance]);
            setup.kind = ActionKind::Skill;
            setup.sp_cost = 1;
            if resume {
                setup.effects.push(Effect::ContinueTurn);
            }
            let mut hit = action("finish", vec![damage(10., Target::AbilityTarget)]);
            hit.energy_gain = 30.;
            s.allies[0].actions = vec![setup, hit];
            let mut profile = BattleProfile::new(1, None, battle_core::elements::Element::Physical);
            profile
                .audiences
                .insert("setup".into(), SkillAudience::Opponent);
            s.mechanics.battle_profiles.insert(ACTOR, profile);
            s.mechanics.action_modifier_requirements.insert(
                ACTOR,
                [
                    ("setup".into(), ("stance".into(), false)),
                    ("finish".into(), ("stance".into(), true)),
                ]
                .into(),
            );
            s.mechanics.register_trigger(Trigger {
                action: Some("setup".into()),
                uses: 1,
                ..Trigger::new(
                    ACTOR,
                    BattleEvent::BeforeActionCopy,
                    vec![Effect::CopyAction],
                )
            });
            if let Some(name) = request {
                s.mechanics.register_trigger(Trigger::new(
                    ACTOR,
                    BattleEvent::BattleStart,
                    vec![Effect::Request {
                        kind: RequestKind::ExtraTurn,
                        action: name.map(str::to_owned),
                        target: Target::SelfUnit,
                    }],
                ));
            }
            let r = simulate(&s, 42).unwrap();
            assert_eq!(
                r.actions, expected,
                "{request:?}, resume={resume}, limit={limit}"
            );
            assert_eq!(r.ally_skill_points, 1);
            assert!(state(&r, ACTOR).modifiers.iter().any(|m| m.id == "stance"));
            close(
                state(&r, ACTOR).energy,
                if expected == 2 { 30. } else { 0. },
            );
            close(
                state(&r, FIRST).hp,
                if expected == 2 { 990. } else { 1000. },
            );
        }
    }
}

#[test]
fn payment_sees_the_bound_target_with_or_without_a_copy_observer() {
    for preselected in [true, false] {
        let mut s = scene();
        s.max_av = 10.;
        s.allies[0].actions[0].kind = ActionKind::Basic;
        let token = crate::common::war_buff(&mut s, "token", &[]);
        s.mechanics
            .skill_point_substitutes
            .insert(ACTOR, "token".into());
        let turn = Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: preselected.then(|| "strike".into()),
            target: Target::SelfUnit,
        };
        let gain = Effect::Energy {
            target: Target::AbilityTarget,
            amount: 7.,
        };
        s.mechanics.triggers = vec![
            Trigger::new(ACTOR, BattleEvent::BattleStart, vec![token, turn]),
            Trigger::new(ACTOR, BattleEvent::ModifierRemoved, vec![gain]),
        ];
        let run = |s: &Scenario| {
            let r = simulate(s, 42).unwrap();
            (r.actions, state(&r, FIRST).hp, state(&r, FIRST).energy)
        };
        assert_eq!(run(&s), (1, 950., 7.));
        s.mechanics.triggers.push(Trigger {
            subject: Some(SECOND.into()),
            ..Trigger::new(
                ACTOR,
                BattleEvent::BeforeActionCopy,
                vec![Effect::CopyAction],
            )
        });
        assert_eq!(run(&s), (1, 950., 7.));
    }
}
