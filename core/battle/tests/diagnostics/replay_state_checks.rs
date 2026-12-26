//! Reconcile independent state observations at the real replay boundaries.

use crate::common;

use battle_core::{
    diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    },
    model::*,
};
use common::{action, damage, scenario, unit};
use serde_json::{json, Value};

#[cfg(not(feature = "roster"))]
#[test]
fn core_rejects_roster_inputs_instead_of_dropping_rules() {
    let s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 80.)]],
    );
    let mut value = serde_json::to_value(&s).unwrap();
    serde_json::from_value::<Scenario>(value.clone()).unwrap();
    value["mechanics"]["characters"] = json!({});
    let err = serde_json::from_value::<Scenario>(value)
        .unwrap_err()
        .to_string();
    assert!(err.contains("characters"), "{err}");
}

fn run(file: &ScenarioFile, checks: Value) -> Result<Value, String> {
    let script: ReplayScript = serde_json::from_value(checks).map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(replay(file, 42, &script)?).unwrap())
}

fn file(input: &Scenario) -> ScenarioFile {
    ScenarioFile::from_slice(&serde_json::to_vec(input).unwrap()).unwrap()
}

fn skip() -> Value {
    json!({"point":"insert","choice":{"kind":"skip"}})
}

#[test]
fn same_av_boundaries_and_last_advance_use_their_actual_states() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.initial_energy = 20.0;
    hero.actions = vec![
        Action {
            energy_gain: 20.0,
            sp_gain: 1,
            ..action("strike", vec![damage(100.0, Target::AbilityTarget)])
        },
        Action {
            kind: ActionKind::Ultimate,
            energy_cost: 20.0,
            ..action("ultimate", vec![damage(60.0, Target::AbilityTarget)])
        },
    ];
    let mut input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    input.max_av = 120.0;
    input.ally_skill_points.initial = 3;
    let file = file(&input);
    let script = json!({
        "schema_version":1,
        "expect_opening":{"wave":1,"cycle":1,"elapsed_av":0,"remaining_av":120,"ally_skill_points":3,
                          "units":[{"id":0,"energy":20},{"id":1,"hp":1000}]},
        "steps":[
            {"point":"insert", "choice":{"kind":"action","actor":0,"action":"ultimate","target":1},
             "expect_after":{"elapsed_av":0,"units":[{"id":0,"energy":0},{"id":1,"hp":940}]}},
            skip(),
            {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike"},
             "expect_after":{"elapsed_av":100,"remaining_av":20,"ally_skill_points":4,
                             "units":[{"id":0,"energy":20},{"id":1,"hp":840}]}},
            skip(),
            {"point":"insert","choice":{"kind":"skip"},
             "expect_after":{"elapsed_av":120,"cycle_remaining_av":0,"remaining_av":0}}
        ],
        "expect_result":{"outcome":"defeat","termination":"av_budget_exhausted","penalty_av":0,
                         "actions":2,"waves_cleared":0,"state":{"units":[{"id":1,"alive":true,"hp":840}]}}
    });
    let report = run(&file, script.clone()).unwrap();
    assert_eq!(report["steps"][4]["observation"]["now"], 100.0);
    assert_eq!(report["elapsed_av"], 120.0);
    let mut wrong_after_ultimate = script.clone();
    wrong_after_ultimate["steps"][0]["expect_after"]["units"][0]["energy"] = json!(20);
    let error = run(&file, wrong_after_ultimate).unwrap_err();
    assert_eq!(error, "script step 0, decision 0, state after: unit 0.energy mismatch: expected 20.0 (abs_tol 0.0), got 0.0");
    let mut wrong_terminal_step = script;
    wrong_terminal_step["steps"][4]["expect_after"] = json!({"elapsed_av":100,"remaining_av":20});
    assert!(run(&file, wrong_terminal_step).unwrap_err().contains(
        "script step 4, decision 4, state after: elapsed_av mismatch: expected 100.0 (abs_tol 0.0), got 120.0"
    ));
}

