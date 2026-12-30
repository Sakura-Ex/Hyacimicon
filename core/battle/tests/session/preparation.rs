//! 同一回合的准备输入先结算费用和效果，最后施放的动作占用行动额度。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

const USER: UnitId = UnitId(0);
const TARGET: UnitId = UnitId(1);

fn gain(amount: f64) -> Effect {
    Effect::Energy {
        target: Target::SelfUnit,
        amount,
    }
}

fn setup() -> Scenario {
    let mut s = scenario(vec![unit(USER, 100.)], vec![vec![unit(TARGET, 1.)]]);
    s.max_av = 105.;
    s.max_actions = 1;
    s.ally_skill_points.initial = 2;
    s.allies[0].actions = vec![
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action(
                "setup",
                vec![
                    Effect::PrepareSkill {
                        max_uses_per_turn: 2,
                        count_free_sp: true,
                    },
                    gain(1.),
                ],
            )
        },
        action("finish", vec![gain(10.)]),
    ];
    // 最后的普攻各触发一次 ActionStart 和 BeforeSkillUse。准备输入触发扣费及其自身的回能。
    for (event, value) in [
        (BattleEvent::ActionStart, 20.),
        (BattleEvent::BeforeSkillUse, 4.),
        (BattleEvent::SkillPointsSpent, 2.),
    ] {
        s.mechanics
            .register_trigger(Trigger::new(USER, event, vec![gain(value)]));
    }
    s
}

fn stepped(s: &Scenario, choices: &[usize], point: DecisionPoint) -> BattleResult {
    let mut b = BattleSession::new(s, 42).unwrap();
    let mut selected = choices.iter();
    while let BattleStep::Decision(d) = b.advance().unwrap() {
        let id = d.id;
        let op = if d.point == DecisionPoint::Insert {
            None
        } else {
            assert_eq!(d.point, point);
            let slot = *selected.next().expect("unexpected choice");
            Some(d.legal.iter().find(|op| op.action == slot).unwrap().clone())
        };
        b.submit(id, op).unwrap();
    }
    assert!(selected.next().is_none());
    b.into_result().unwrap()
}

#[test]
fn a_preparation_loses_its_unstarted_script_and_reselection_on_revival_during_payment() {
    let mut s = setup();
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.mechanics.triggers.clear();
    s.mechanics.register_trigger(Trigger::new(
        USER,
        BattleEvent::SkillPointsSpent,
        vec![Effect::ConsumeHp {
            target: Target::SelfUnit,
            cost: HpCost::Max { ratio: 1. },
            minimum_hp: 0.,
        }],
    ));
    let result = stepped(&s, &[0], DecisionPoint::NormalTurn);
    assert_eq!(result.ally_skill_points, 1);
    assert_eq!(result.actions, 0);
    close(state(&result, USER).hp, 500.);
    close(state(&result, USER).energy, 0.);
}

#[test]
fn two_inputs_and_a_basic_take_one_action_and_two_points() {
    for extra in [false, true] {
        let mut s = setup();
        let point = if extra {
            s.mechanics.register_trigger(Trigger::new(
                USER,
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: None,
                    target: Target::SelfUnit,
                }],
            ));
            DecisionPoint::ExtraTurn
        } else {
            DecisionPoint::NormalTurn
        };
        for r in [stepped(&s, &[0, 0, 1], point), simulate(&s, 42).unwrap()] {
            assert_eq!((r.actions, r.ally_skill_points), (1, 0));
            close(state(&r, USER).energy, 40.);
            close(r.elapsed_av, if extra { 0. } else { 100. });
        }
    }
}

#[test]
fn an_input_can_bind_enemies_without_opening_the_copy_window() {
    let mut s = setup();
    s.mechanics.register_trigger(Trigger::new(
        USER,
        BattleEvent::BeforeActionCopy,
        vec![Effect::CopyAction],
    ));
    s.allies[0].actions[0]
        .effects
        .push(damage(7., Target::AbilityTarget));
    let r = stepped(&s, &[0, 1], DecisionPoint::NormalTurn);
    close(state(&r, TARGET).hp, 993.);
    close(state(&r, USER).energy, 37.);
    assert_eq!((r.actions, r.ally_skill_points), (1, 1));
}

