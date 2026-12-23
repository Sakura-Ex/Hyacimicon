//! 助战的实付资源在登记者和选招者之间只结算一次。
use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

fn assist_scene() -> Scenario {
    let mut caster = unit("caster", 1.);
    let mut skill = action("assist", vec![damage(10., Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    caster.actions.push(skill);
    let mut s = scenario(
        vec![unit("user", 100.), caster],
        vec![vec![unit("boss", 1.)]],
    );
    s.max_actions = 1;
    s.ally_skill_points.initial = 1;
    s.mechanics.assist_skills.insert(
        "caster".into(),
        AssistSkill {
            action: "assist".into(),
            charges: "charges".into(),
            flag_turns: "flag".into(),
            self_use: "self".into(),
            partner_index: "partner".into(),
            partners: vec!["user".into()],
            user_energy: 4.,
            ..Default::default()
        },
    );
    s.mechanics
        .dynamic_values
        .insert("caster".into(), [("charges".into(), 1.)].into());
    s.mechanics.triggers.push(Trigger {
        owner: "user".into(),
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
        owner: "caster".into(),
        event: BattleEvent::SkillPointsSpent,
        subject: Some("caster".into()),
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
        close(state(&r, "user").energy, 4.);
        close(state(&r, "caster").energy, 7.);
        close(state(&r, "boss").hp, 990.);
    }
}

#[test]
fn an_assist_allows_manual_retargeting_and_applies_the_reward_once() {
    let mut s = assist_scene();
    s.waves[0].push(unit("other", 1.));
    s.waves[0][0].initial_hp = 800.;
    s.allies[1].actions[1].effects.extend([
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(30., Target::AbilityTarget),
    ]);
    s.mechanics
        .assist_skills
        .get_mut("caster")
        .unwrap()
        .other_effects
        .push(Effect::Energy {
            target: Target::SelfUnit,
            amount: 5.,
        });
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing turn")
        };
        if d.point == battle_core::decision::DecisionPoint::NormalTurn {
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
    assert_eq!(d.point, battle_core::decision::DecisionPoint::SegmentTarget);
    let (id, op) = (d.id, d.legal[0].clone());
    close(d.observation.units[1].energy, 7.);
    let mut other = session.fork().unwrap();
    for (game, target) in [(&mut session, "other"), (&mut other, "boss")] {
        game.submit_targeted(id, op.clone(), target).unwrap();
        let BattleStep::Finished(r) = game.advance().unwrap() else {
            panic!("expected a complete assist")
        };
        assert_eq!((r.ally_skill_points, r.actions), (0, 1));
        close(state(r, "user").energy, 4.);
        close(state(r, "caster").energy, 12.);
        close(
            state(r, "other").hp,
            if target == "other" { 960. } else { 990. },
        );
    }
}