#[test]
fn zero_step_opening_finish_and_total_vs_current_budget_are_distinct() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    input.max_av = 150.0;
    input.mechanics.cycles = vec![50.0, 100.0];
    input.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![damage(1000.0, Target::AllEnemies)],
    });
    let file = file(&input);
    let checks = json!({
        "schema_version":1, "steps":[],
        "expect_opening":{"elapsed_av":0,"cycle_remaining_av":50,"remaining_av":150,
                          "units":[{"id":1,"alive":false,"hp":0}]},
        "expect_result":{"outcome":"victory","termination":"enemies_defeated",
                         "waves_cleared":1,"actions":0,"state":{"remaining_av":150}}
    });
    assert_eq!(run(&file, checks.clone()).unwrap()["steps"], json!([]));
    let mut wrong_budget = checks.clone();
    wrong_budget["expect_opening"]["cycle_remaining_av"] = json!(150);
    assert!(run(&file, wrong_budget)
        .unwrap_err()
        .contains("opening state: cycle_remaining_av mismatch"));
    let mut wrong_result = checks;
    wrong_result["expect_result"]["termination"] = json!("av_budget_exhausted");
    assert!(run(&file, wrong_result)
        .unwrap_err()
        .starts_with("result: termination mismatch"));
}

#[test]
fn exact_numbers_and_field_tolerance_keep_the_raw_hp_in_the_report() {
    let mut hero = unit(UnitId(0), 100.0);
    hero.actions = vec![action(
        "strike",
        vec![
            damage(10.75, Target::AbilityTarget),
            Effect::Toughness {
                amount: 3.0,
                target: Target::AbilityTarget,
            },
            Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 10.0,
                max_total: 100.0,
                duration_turns: 2,
                target: Target::SelfUnit,
            },
        ],
    )];
    let mut input = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.0)]]);
    input.max_actions = 1;
    input.waves[0][0].initial_hp = 100.0;
    input.mechanics.toughness.insert(UnitId(1), 10.0);
    let file = file(&input);
    let checks = json!({"schema_version":1,"steps":[
        skip(),
        {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike"},
         "expect_after":{"units":[{"id":1,"hp":{"value":89.5,"abs_tol":0.25},"toughness":7},
                                  {"id":0,"shield":10}]}},
    ]});
    let report = run(&file, checks.clone()).unwrap();
    assert_eq!(report["units"][1]["hp"], 89.25);
    let mut exact = checks.clone();
    exact["steps"][1]["expect_after"]["units"][0]["hp"] = json!(89.25);
    assert!(run(&file, exact).is_ok());
    for (tolerance, expected) in [(0.24, "hp mismatch"), (-0.25, "nonnegative finite abs_tol")] {
        let mut invalid = checks.clone();
        invalid["steps"][1]["expect_after"]["units"][0]["hp"]["abs_tol"] = json!(tolerance);
        let error = run(&file, invalid).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }

    let mut invalid_events = checks;
    invalid_events["steps"][1]["expect"] = json!([{"offset":1000,"kind":"damage","actor":0}]);
    invalid_events["steps"][1]["expect_after"]["units"][0]["hp"] = json!(100);
    assert!(run(&file, invalid_events)
        .unwrap_err()
        .contains("missing event at offset 1000"));
}

#[test]
fn observes_the_new_wave_and_retains_dead_units_at_the_same_av() {
    let file = ScenarioFile::from_slice(include_bytes!("../../examples/team-waves.json")).unwrap();
    let mut script: Value =
        serde_json::from_slice(include_bytes!("../../examples/team-waves-operations.json"))
            .unwrap();
    script["steps"][22]["expect_after"] = json!({
        "wave":2,
        "elapsed_av":{"value":272.73,"abs_tol":0.01},
        "units":[{"id":3,"hp":0,"alive":false},{"id":4,"hp":1500,"alive":true}]
    });
    let report = run(&file, script.clone()).unwrap();
    assert_eq!(
        report["steps"][22]["observation"]["now"],
        report["steps"][23]["observation"]["now"]
    );
    assert_eq!(report["steps"][22]["wave"], 1);
    script["steps"][22]["expect_after"]["wave"] = json!(1);
    assert!(run(&file, script).unwrap_err().contains("script step 22"));
}