#[test]
fn the_declared_free_payment_policy_only_changes_the_spent_event() {
    for count_free_sp in [true, false] {
        let mut s = setup();
        s.ally_skill_points.initial = 0;
        s.allies[0].actions[0].effects[0] = Effect::PrepareSkill {
            max_uses_per_turn: 2,
            count_free_sp,
        };
        let _ = damage_mark(&mut s, "coupon", 0.);
        s.mechanics
            .free_skill_modifiers
            .insert(USER, "coupon".into());
        s.mechanics.register_trigger(Trigger::new(
            USER,
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "coupon".into(),
                target: Target::SelfUnit,
                stacks: Expression::Constant { value: 1. },
            }],
        ));
        let r = stepped(&s, &[0, 1], DecisionPoint::NormalTurn);
        assert_eq!((r.actions, r.ally_skill_points), (1, 0));
        close(
            state(&r, USER).energy,
            if count_free_sp { 37. } else { 35. },
        );
    }
}

#[test]
fn controls_are_rejected_outside_a_direct_turn_choice() {
    for case in 0..6 {
        let mut s = setup();
        let setup = &mut s.allies[0].actions[0];
        match case {
            0 => setup.kind = ActionKind::Basic,
            1 => setup.effects.swap(0, 1),
            2 => setup.effects.push(Effect::ContinueTurn),
            3 => setup.energy_gain = 10.,
            4 => {
                setup.effects[0] = Effect::PrepareSkill {
                    max_uses_per_turn: 0,
                    count_free_sp: false,
                }
            }
            _ => setup.effects.push(Effect::PrepareSkill {
                max_uses_per_turn: 2,
                count_free_sp: false,
            }),
        }
        let Err(error) = BattleSession::new(&s, 42) else {
            panic!("invalid preparation accepted in case {case}")
        };
        let reason = if case == 1 {
            "misplaced skill preparation"
        } else {
            "invalid skill preparation"
        };
        assert!(
            error.contains(reason) && error.contains("setup"),
            "case {case}: {error}"
        );
    }
    for kind in [RequestKind::ExtraTurn, RequestKind::ExtraSkill] {
        let mut s = setup();
        s.mechanics.register_trigger(Trigger::new(
            USER,
            BattleEvent::BattleStart,
            vec![Effect::Request {
                kind,
                action: Some("setup".into()),
                target: Target::SelfUnit,
            }],
        ));
        let reason = if kind == RequestKind::ExtraTurn {
            "a selection control cannot be a requested action"
        } else {
            "extra_skill requires the caster's own basic attack or skill"
        };
        assert_eq!(simulate(&s, 42).unwrap_err(), reason);
    }
}

#[test]
fn auto_prepares_only_a_bounded_number_of_times_even_with_no_net_cost() {
    for free in [true, false] {
        let mut s = setup();
        if free {
            s.allies[0].actions[0].sp_cost = 0;
        } else {
            s.allies[0].actions[0].effects.push(Effect::SkillPoints {
                amount: Expression::Constant { value: 1. },
            });
        }
        let r = simulate(&s, 42).unwrap();
        assert_eq!((r.actions, r.ally_skill_points), (1, 2));
        close(state(&r, USER).energy, if free { 36. } else { 40. });
    }
}

#[test]
fn input_binds_the_selected_enemy_through_a_repeated_or_conditional_effect() {
    for branch in [false, true] {
        let mut s = setup();
        s.waves[0].push(unit(UnitId(2), 1.));
        let hit = damage(7., Target::AbilityTarget);
        let grouped = if branch {
            Effect::Conditional {
                condition: Condition::HasSelectableEnemy,
                then_effects: vec![hit],
                else_effects: vec![],
            }
        } else {
            Effect::Repeat {
                count: Expression::Constant { value: 1. },
                effects: vec![hit],
            }
        };
        s.allies[0].actions[0].effects.push(grouped);
        let mut b = BattleSession::new(&s, 42).unwrap();
        let mut selected = false;
        while let BattleStep::Decision(d) = b.advance().unwrap() {
            let id = d.id;
            if d.point == DecisionPoint::Insert {
                b.submit(id, None).unwrap();
            } else if !selected {
                let op = d.legal.iter().find(|op| op.action == 0).unwrap().clone();
                b.submit_targeted(id, op, UnitId(2)).unwrap();
                selected = true;
            } else {
                let op = d.legal.iter().find(|op| op.action == 1).unwrap().clone();
                b.submit(id, Some(op)).unwrap();
            }
        }
        let r = b.into_result().unwrap();
        assert!(selected);
        assert_eq!((r.actions, r.ally_skill_points), (1, 1));
        close(state(&r, TARGET).hp, 1000.);
        close(state(&r, UnitId(2)).hp, 993.);
    }
}

