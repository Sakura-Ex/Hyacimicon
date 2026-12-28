//! 通过战斗事件和严格回放核对每名记者的标记、亡语目标与先后顺序。

use crate::common;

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

const ALICE: UnitId = UnitId(0);
const BOB: UnitId = UnitId(1);
const SOLO_REPORTER: UnitId = UnitId(1);
const REPORTER: UnitId = UnitId(2);
const SECOND_REPORTER: UnitId = UnitId(3);
const PHOTO: &str = "photo";
const STARS: &str = "starskiff";

fn trigger(owner: UnitId, event: BattleEvent, subject: Option<UnitId>, effect: Effect) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(EventId::Unit),
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![effect],
    }
}

fn photo_case(allies: Vec<Unit>, speed: f64, hp: f64) -> Scenario {
    let id = UnitId(allies.len());
    let mut reporter = unit(id, speed);
    reporter.initial_hp = hp;
    reporter.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action(PHOTO, vec![damage(120.0, Target::AbilityTarget)])
    });
    let mut input = scenario(allies, vec![vec![reporter]]);
    input.mechanics.reporter_photos.insert(id, PHOTO.into());
    input.max_av = 110.0;
    input
}

/// 复制相同的记者模板，并为新实例单独登记拍照动作。
fn second_reporter(input: &mut Scenario, id: UnitId) -> Unit {
    let mut second = input.waves[0][0].clone();
    second.id = id;
    input.mechanics.reporter_photos.insert(id, PHOTO.into());
    second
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

fn set_profile(input: &mut Scenario, id: UnitId, element: Element) {
    let profile = input
        .mechanics
        .element_profiles
        .entry(id)
        .or_insert_with(|| ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        });
    profile.resistance.insert(element, 0.0);
    profile.damage_bonus.insert(element, 0.0);
}

fn set_old_mark(input: &mut Scenario, actor: UnitId, amount: f64) {
    input.mechanics.triggers.push(trigger(
        actor,
        BattleEvent::BattleStart,
        None,
        damage(amount, Target::AllEnemies),
    ));
}

fn event_targets(result: &BattleResult, kind: &str) -> Vec<(UnitId, UnitId)> {
    result
        .events
        .iter()
        .filter(|event| event.kind == kind)
        .map(|event| {
            let (EventId::Unit(reporter), Some(EventId::Unit(target))) =
                (&event.actor, &event.target)
            else {
                panic!("expected reporter and target: {event:?}")
            };
            (*reporter, *target)
        })
        .collect()
}