#[test]
fn snapshots_distinguish_same_template_units_and_reject_missing_or_repeated_ids() {
    let mut input = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![
            vec![unit(UnitId(1), 1.0), unit(UnitId(2), 1.0)],
            vec![unit(UnitId(3), 1.0)],
        ],
    );
    input.waves[0][1].initial_hp = 750.;
    input.max_av = 50.;
    let file = file(&input);
    let check = |units| {
        run(
            &file,
            json!({"schema_version":1,"steps":[skip()],"expect_opening":{"units":units}}),
        )
    };
    check(json!([{"id":2,"hp":750},{"id":1,"hp":1000}])).unwrap();
    for (units, expected) in [
        (json!([{"id":3}]), "unit 3 is not in this snapshot"),
        (json!([{"id":2,"hp":1000}]), "unit 2.hp mismatch"),
        (json!([{"id":0},{"id":0}]), "duplicate expected unit ID 0"),
    ] {
        let error = check(units).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn checkpoint_fields_must_use_named_objects_and_non_null_observations() {
    for raw in [
        r#"{"schema_version":1,"steps":[],"expect_opening":null}"#,
        r#"{"schema_version":1,"steps":[],"expect_result":{"termination":null}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"elapsed_av":null}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"elapsed_av":0,"elapsed_av":1}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"units":[{"id":0,"hp":null}]}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"units":[{"id":0,"hp":{"value":1}}]}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":[]}"#,
        r#"{"schema_version":1,"steps":[],"expect_result":[]}"#,
        r#"{"schema_version":1,"steps":[],"expect_result":{"state":[]}}"#,
        r#"{"schema_version":1,"steps":[],"expect_result":{"outcome":{"victory":null}}}"#,
        r#"{"schema_version":1,"steps":[],"expect_result":{"termination":{"enemies_defeated":null}}}"#,
        r#"{"schema_version":1,"steps":[{"point":"insert","choice":{"kind":"skip"},"expect_after":[]}]}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"units":[[0]]}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"units":[{"id":0,"hp":[1,0]}]}}"#,
        r#"{"schema_version":1,"steps":[],"expect_opening":{"remaining_av":{"value":1,"value":0,"abs_tol":1}}}"#,
    ] {
        assert!(serde_json::from_str::<ReplayScript>(raw).is_err(), "{raw}");
    }
}

#[test]
fn replay_keeps_units_independent_axes_and_owner_local_timers_distinct() {
    use battle_core::expression::Expression;

    let mut file =
        ScenarioFile::from_slice(include_bytes!("../../examples/opening-summon.json")).unwrap();
    for owner in [UnitId(0), UnitId(1)] {
        file.battle.mechanics.triggers.push(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::SetTimer {
                key: "summon".into(),
                speed: 1.,
                remaining_av: Expression::Constant { value: 200. },
            }],
        ));
    }
    // 手动放弃插入后，传统召唤物在 125 AV 自动行动，伤害归属主人。
    let mut script = json!({"schema_version":1,"steps":[
        skip(),
        {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"wait"}},
        skip(),
        {"point":"insert","choice":{"kind":"skip"},"expect":[
            {"offset":0,"kind":"normal_turn_start","actor":"summon"},
            {"offset":2,"kind":"action","actor":"summon","action":"summon_strike"},
            {"offset":3,"kind":"damage","actor":0,"action":"summon_strike","target":1,"amount":40}
        ]},
        skip(),
        skip()
    ]});
    let report = run(&file, script.clone()).unwrap();
    let axis = report["steps"][0]["observation"]["axis"]
        .as_array()
        .unwrap();
    for owner in [0, 1] {
        assert!(axis.iter().any(|entry| entry["id"] == owner));
        assert!(axis
            .iter()
            .any(|entry| entry["id"] == json!({"owner":owner,"key":"summon"})));
    }
    let summon = axis.iter().find(|entry| entry["id"] == "summon").unwrap();
    assert_eq!(summon["summon_owner"], 0);
    assert_eq!(summon["waiting_av"], 125.);
    script["steps"][3]["expect"][1]["actor"] = json!(0);
    let error = run(&file, script).unwrap_err();
    assert!(
        error.contains("event") && error.contains("mismatch"),
        "{error}"
    );
}