fn check_ally_requirement(preparing: bool, bind_ally: bool, other: bool, teammate: bool) {
    let mut s = setup();
    s.mechanics.triggers.clear();
    s.ally_skill_points.initial = 1;
    let skill = &mut s.allies[0].actions[0];
    skill.effects.truncate(usize::from(preparing));
    skill.effects.push(Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![gain(7.)],
        else_effects: vec![],
    });
    if bind_ally {
        s.mechanics
            .ally_target_actions
            .insert(USER, ["setup".into()].into());
    }
    let rule = AllyActionRule {
        other_character: other,
        front_only: !other,
        ..Default::default()
    };
    s.mechanics
        .ally_action_rules
        .insert(USER, [("setup".into(), rule)].into());
    s.mechanics.ally_positions = vec![BattlePosition::Line {
        row: BattleRow::Back,
        slot: 0,
    }];
    if teammate {
        s.allies.push(unit(UnitId(1), 1.));
        s.mechanics.ally_positions.push(BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        });
        number_enemies(&mut s);
    }

    let mut menus = vec![];
    let manual = BattleSession::new(&s, 42)
        .unwrap()
        .run_with_choices(&mut || false, &mut |point, legal| {
            if point == DecisionPoint::Insert {
                return None;
            }
            assert_eq!(point, DecisionPoint::NormalTurn);
            menus.push(legal.iter().map(|op| op.action).collect::<Vec<_>>());
            legal.first().cloned()
        })
        .unwrap();
    let expected = match (teammate, preparing) {
        (false, _) => vec![vec![1]],
        (true, false) => vec![vec![0, 1]],
        (true, true) => vec![vec![0, 1], vec![1]],
    };
    assert_eq!(
        menus, expected,
        "preparing={preparing}, bind_ally={bind_ally}, other={other}, teammate={teammate}"
    );
    for result in [manual, simulate(&s, 42).unwrap()] {
        assert_eq!(result.ally_skill_points, u8::from(!teammate));
        let expected_energy = if !teammate {
            10.
        } else if preparing {
            17.
        } else {
            7.
        };
        assert_eq!(state(&result, USER).energy, expected_energy);
    }
}

#[test]
fn explicit_friendly_choices_filter_teammates_and_front_positions_before_casting() {
    for preparing in [false, true] {
        for other in [true, false] {
            for teammate in [false, true] {
                check_ally_requirement(preparing, true, other, teammate);
            }
        }
    }
}

#[test]
fn ally_requirements_apply_even_when_the_action_has_no_primary_target() {
    for preparing in [false, true] {
        for other in [true, false] {
            for teammate in [false, true] {
                check_ally_requirement(preparing, false, other, teammate);
            }
        }
    }
}

#[test]
fn preparation_rechecks_the_required_teammate_separately_from_enemy_selection() {
    let mut s = setup();
    s.mechanics.triggers.clear();
    s.allies.push(unit(UnitId(1), 1.));
    s.waves[0].push(unit(UnitId(3), 1.));
    number_enemies(&mut s);
    s.mechanics.ally_action_rules.insert(
        USER,
        [(
            "setup".into(),
            AllyActionRule {
                other_character: true,
                ..Default::default()
            },
        )]
        .into(),
    );
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::SkillPointsSpent,
        vec![hide],
    ));
    s.allies[0].actions[0]
        .effects
        .push(damage(7., Target::AbilityTarget));

    let mut b = BattleSession::new(&s, 42).unwrap();
    let mut prepared = false;
    while let BattleStep::Decision(d) = b.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert {
            b.submit(id, None).unwrap();
            continue;
        }
        assert_eq!(d.point, DecisionPoint::NormalTurn);
        let op = d.legal[0].clone();
        if prepared {
            assert_eq!(d.legal.len(), 1);
            assert_eq!(op.action, 1);
            b.submit(id, Some(op)).unwrap();
        } else {
            assert_eq!(op.action, 0);
            assert_eq!(
                b.legal_primary_targets(id, &op).unwrap(),
                [UnitId(2), UnitId(3)]
            );
            b.submit_targeted(id, op, UnitId(3)).unwrap();
            prepared = true;
        }
    }
    let hp = |r: BattleResult| {
        assert_eq!((r.actions, r.ally_skill_points), (1, 1));
        [UnitId(2), UnitId(3)].map(|i| state(&r, i).hp)
    };
    assert_eq!(hp(b.into_result().unwrap()), [1000., 993.]);
    assert_eq!(hp(simulate(&s, 42).unwrap()), [993., 1000.]);
}