fn photo_hits(result: &BattleResult) -> Vec<&Event> {
    result
        .events
        .iter()
        .filter(|event| {
            event.kind == "damage"
                && event.actor == EventId::Unit(REPORTER)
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

fn report_targets(report: &Value, kind: &str) -> Vec<(UnitId, UnitId)> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == kind)
        .map(|event| {
            (
                serde_json::from_value(event["actor"].clone()).unwrap(),
                serde_json::from_value(event["target"].clone()).unwrap(),
            )
        })
        .collect()
}

fn draw(reporter: UnitId, kind: &str, action: &str, target: UnitId) -> Value {
    json!({"step":0, "actor":reporter, "action":action,
           "result":{"kind":kind,"target":target}})
}

fn starskiff_case(
    crew: &[UnitId],
    hp: f64,
    prior_hit: f64,
    fire: f64,
    trait_level: u8,
) -> Scenario {
    let mut input = photo_case(crew.iter().map(|&id| unit(id, 1.)).collect(), 1.0, hp);
    set_old_mark(&mut input, ALICE, prior_hit);
    input.mechanics.starskiff = Some(Starskiff {
        id: STARS.into(),
        stats: Stats {
            speed: 100.0,
            ..input.allies[ALICE.index()].stats.clone()
        },
        element_profile: ElementProfile {
            damage_bonus: [(Element::Fire, 0.)].into(),
            resistance: [(Element::Fire, 0.)].into(),
        },
        members: vec![ALICE],
        fire_base_damage: fire,
        trait_level,
        true_damage_ratio: 0.25,
    });
    let reporter = input.waves[0][0].id;
    set_profile(&mut input, reporter, Element::Fire);
    input
}

fn pursued_bob(speed: f64) -> Unit {
    let mut bob = unit(BOB, speed);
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
    let input = starskiff_case(&[ALICE, BOB], 120.0, 40.0, 100.0, 1);
    let outcomes = [draw(REPORTER, "reporter_mark", "starskiff_attack", BOB)];
    for seed in [7, 42] {
        let report = replay_once(&input, &outcomes, seed).unwrap();
        assert_eq!(report["random_outcomes"], json!(outcomes));
        assert_eq!(
            report_targets(&report, "reporter_killer_mark"),
            [(REPORTER, ALICE), (REPORTER, BOB)]
        );
        assert_eq!(
            report_targets(&report, "death_rattle_queued"),
            [(REPORTER, BOB)]
        );
        assert_eq!(
            report_targets(&report, "death_rattle_start"),
            [(REPORTER, BOB)]
        );
        assert!(report_targets(&report, "reporter_death_target_fallback").is_empty());
    }
    // 独立星槎轴不能充当单位目标。另用记者本人核对候选池拒绝分支。
    let mut axis_target = outcomes[0].clone();
    axis_target["result"]["target"] = json!(STARS);
    let error = serde_json::from_value::<ReplayScript>(json!({
        "schema_version": 1, "steps": [], "random_outcomes": [axis_target]
    }))
    .unwrap_err();
    assert!(error.to_string().contains("invalid type"), "{error}");
    for (outcomes, expected_error) in [
        (vec![], "missing random outcome"),
        (
            vec![draw(
                REPORTER,
                "reporter_mark",
                "starskiff_attack",
                REPORTER,
            )],
            "outside the current pool",
        ),
        (
            vec![draw(REPORTER, "reporter_death_target", PHOTO, BOB)],
            "mismatch",
        ),
    ] {
        let error = replay_once(&input, &outcomes, 7).unwrap_err();
        assert!(error.contains(expected_error), "{error}");
    }
}

#[test]
fn lethal_starskiff_true_damage_preserves_the_fire_hits_mark() {
    let input = starskiff_case(&[ALICE, BOB], 530.0, 400.0, 50.0, 2);
    let outcomes = [draw(REPORTER, "reporter_mark", "starskiff_attack", BOB)];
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
        [(REPORTER, ALICE), (REPORTER, BOB)]
    );
    assert_eq!(
        report_targets(&report, "death_rattle_start"),
        [(REPORTER, BOB)]
    );
    assert!(report_targets(&report, "reporter_death_target_fallback").is_empty());
}

#[test]
fn strict_replay_draws_follow_hit_order_for_reporters_with_the_same_template() {
    let mut input = starskiff_case(&[ALICE, BOB], 120.0, 40.0, 100.0, 1);
    let second = second_reporter(&mut input, SECOND_REPORTER);
    set_profile(&mut input, SECOND_REPORTER, Element::Fire);
    input.waves[0].push(second);
    let outcomes = [
        draw(REPORTER, "reporter_mark", "starskiff_attack", BOB),
        draw(SECOND_REPORTER, "reporter_mark", "starskiff_attack", ALICE),
    ];
    let report = replay_once(&input, &outcomes, 42).unwrap();
    let mut wrong_order = outcomes.clone();
    wrong_order.swap(0, 1);
    let error = replay_once(&input, &wrong_order, 42).unwrap_err();
    assert!(error.contains("mismatch"), "{error}");
    assert_eq!(
        report_targets(&report, "reporter_killer_mark"),
        [
            (REPORTER, ALICE),
            (SECOND_REPORTER, ALICE),
            (REPORTER, BOB),
            (SECOND_REPORTER, ALICE)
        ]
    );
    assert_eq!(
        report_targets(&report, "death_rattle_start"),
        [(REPORTER, BOB), (SECOND_REPORTER, ALICE)]
    );
    assert!(report_targets(&report, "reporter_death_target_fallback").is_empty());
}