#[test]
fn opening_modifier_keeps_its_axis_source_in_events_observations_and_results() {
    let mut scene = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    scene.max_av = 40.;
    let mut mark = common::damage_mark(&mut scene, "train_bonus", 0.3);
    if let Effect::AddModifier { target, .. } = &mut mark {
        *target = Target::AllEnemies;
    }
    scene.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "train".into(),
        stats: scene.allies[0].stats.clone(),
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("train_open", vec![mark])
        },
    });
    let report = run(
        &file(&scene),
        json!({"schema_version":1,"steps":[skip(),skip()]}),
    )
    .unwrap();
    let applied = report["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|event| event["kind"] == "modifier_applied")
        .unwrap();
    assert_eq!(applied["actor"], "train");
    assert_eq!(applied["target"], 1);
    let auto = serde_json::to_value(battle_core::diagnostics::simulate(&scene, 42, false).unwrap())
        .unwrap();
    for snapshot in [&report["steps"][1]["observation"], &report, &auto] {
        let units = snapshot["units"].as_array().unwrap();
        assert_eq!(units.len(), 2);
        assert_eq!(units[1]["modifiers"][0]["source"], applied["actor"]);
    }
}

#[test]
fn settlement_counts_defeated_instances_and_honors_unentered_enemy_weights() {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("strike", vec![damage(1000., Target::AllEnemies)])];
    let mut scene = scenario(
        vec![hero],
        vec![(1..=3).map(|i| unit(UnitId(i), 1.)).collect()],
    );
    scene.mechanics.queue_capacity = Some(1);
    scene.max_av = 150.;
    let mut value = serde_json::to_value(&scene).unwrap();
    value["mechanics"]["settlement"] = json!({
        "name":"weighted","enemy_weights":{"1":2,"2":3,"3":5},
        "minimum_progress":0.5,"hp_before":30,"hp_cap":100,"failure_loss":10,"recovery":1
    });
    let parse = |value: &Value| ScenarioFile::from_slice(&serde_json::to_vec(value).unwrap());
    let input = parse(&value).unwrap();
    let result = battle_core::diagnostics::simulate(&input.battle, 42, true).unwrap();
    let settlement = input.report(result, 42).settlement.unwrap();
    assert_eq!(settlement.defeated_ids, [UnitId(1)]);
    assert_eq!(settlement.defeated_weight, 2.);
    assert_eq!(settlement.total_weight, 10.);
    assert_eq!(settlement.progress, 0.2);
    assert_eq!(settlement.hp_after, Some(21.));
    for weights in [
        json!({}),
        json!({"1":0}),
        json!({"1":-1,"2":2}),
        json!({"1":1e308,"2":1e308}),
    ] {
        let mut bad = value.clone();
        bad["mechanics"]["settlement"]["enemy_weights"] = weights;
        assert!(parse(&bad).unwrap_err().contains("weight"));
    }
    for invalid in [0, 4] {
        let mut bad = value.clone();
        bad["mechanics"]["settlement"]["enemy_weights"][invalid.to_string()] = json!(1);
        assert_eq!(
            parse(&bad).unwrap_err(),
            format!("settlement weight refers to non-enemy unit {invalid}")
        );
    }
}

#[cfg(feature = "roster")]
#[test]
fn changing_diagnostic_names_preserves_fingerprint_trace_and_rules() {
    use battle_core::content::{TeamBuild, UnitCatalog, UnitDefinition};

    let mut scene = scenario(vec![], vec![vec![unit(UnitId(1), 1.)]]);
    scene.max_actions = 1;
    let build = UnitDefinition::new(1107, unit(UnitId(0), 100.).stats);
    scene
        .install_units(&[build], TeamBuild::default(), UnitCatalog::default())
        .unwrap();
    let original = file(&scene);
    let mut value = serde_json::to_value(&scene).unwrap();
    let parse =
        |value: &Value| ScenarioFile::from_slice(&serde_json::to_vec(value).unwrap()).unwrap();
    let name = &mut value["mechanics"]["characters"]["names"]["0"]["character"];
    assert!(name.is_string());
    *name = json!("展示名");
    let renamed = parse(&value);
    let restored = serde_json::to_value(&renamed.battle).unwrap();
    assert_eq!(
        restored["mechanics"]["characters"]["names"]["0"]["character"],
        "展示名"
    );
    assert_eq!(original.fingerprint, renamed.fingerprint);
    let simulate = |file: &ScenarioFile| {
        serde_json::to_value(battle_core::diagnostics::simulate(&file.battle, 42, true).unwrap())
            .unwrap()
    };
    assert_eq!(simulate(&original), simulate(&renamed));
    value["max_actions"] = json!(2);
    assert_ne!(original.fingerprint, parse(&value).fingerprint);
}