#[test]
fn a_preparation_needs_a_selectable_friendly_center_even_in_a_branch() {
    for pattern in [TargetPattern::Single, TargetPattern::Blast] {
        let mut s = setup();
        s.allies[0].actions[0].effects.push(Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: vec![area_energy(pattern, TargetSide::Friendly, 7.)],
            else_effects: vec![],
        });
        let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
        s.mechanics
            .register_trigger(Trigger::new(USER, BattleEvent::BattleStart, vec![hide]));
        let mut b = BattleSession::new(&s, 42).unwrap();
        while let BattleStep::Decision(d) = b.advance().unwrap() {
            let id = d.id;
            let choice = if d.point == DecisionPoint::NormalTurn {
                assert_eq!(d.legal.len(), 1);
                assert_eq!(d.legal[0].action, 1);
                Some(d.legal[0].clone())
            } else {
                assert_eq!(d.point, DecisionPoint::Insert);
                None
            };
            b.submit(id, choice).unwrap();
        }
        for result in [b.into_result().unwrap(), simulate(&s, 42).unwrap()] {
            assert_eq!(result.ally_skill_points, 2);
            assert_eq!(result.actions, 1);
        }
    }
}

#[test]
fn preparation_keeps_the_submitted_target_and_filters_its_nested_reselection() {
    let second = UnitId(2);
    let mut s = setup();
    s.waves[0][0].initial_hp = 500.;
    s.waves[0].push(unit(second, 1.));
    let hide = restrict_turn(
        &mut s,
        "hide",
        Permission::PrimaryTarget,
        Target::SelfUnit,
        None,
    );
    s.mechanics
        .register_trigger(Trigger::new(TARGET, BattleEvent::BattleStart, vec![hide]));
    let pick = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let energy = |target, amount| Effect::Energy { target, amount };
    s.mechanics.register_trigger(Trigger::new(
        USER,
        pick.on_end(),
        vec![pick.clone(), energy(Target::AbilityTarget, 4.)],
    ));
    s.allies[0].actions[0].effects.extend([
        energy(Target::AbilityTarget, 1.),
        Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: vec![
                Effect::WithScoredEnemy {
                    key: "score".into(),
                    manual: true,
                    effects: vec![energy(Target::ContextTarget, 2.)],
                },
                pick,
                damage(7., Target::AbilityTarget),
            ],
            else_effects: vec![],
        },
    ]);
    let mut b = BattleSession::new(&s, 42).unwrap();
    let mut slots = [0, 1].into_iter();
    while let BattleStep::Decision(d) = b.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert {
            b.submit(id, None).unwrap();
            continue;
        }
        assert_eq!(d.point, DecisionPoint::NormalTurn);
        let slot = slots.next().unwrap();
        let op = d.legal.iter().find(|op| op.action == slot).unwrap().clone();
        if slot == 0 {
            assert_eq!(b.legal_primary_targets(id, &op).unwrap(), [second]);
            b.submit_targeted(id, op, second).unwrap();
        } else {
            b.submit(id, Some(op)).unwrap();
        }
    }
    for result in [
        b.into_result().unwrap(),
        stepped(&s, &[0, 1], DecisionPoint::NormalTurn),
    ] {
        // 准备输入和条件分支仍是主动操作，只有选人的结束响应能选到隐身者。
        close(state(&result, TARGET).energy, 4.);
        close(state(&result, second).energy, 3.);
        close(state(&result, second).hp, 993.);
    }
}

