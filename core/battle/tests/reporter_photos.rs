#![cfg(feature = "diagnostics")]
//! Reporter target marks through public battle and strict replay entry points.

mod common;

use battle_core::{
    diagnostics::{
        replay::{replay, ReplayScript},
        simulate, Event, ScenarioFile,
    },
    elements::{DamageElement, Element, ElementProfile},
    engine::BattleSession,
    expression::Expression,
    model::*,
};
use common::{action, close, damage, scenario, state, unit};
use serde_json::{json, Value};

const REPORTER: &str = "reporter";
const PHOTO: &str = "photo";
const STARS: &str = "starskiff";

fn trigger(owner: &str, event: BattleEvent, subject: Option<&str>, effect: Effect) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![effect],
    }
}

fn photo_case(allies: Vec<Unit>, speed: f64, hp: f64) -> Scenario {
    let mut reporter = unit(REPORTER, speed);
    reporter.initial_hp = hp;
    reporter.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action(PHOTO, vec![damage(120.0, Target::AbilityTarget)])
    });
    let mut input = scenario(allies, vec![vec![reporter]]);
    input
        .mechanics
        .reporter_photos
        .insert(REPORTER.into(), PHOTO.into());
    input.max_av = 110.0;
    input
}

fn elemental(amount: f64, element: Element, attack_type: AttackType, target: Target) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0.0 },
        flat: Expression::Constant { value: amount },
        element: DamageElement::Fixed { element },
        attack_type,
        can_crit: false,
        target,
    }
}

fn set_profile(input: &mut Scenario, id: &str, element: Element) {
    let profile = input
        .mechanics
        .element_profiles
        .entry(id.into())
        .or_insert_with(|| ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        });
    profile.resistance.insert(element, 0.0);
    profile.damage_bonus.insert(element, 0.0);
}

fn set_old_mark(input: &mut Scenario, actor: &str, amount: f64) {
    input.mechanics.triggers.push(trigger(
        actor,
        BattleEvent::BattleStart,
        None,
        damage(amount, Target::AllEnemies),
    ));
}

fn event_targets<'a>(result: &'a BattleResult, kind: &str) -> Vec<&'a str> {
    result
        .events
        .iter()
        .filter(|event| event.kind == kind && event.actor == REPORTER)
        .map(|event| event.target.as_deref().expect("reporter event target"))
        .collect()
}

fn photo_hits(result: &BattleResult) -> Vec<&Event> {
    result
        .events
        .iter()
        .filter(|event| {
            event.kind == "damage"
                && event.actor == REPORTER
                && event.action.as_deref() == Some(PHOTO)
        })
        .collect()
}

fn replay_once(input: &Scenario, outcomes: &[Value], seed: u64) -> Result<Value, String> {
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1,
        "steps":[{"point":"insert", "choice":{"kind":"skip"}}],
        "random_outcomes":outcomes
    }))
    .unwrap();
    let file = ScenarioFile::from_slice(&serde_json::to_vec(input).unwrap())?;
    Ok(serde_json::to_value(replay(&file, seed, &script)?).unwrap())
}

fn report_targets<'a>(report: &'a Value, kind: &str) -> Vec<&'a str> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == kind && event["actor"] == REPORTER)
        .map(|event| event["target"].as_str().expect("reporter event target"))
        .collect()
}

fn draw(kind: &str, action: &str, target: &str) -> Value {
    json!({"step":0, "actor":REPORTER, "action":action,
           "result":{"kind":kind,"target":target}})
}

fn starskiff_case(hp: f64, prior_hit: f64, fire: f64, trait_level: u8) -> Scenario {
    let mut input = photo_case(vec![unit("alice", 1.0), unit("bob", 1.0)], 1.0, hp);
    set_old_mark(&mut input, "alice", prior_hit);
    input.mechanics.starskiff = Some(Starskiff {
        id: STARS.into(),
        stats: unit("source", 100.0).stats,
        members: vec!["alice".into()],
        fire_base_damage: fire,
        trait_level,
        true_damage_ratio: 0.25,
    });
    set_profile(&mut input, STARS, Element::Fire);
    set_profile(&mut input, REPORTER, Element::Fire);
    input
}

fn pursued_bob(speed: f64) -> Unit {
    let mut bob = unit("bob", speed);
    bob.actions = vec![action(
        "pursued",
        vec![elemental(
            150.0,
            Element::Physical,
            AttackType::Pursued,
            Target::AllEnemies,
        )],
    )];
    bob
}