#[test]
fn a_single_eligible_avatar_needs_no_recorded_random_outcome() {
    let input = starskiff_case(&[ALICE], 120.0, 40.0, 100.0, 1);

    let report = replay_once(&input, &[], 7).unwrap();
    assert_eq!(
        report_targets(&report, "reporter_killer_mark"),
        [(SOLO_REPORTER, ALICE), (SOLO_REPORTER, ALICE)]
    );
    assert_eq!(
        report_targets(&report, "death_rattle_start"),
        [(SOLO_REPORTER, ALICE)]
    );
    let outcomes = [draw(
        SOLO_REPORTER,
        "reporter_mark",
        "starskiff_attack",
        ALICE,
    )];
    let error = replay_once(&input, &outcomes, 7).unwrap_err();
    assert!(error.contains("unused random outcome"), "{error}");
}

#[test]
fn lethal_pursued_hit_keeps_another_avatars_mark() {
    let mut input = photo_case(vec![unit(ALICE, 1.0), pursued_bob(200.0)], 1.0, 120.0);
    set_old_mark(&mut input, ALICE, 40.0);
    for id in [BOB, REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        [(REPORTER, ALICE)]
    );
    assert!(event_targets(&result, "reporter_death_target_fallback").is_empty());
    assert_eq!(
        event_targets(&result, "death_rattle_start"),
        [(REPORTER, ALICE)]
    );
    close(state(&result, ALICE).hp, 880.0);
    close(state(&result, BOB).hp, 1000.0);
}

#[test]
fn a_reporter_dying_during_its_turn_opening_draws_despite_a_valid_mark() {
    let mut input = photo_case(vec![unit(ALICE, 1.0), unit(BOB, 1.0)], 200.0, 120.0);
    set_old_mark(&mut input, ALICE, 40.0);
    input.mechanics.triggers.push(trigger(
        ALICE,
        BattleEvent::TurnStart,
        Some(REPORTER),
        damage(150.0, Target::AllEnemies),
    ));
    let outcomes = [draw(REPORTER, "reporter_death_target", PHOTO, BOB)];
    let report = replay_once(&input, &outcomes, 7).unwrap();
    assert_eq!(
        report_targets(&report, "reporter_death_target_fallback"),
        [(REPORTER, BOB)]
    );
    assert_eq!(
        report_targets(&report, "death_rattle_start"),
        [(REPORTER, BOB)]
    );
    let events = report["events"].as_array().unwrap();
    let own_start = events
        .iter()
        .find(|event| event["kind"] == "normal_turn_start" && event["actor"] == json!(REPORTER))
        .unwrap();
    let reaction = events
        .iter()
        .find(|event| event["kind"] == "death_rattle_start" && event["actor"] == json!(REPORTER))
        .unwrap();
    assert_eq!(own_start["av"], 50.0);
    assert_eq!(reaction["av"], own_start["av"]);
    assert!(own_start["index"].as_u64().unwrap() < reaction["index"].as_u64().unwrap());
}

#[test]
fn a_dead_mark_is_replaced_by_the_only_living_opponent() {
    let mut alice = unit(ALICE, 1.0);
    alice.initial_hp = 50.0;
    let mut input = photo_case(vec![alice, pursued_bob(150.0)], 200.0, 120.0);
    input.waves[0][0].actions[0] = action("strike", vec![damage(70.0, Target::EnemyLowestHp)]);
    set_old_mark(&mut input, ALICE, 40.0);
    for id in [BOB, REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        [(REPORTER, ALICE)]
    );
    assert_eq!(
        event_targets(&result, "reporter_death_target_fallback"),
        [(REPORTER, BOB)]
    );
    assert_eq!(
        event_targets(&result, "death_rattle_start"),
        [(REPORTER, BOB)]
    );
    assert!(!state(&result, ALICE).alive);
    close(state(&result, BOB).hp, 880.0);
}