#[test]
fn a_stored_turn_updates_speed_as_soon_as_the_modifier_lands() {
    use battle_core::modifiers::{ModifierDefinition, Property, PropertyChange, StackMode};
    for save in [false, true] {
        let mut s = setup();
        s.allies[0].actions = vec![idle()];
        s.max_av = 75.;
        s.mechanics.base_speed.insert(USER, 100.);
        s.mechanics.triggers.clear();
        s.mechanics.modifier_definitions.insert(
            "saved".into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 2,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::SpeedAddedRatio,
                    value: Expression::Constant { value: 1. },
                }],
            },
        );
        let hide = restrict_turn(
            &mut s,
            "hidden",
            Permission::Target,
            Target::AllEnemies,
            None,
        );
        let reward = if save {
            Effect::RequestExtraTurnOrSave {
                priority: InsertActionPriority::Normal,
                modifier: "saved".into(),
            }
        } else {
            Effect::AddModifier {
                id: "saved".into(),
                target: Target::SelfUnit,
                stacks: Expression::Constant { value: 1. },
            }
        };
        s.mechanics.register_trigger(Trigger::new(
            USER,
            BattleEvent::BattleStart,
            vec![hide, reward],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, USER).speed, 200.);
        assert_eq!(r.actions, 1);
        close(r.elapsed_av, 50.);
    }
}

#[test]
fn the_input_budget_is_shared_with_manual_choices_and_resets_each_turn() {
    let mut s = setup();
    s.allies[0].actions[0].sp_cost = 0;
    s.max_actions = 2;
    s.max_av = 205.;
    for r in [
        stepped(&s, &[0, 0, 1, 0, 0, 1], DecisionPoint::NormalTurn),
        simulate(&s, 42).unwrap(),
    ] {
        close(state(&r, USER).energy, 72.);
        assert_eq!(r.actions, 2);
        close(r.elapsed_av, 200.);
    }
}

#[test]
fn free_input_notifies_the_nominal_cost_without_crediting_turn_spending() {
    for free in [false, true] {
        let mut s = setup();
        if free {
            let _ = damage_mark(&mut s, "coupon", 0.);
            s.mechanics
                .free_skill_modifiers
                .insert(USER, "coupon".into());
            s.mechanics.register_trigger(Trigger::new(
                USER,
                BattleEvent::BattleStart,
                vec![Effect::AddModifier {
                    id: "coupon".into(),
                    target: Target::SelfUnit,
                    stacks: Expression::Constant { value: 1. },
                }],
            ));
        }
        s.mechanics.register_trigger(Trigger::new(
            USER,
            BattleEvent::SkillPointsSpent,
            vec![Effect::Conditional {
                condition: Condition::TurnRosterSpentAtLeast { amount: 1 },
                then_effects: vec![gain(5.)],
                else_effects: vec![],
            }],
        ));
        let r = stepped(&s, &[0, 1], DecisionPoint::NormalTurn);
        assert_eq!(r.ally_skill_points, if free { 2 } else { 1 });
        close(state(&r, USER).energy, if free { 37. } else { 42. });
    }
}

#[test]
fn interrupting_extra_turn_has_its_own_budget_and_restores_the_outer_budget() {
    let mut s = setup();
    s.ally_skill_points.initial = 4;
    s.max_actions = 2;
    s.mechanics.uninterruptible_extra_turns.insert(USER);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            USER,
            BattleEvent::SkillPointsSpent,
            vec![Effect::RequestExtraTurn {
                priority: InsertActionPriority::Normal,
            }],
        )
    });
    let mut b = BattleSession::new(&s, 42).unwrap();
    use DecisionPoint::{ExtraTurn, Insert, NormalTurn};
    let mut inputs = [
        (NormalTurn, 0),
        (ExtraTurn, 0),
        (ExtraTurn, 0),
        (ExtraTurn, 1),
        (NormalTurn, 0),
        (NormalTurn, 1),
    ]
    .into_iter();
    while let BattleStep::Decision(d) = b.advance().unwrap() {
        let id = d.id;
        let operation = if d.point == Insert {
            None
        } else {
            let (point, slot) = inputs.next().expect("unexpected choice");
            assert_eq!(d.point, point);
            assert_eq!(d.legal.iter().any(|op| op.action == 0), slot == 0);
            Some(d.legal.iter().find(|op| op.action == slot).unwrap().clone())
        };
        b.submit(id, operation).unwrap();
    }
    assert!(inputs.next().is_none());
    for result in [b.into_result().unwrap(), simulate(&s, 42).unwrap()] {
        assert_eq!((result.actions, result.ally_skill_points), (2, 0));
        close(state(&result, USER).energy, 80.);
    }
}
