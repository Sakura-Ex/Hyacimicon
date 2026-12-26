//! 助战的实付资源在登记者和选招者之间只结算一次。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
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
