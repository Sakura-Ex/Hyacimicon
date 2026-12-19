use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::{Expression, TargetContextField as Field},
    model::*,
};

fn field(field: Field) -> Expression {
    Expression::TargetContext { field }
}

fn strike() -> Effect {
    Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: field(Field::RepeatFactor),
        flat: field(Field::PreviousHits),
        hits: 1,
        can_crit: false,
        target: Target::ContextTarget,
    }
}

fn scene(hits: u8, effects: Vec<Effect>, enemies: Vec<Unit>) -> Scenario {
    let mut hero = unit("hero", 100.);
    hero.actions = vec![action(
        "strike",
        vec![Effect::Bounce {
            hits,
            repeat_factor: 0.5,
            effects,
        }],
    )];
    let mut s = scenario(vec![hero], vec![enemies]);
    s.max_actions = 1;
    s
}

#[test]
fn reselects_after_lethal_hit_and_counts_repeats_per_instance() {
    let mut first = unit("first", 1.);
    first.initial_hp = 9.;
    let s = scene(4, vec![strike()], vec![unit("other", 1.), first]);
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "first").alive);
    // 另外三段分别造成 10、5 + 1、2.5 + 2。
    close(state(&r, "other").hp, 979.5);
}

#[test]
fn no_remaining_candidates_stops_before_another_segment() {
    let mut last = unit("last", 1.);
    last.initial_hp = 11.;
    let s = scene(
        8,
        vec![
            strike(),
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
        ],
        vec![last],
    );
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "last").alive);
    close(state(&r, "hero").energy, 2.);
}

#[test]
fn rejects_invalid_counts_and_decay() {
    for (hits, factor) in [(0, 1.), (1, -0.1), (2, 1.1), (2, f64::NAN)] {
        let mut s = scene(hits, vec![strike()], vec![unit("last", 1.)]);
        let Effect::Bounce { repeat_factor, .. } = &mut s.allies[0].actions[0].effects[0] else {
            unreachable!()
        };
        *repeat_factor = factor;
        assert!(simulate(&s, 42).unwrap_err().contains("bounce"));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn manual_first_target_then_one_recorded_draw_per_remaining_segment() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let mut s = scene(
        5,
        vec![
            strike(),
            Effect::DynamicToughness {
                amount: field(Field::BounceIndex),
                target: Target::ContextTarget,
            },
        ],
        vec![unit("left", 1.), unit("right", 1.)],
    );
    s.waves[0][0].initial_hp = 500.;
    for u in &mut s.waves[0] {
        u.stats.toughness_broken = false;
        s.mechanics.toughness.insert(u.id.clone(), 40.);
        s.mechanics.max_toughness.insert(u.id.clone(), 40.);
    }
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let draws = ["left", "right", "left", "right"].map(|target| {
        json!({
            "step":1, "actor":"hero", "action":"strike",
            "result":{"kind":"uniform_enemy", "target":target}
        })
    });
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1,
        "steps":[
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"normal_turn","choice":{"kind":"action","actor":"hero","action":"strike","target":"right"}}
        ],
        "random_outcomes": draws
    })).unwrap();
    let report = replay(&file, 42, &script).unwrap();
    let r = report.battle_result();
    // right 承受第 1、3、5 段，left 承受第 2、4 段，未破韧伤害乘 0.9。
    close(state(r, "right").toughness, 31.);
    close(state(r, "left").toughness, 34.);
    close(state(r, "right").hp, 981.55);
    close(state(r, "left").hp, 485.6);
}