#[test]
fn neutral_insert_replaces_the_prior_mark_even_on_a_lethal_hit() {
    let input = starskiff_case(120.0, 40.0, 100.0, 1);
    let outcomes = [draw("reporter_mark", "starskiff_attack", "bob")];
    for seed in [7, 42] {
        let report = replay_once(&input, &outcomes, seed).unwrap();
        assert_eq!(report["random_outcomes"], json!(outcomes));
        assert_eq!(
            report_targets(&report, "reporter_killer_mark"),
            ["alice", "bob"]
        );
        assert_eq!(report_targets(&report, "death_rattle_queued"), ["bob"]);
        assert_eq!(report_targets(&report, "death_rattle_start"), ["bob"]);
        assert!(report_targets(&report, "reporter_death_target_fallback").is_empty());
    }
    for (outcomes, expected_error) in [
        (vec![], "missing random outcome"),
        (
            vec![draw("reporter_mark", "starskiff_attack", STARS)],
            "outside the current pool",
        ),
        (
            vec![draw("reporter_death_target", PHOTO, "bob")],
            "mismatch",
        ),
    ] {
        let error = replay_once(&input, &outcomes, 7).unwrap_err();
        assert!(error.contains(expected_error), "{error}");
    }
}

#[test]
fn lethal_starskiff_true_damage_preserves_the_fire_hits_mark() {
    let input = starskiff_case(530.0, 400.0, 50.0, 2);
    let outcomes = [draw("reporter_mark", "starskiff_attack", "bob")];
    let report = replay_once(&input, &outcomes, 7).unwrap();
    let star_hits: Vec<_> = report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == "damage" && event["actor"] == STARS)
        .collect();
    assert_eq!(star_hits.len(), 2);
    assert_eq!(star_hits[0]["attack_type"], "insert");
    assert_eq!(star_hits[0]["amount"], 50.0);
    assert_eq!(star_hits[1]["attack_type"], "true_damage");
    assert_eq!(star_hits[1]["amount"], 100.0);
    assert_eq!(
        report_targets(&report, "reporter_killer_mark"),
        ["alice", "bob"]
    );
    assert_eq!(report_targets(&report, "death_rattle_start"), ["bob"]);
    assert!(report_targets(&report, "reporter_death_target_fallback").is_empty());
}

#[test]
fn strict_replay_draws_follow_hit_order_for_reporters_with_the_same_id() {
    let mut input = starskiff_case(120.0, 40.0, 100.0, 1);
    let second = input.waves[0][0].clone();
    input.waves[0].push(second);
    let outcomes = [
        draw("reporter_mark", "starskiff_attack", "bob"),
        draw("reporter_mark", "starskiff_attack", "alice"),
    ];
    let report = replay_once(&input, &outcomes, 42).unwrap();
    assert_eq!(
        report_targets(&report, "reporter_killer_mark"),
        ["alice", "alice", "bob", "alice"]
    );
    assert_eq!(
        report_targets(&report, "death_rattle_start"),
        ["bob", "alice"]
    );
    assert!(report_targets(&report, "reporter_death_target_fallback").is_empty());
}

#[test]
fn a_single_eligible_avatar_needs_no_recorded_random_outcome() {
    let mut input = starskiff_case(120.0, 40.0, 100.0, 1);
    input.allies.pop();
    let report = replay_once(&input, &[], 7).unwrap();
    assert_eq!(
        report_targets(&report, "reporter_killer_mark"),
        ["alice", "alice"]
    );
    assert_eq!(report_targets(&report, "death_rattle_start"), ["alice"]);
    let outcomes = [draw("reporter_mark", "starskiff_attack", "alice")];
    let error = replay_once(&input, &outcomes, 7).unwrap_err();
    assert!(error.contains("unused random outcome"), "{error}");
}

