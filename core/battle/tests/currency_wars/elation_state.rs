use super::{
    elation_build, elation_scene, elation_team, next_decision, observed, play, play_steps,
};
use crate::common::*;
use battle_core::{engine::BattleSession, expression::Expression as E, model::*};
use ActionKind::{Basic, Skill};
use BattleRow::Front;

const SCORE: &str = "silver_wolf_999/score";
const HEAT: &str = "aventurine_sp/heat";

fn pair() -> Scenario {
    let mut s = elation_scene(
        vec![(unit("wave", 150.), Front), (unit("wolf", 110.), Front)],
        1,
        true,
    );
    s.install_lineup(
        &[elation_build("wolf", 1506), elation_build("wave", 1513)],
        elation_team(1.),
    )
    .unwrap();
    s
}

#[test]
fn slot_zero_is_local_and_forks_keep_their_own_charge_and_heat() {
    let mut s = pair();
    for (id, foreign) in [("wolf", HEAT), ("wave", SCORE)] {
        let vars = s.mechanics.dynamic_values.get_mut(id).unwrap();
        vars.insert(foreign.into(), 77.);
        vars.insert("unrelated".into(), 0.25);
    }
    let mut parent = BattleSession::new(&s, 42).unwrap();
    let before = next_decision(&mut parent);
    let child = parent.fork().unwrap();
    let skill = play_steps(&s, child, &[(0, Skill, None)]);
    let basic = play_steps(&s, parent, &[(0, Basic, Some("f0"))]);
    close(state(&skill, "wave").dynamic_values[HEAT], 4.);
    close(state(&basic, "wave").dynamic_values[HEAT], 0.);
    close(observed(&before, "wave").dynamic_values[HEAT], 0.);
    close(
        state(&skill, "wolf").dynamic_values[SCORE] - state(&basic, "wolf").dynamic_values[SCORE],
        4.,
    );
    for r in [&skill, &basic] {
        close(
            state(r, "wolf").ultimate_resource.unwrap(),
            state(r, "wolf").dynamic_values[SCORE],
        );
        close(state(r, "wolf").dynamic_values[HEAT], 77.);
        close(state(r, "wave").dynamic_values[SCORE], 77.);
        for id in ["wolf", "wave"] {
            close(state(r, id).dynamic_values["unrelated"], 0.25);
        }
    }
}

#[test]
fn writes_and_both_expression_forms_see_the_same_local_or_foreign_value() {
    let mut s = pair();
    let mut effects = Vec::new();
    for (key, value) in [
        (HEAT, 3.5),
        (SCORE, 410.),
        ("silver_wolf_999/chance", 0.625),
    ] {
        for (suffix, value) in [
            ("", E::Constant { value }),
            ("/direct", E::Variable { key: key.into() }),
            (
                "/target",
                E::TargetVariable {
                    key: key.into(),
                    target: Target::SelfUnit,
                    default: -1.,
                },
            ),
        ] {
            effects.push(Effect::SetDynamicValue {
                key: format!("{key}{suffix}"),
                target: Target::AllAllies,
                value,
            });
        }
    }
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap()
        .effects = effects;
    let r = play(&s, &[(0, Skill, None)]);
    for (id, score) in [("wave", 410.), ("wolf", 300.)] {
        let vars = &state(&r, id).dynamic_values;
        for suffix in ["/direct", "/target"] {
            close(vars[&format!("{HEAT}{suffix}")], 3.5);
            close(vars[&format!("{SCORE}{suffix}")], score);
            close(vars[&format!("silver_wolf_999/chance{suffix}")], 0.625);
        }
    }
    close(state(&r, "wave").dynamic_values[HEAT], 7.5);
}

#[test]
fn every_legacy_heat_counter_must_be_present_at_binding() {
    let s = pair();
    for field in ["heat", "pending", "casts", "ready", "spent", "old_dream"] {
        let mut broken = s.clone();
        let key = format!("aventurine_sp/{field}");
        assert!(broken
            .mechanics
            .dynamic_values
            .get_mut("wave")
            .unwrap()
            .remove(&key)
            .is_some());
        let Err(reason) = BattleSession::new(&broken, 42) else {
            panic!("accepted missing {key}")
        };
        assert!(reason.contains(&key), "{reason}");
    }
}

#[test]
fn reused_observations_track_both_the_bound_and_named_values() {
    let mut s = pair();
    s.max_actions = 3;
    let skill = s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap();
    skill.effects.push(Effect::SetDynamicValue {
        key: "marker".into(),
        target: Target::AllAllies,
        value: E::Constant { value: 1.25 },
    });
    let mut session = BattleSession::new(&s, 42).unwrap();
    let before = next_decision(&mut session);
    let skill = before
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].kind == Skill)
        .unwrap()
        .clone();
    session.submit(before.id, Some(skill)).unwrap();
    let after = next_decision(&mut session);
    for owner in ["wolf", "wave"] {
        assert!(!observed(&before, owner)
            .dynamic_values
            .contains_key("marker"));
        close(observed(&after, owner).dynamic_values["marker"], 1.25);
    }
    close(observed(&after, "wave").dynamic_values[HEAT], 4.);
    let wolf = observed(&after, "wolf");
    close(wolf.dynamic_values[SCORE], wolf.ultimate_resource.unwrap());
    let fork = session.fork().unwrap();
    let result = play_steps(&s, fork, &[(1, Basic, Some("f0")), (0, Basic, Some("f0"))]);
    close(state(&result, "wave").dynamic_values[HEAT], 5.);
    close(state(&result, "wave").dynamic_values["marker"], 1.25);
    close(
        observed(&next_decision(&mut session), "wave").dynamic_values[HEAT],
        4.,
    );
}
