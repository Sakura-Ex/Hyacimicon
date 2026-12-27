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
        s.allies[0].actions[0].effects[0] = Effect::PrepareSkill { count_free_sp };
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
    for case in 0..5 {
        let mut s = setup();
        let setup = &mut s.allies[0].actions[0];
        match case {
            0 => setup.kind = ActionKind::Basic,
            1 => setup.effects.swap(0, 1),
            2 => setup.effects.push(Effect::ContinueTurn),
            3 => setup.energy_gain = 10.,
            _ => setup.effects.push(Effect::PrepareSkill {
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