#[test]
fn lethal_pursued_hit_keeps_another_avatars_mark() {
    let mut input = photo_case(vec![unit("alice", 1.0), pursued_bob(200.0)], 1.0, 120.0);
    set_old_mark(&mut input, "alice", 40.0);
    for id in ["bob", REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(event_targets(&result, "reporter_killer_mark"), ["alice"]);
    assert!(event_targets(&result, "reporter_death_target_fallback").is_empty());
    assert_eq!(event_targets(&result, "death_rattle_start"), ["alice"]);
    close(state(&result, "alice").hp, 880.0);
    close(state(&result, "bob").hp, 1000.0);
}

#[test]
fn a_reporter_dying_during_its_turn_opening_draws_despite_a_valid_mark() {
    let mut input = photo_case(vec![unit("alice", 1.0), unit("bob", 1.0)], 200.0, 120.0);
    set_old_mark(&mut input, "alice", 40.0);
    input.mechanics.triggers.push(trigger(
        "alice",
        BattleEvent::TurnStart,
        Some(REPORTER),
        damage(150.0, Target::AllEnemies),
    ));
    let outcomes = [draw("reporter_death_target", PHOTO, "bob")];
    let report = replay_once(&input, &outcomes, 7).unwrap();
    assert_eq!(
        report_targets(&report, "reporter_death_target_fallback"),
        ["bob"]
    );
    assert_eq!(report_targets(&report, "death_rattle_start"), ["bob"]);
    let events = report["events"].as_array().unwrap();
    let own_start = events
        .iter()
        .find(|event| event["kind"] == "normal_turn_start" && event["actor"] == REPORTER)
        .unwrap();
    let reaction = events
        .iter()
        .find(|event| event["kind"] == "death_rattle_start" && event["actor"] == REPORTER)
        .unwrap();
    assert_eq!(own_start["av"], 50.0);
    assert_eq!(reaction["av"], own_start["av"]);
    assert!(own_start["index"].as_u64().unwrap() < reaction["index"].as_u64().unwrap());
}

#[test]
fn a_dead_mark_is_replaced_by_the_only_living_opponent() {
    let mut alice = unit("alice", 1.0);
    alice.initial_hp = 50.0;
    let mut input = photo_case(vec![alice, pursued_bob(150.0)], 200.0, 120.0);
    input.waves[0][0].actions[0] = action("strike", vec![damage(70.0, Target::EnemyLowestHp)]);
    set_old_mark(&mut input, "alice", 40.0);
    for id in ["bob", REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(event_targets(&result, "reporter_killer_mark"), ["alice"]);
    assert_eq!(
        event_targets(&result, "reporter_death_target_fallback"),
        ["bob"]
    );
    assert_eq!(event_targets(&result, "death_rattle_start"), ["bob"]);
    assert!(!state(&result, "alice").alive);
    close(state(&result, "bob").hp, 880.0);
}

#[test]
fn a_lethal_traditional_summon_hit_marks_its_living_avatar_owner() {
    let mut input = photo_case(vec![unit("alice", 1.0), unit("bob", 1.0)], 1.0, 120.0);
    set_old_mark(&mut input, "bob", 40.0);
    input.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: "alice".into(),
        stats: unit("source", 200.0).stats,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("summon_strike", vec![damage(150.0, Target::AllEnemies)])
        },
    });
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        ["bob", "alice"]
    );
    assert_eq!(event_targets(&result, "death_rattle_start"), ["alice"]);
    assert!(event_targets(&result, "reporter_death_target_fallback").is_empty());
    let lethal = result
        .events
        .iter()
        .find(|event| {
            event.kind == "damage"
                && event.actor == "alice"
                && event.action.as_deref() == Some("summon_strike")
        })
        .unwrap();
    assert_eq!(lethal.target.as_deref(), Some(REPORTER));
    let hits = photo_hits(&result);
    assert_eq!(hits.len(), 1);
    assert!(lethal.index < hits[0].index);
    close(state(&result, "alice").hp, 880.0);
    close(state(&result, "bob").hp, 1000.0);
}

#[test]
fn same_id_reporters_keep_marks_for_their_own_instances() {
    let mut input = photo_case(vec![unit("alice", 1.0), pursued_bob(200.0)], 1.0, 120.0);
    let mut second = input.waves[0][0].clone();
    second.initial_hp = 130.0;
    input.waves[0].push(second);
    set_old_mark(&mut input, "alice", 40.0);
    input.mechanics.triggers.push(trigger(
        "bob",
        BattleEvent::BattleStart,
        None,
        damage(10.0, Target::EnemyLowestHp),
    ));
    for id in ["bob", REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        ["alice", "alice", "bob"]
    );
    assert_eq!(
        event_targets(&result, "death_rattle_start"),
        ["bob", "alice"]
    );
    assert!(event_targets(&result, "reporter_death_target_fallback").is_empty());
    for id in ["alice", "bob"] {
        close(state(&result, id).hp, 880.0);
    }
}

#[test]
fn an_immediate_revival_defers_the_photo_and_preserves_the_mark() {
    let mut alice = unit("alice", 200.0);
    alice.actions = vec![action("strike", vec![damage(150.0, Target::AllEnemies)])];
    let mut input = photo_case(vec![alice, pursued_bob(150.0)], 1.0, 120.0);
    input.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.1,
        av_penalty: 0.0,
    });
    for id in ["bob", REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    let revive = result
        .events
        .iter()
        .find(|event| event.kind == "revive" && event.actor == REPORTER)
        .unwrap();
    close(revive.av, 50.0);
    let queued = event_targets(&result, "death_rattle_queued");
    assert_eq!(queued, ["alice"]);
    let hits = photo_hits(&result);
    assert_eq!(hits.len(), 1);
    assert!(revive.index < hits[0].index);
    close(hits[0].av, 10_000.0 / 150.0);
    close(state(&result, "alice").hp, 880.0);
    assert_eq!(event_targets(&result, "reporter_killer_mark"), ["alice"]);
}

#[test]
fn all_reporter_templates_must_define_the_same_resource_free_follow_up() {
    let mut input = photo_case(vec![unit("alice", 1.0)], 1.0, 120.0);
    let mut second = input.waves[0][0].clone();
    second.actions[1].energy_gain = 1.0;
    input.waves.push(vec![second]);
    let Err(error) = BattleSession::new(&input, 7) else {
        panic!("accepted a future reporter template with a resource gain");
    };
    assert!(error.contains("resource-free follow-up"), "{error}");
}
