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
