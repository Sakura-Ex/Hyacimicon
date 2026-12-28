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
        assert!(BattleSession::new(&s, 42).is_err(), "case {case}");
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
        assert!(simulate(&s, 42).is_err());
    }
}

#[test]
fn moment_end_observes_post_award_banger_and_reseeded_punchlines() {
    for extra in [false, true] {
        let mut s = setup();
        s.max_av = 54.;
        s.max_actions = 5;
        s.mechanics.triggers.clear();
        s.allies[0].actions.push(Action {
            kind: ActionKind::Elation,
            ..action("punch", vec![Effect::GainPunchlines { amount: 2. }])
        });
        s.mechanics.aha_moment = Some(AhaMoment {
            speed: if extra { 1. } else { 200. },
            base_damage: 1.,
            performers: vec![AhaPerformer {
                owner: USER,
                action: "punch".into(),
                promoted_action: None,
                number: 1,
            }],
            ..Default::default()
        });
        if extra {
            s.mechanics.register_trigger(Trigger::new(
                USER,
                BattleEvent::BattleStart,
                vec![Effect::ExtraMoment { punchlines: 6. }],
            ));
        }
        s.mechanics.register_trigger(Trigger::new(
            USER,
            BattleEvent::AhaMomentEnd,
            vec![
                Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: Expression::Banger,
                },
                Effect::DynamicEnergy {
                    target: Target::SelfUnit,
                    amount: Expression::Punchlines,
                },
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1);
        close(state(&r, USER).energy, if extra { 30. } else { 24. });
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