#[test]
fn a_lethal_traditional_summon_hit_marks_its_living_avatar_owner() {
    let mut input = photo_case(vec![unit(ALICE, 1.0), unit(BOB, 1.0)], 1.0, 120.0);
    set_old_mark(&mut input, BOB, 40.0);
    input.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: ALICE,
        speed: 200.0,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("summon_strike", vec![damage(150.0, Target::AllEnemies)])
        },
    });
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        [(REPORTER, BOB), (REPORTER, ALICE)]
    );
    assert_eq!(
        event_targets(&result, "death_rattle_start"),
        [(REPORTER, ALICE)]
    );
    assert!(event_targets(&result, "reporter_death_target_fallback").is_empty());
    let lethal = result
        .events
        .iter()
        .find(|event| {
            event.kind == "damage"
                && event.actor == EventId::Unit(ALICE)
                && event.action.as_deref() == Some("summon_strike")
        })
        .unwrap();
    assert_eq!(lethal.target, Some(EventId::Unit(REPORTER)));
    let hits = photo_hits(&result);
    assert_eq!(hits.len(), 1);
    assert!(lethal.index < hits[0].index);
    close(state(&result, ALICE).hp, 880.0);
    close(state(&result, BOB).hp, 1000.0);
}

#[test]
fn same_template_reporters_keep_marks_for_their_own_instances() {
    let mut input = photo_case(vec![unit(ALICE, 1.0), pursued_bob(200.0)], 1.0, 120.0);
    let mut second = second_reporter(&mut input, SECOND_REPORTER);
    second.initial_hp = 130.0;
    input.waves[0].push(second);
    set_old_mark(&mut input, ALICE, 40.0);
    input.mechanics.triggers.push(trigger(
        BOB,
        BattleEvent::BattleStart,
        None,
        damage(10.0, Target::EnemyLowestHp),
    ));
    for id in [BOB, REPORTER, SECOND_REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        [(REPORTER, ALICE), (SECOND_REPORTER, ALICE), (REPORTER, BOB)]
    );
    assert_eq!(
        event_targets(&result, "death_rattle_start"),
        [(REPORTER, BOB), (SECOND_REPORTER, ALICE)]
    );
    assert!(event_targets(&result, "reporter_death_target_fallback").is_empty());
    for id in [ALICE, BOB] {
        close(state(&result, id).hp, 880.0);
    }
}

#[test]
fn an_immediate_revival_defers_the_photo_and_preserves_the_mark() {
    let mut alice = unit(ALICE, 200.0);
    alice.actions = vec![action("strike", vec![damage(150.0, Target::AllEnemies)])];
    let mut input = photo_case(vec![alice, pursued_bob(150.0)], 1.0, 120.0);
    input.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.1,
        av_penalty: 0.0,
    });
    for id in [BOB, REPORTER] {
        set_profile(&mut input, id, Element::Physical);
    }
    let result = simulate(&input, 7, true).unwrap();
    let revive = result
        .events
        .iter()
        .find(|event| event.kind == "revive" && event.actor == EventId::Unit(REPORTER))
        .unwrap();
    close(revive.av, 50.0);
    let queued = event_targets(&result, "death_rattle_queued");
    assert_eq!(queued, [(REPORTER, ALICE)]);
    let hits = photo_hits(&result);
    assert_eq!(hits.len(), 1);
    assert!(revive.index < hits[0].index);
    close(hits[0].av, 10_000.0 / 150.0);
    close(state(&result, ALICE).hp, 880.0);
    assert_eq!(
        event_targets(&result, "reporter_killer_mark"),
        [(REPORTER, ALICE)]
    );
}

#[test]
fn all_reporter_templates_must_define_the_same_resource_free_follow_up() {
    let mut input = photo_case(vec![unit(ALICE, 1.0)], 1.0, 120.0);
    let mut second = second_reporter(&mut input, UnitId(2));
    second.actions[1].energy_gain = 1.0;
    input.waves.push(vec![second]);
    let Err(error) = BattleSession::new(&input, 7) else {
        panic!("accepted a future reporter template with a resource gain");
    };
    assert!(error.contains("resource-free follow-up"), "{error}");
}
