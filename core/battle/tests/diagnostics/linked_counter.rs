//! 合成回放。操作文件检查观测和终局，这里核对各次攻击的归属与计费。

use battle_core::diagnostics::{
    replay::{replay, ReplayScript},
    ScenarioFile,
};
use battle_core::model::{EventId, UnitId};
use serde_json::{json, Value};

const SCENARIO: &[u8] = include_bytes!("../../examples/linked-counter.json");
const OPERATIONS: &[u8] = include_bytes!("../../examples/linked-counter-operations.json");

#[test]
fn counter_and_both_linked_attacks_charge_one_ultimate() {
    let file = ScenarioFile::from_slice(SCENARIO).unwrap();
    let script: ReplayScript = serde_json::from_slice(OPERATIONS).unwrap();
    let report = replay(&file, 42, &script).unwrap();
    let events = &report.battle_result().events;
    let hits: Vec<_> = events
        .iter()
        .filter(|e| {
            e.kind == "damage" && matches!(e.action.as_deref(), Some("sweep" | "counter" | "joint"))
        })
        .map(|e| (&e.actor, e.target.as_ref().unwrap(), e.amount.unwrap()))
        .collect();
    let [owner, observer, guard, raider, scout, sprite] =
        [0, 1, 2, 3, 4, 6].map(|i| EventId::Unit(UnitId(i)));
    assert_eq!(
        hits,
        [
            (&raider, &owner, 10.0),
            (&raider, &owner, 10.0),
            (&raider, &observer, 10.0),
            (&raider, &observer, 10.0),
            (&guard, &raider, 20.0),
            (&owner, &raider, 30.0),
            (&owner, &scout, 5.0),
            (&sprite, &raider, 10.0),
        ]
    );
    let amounts = |kind: &str| {
        events
            .iter()
            .filter(|e| e.kind == kind && e.amount != Some(0.0))
            .map(|e| e.amount.unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(amounts("energy_cost"), [10.0]);
    assert_eq!(amounts("ultimate_resource"), [1.0, 0.5, 0.5]);
    assert_eq!(amounts("ultimate_resource_cost"), [6.0]);
}

#[test]
fn full_energy_cannot_replace_the_sprites_half_point() {
    let mut file = ScenarioFile::from_slice(SCENARIO).unwrap();
    file.battle
        .mechanics
        .triggers
        .retain(|t| t.subject != Some(UnitId(6).into()));
    let script: ReplayScript = serde_json::from_slice(OPERATIONS).unwrap();
    let error = replay(&file, 42, &script).unwrap_err();
    assert!(error.contains(r#"illegal operation 1/"finish""#), "{error}");

    // 沿用相同的手选目标和中途检查，最后放弃插入并推进到 AV 耗尽。
    let mut control: Value = serde_json::from_slice(OPERATIONS).unwrap();
    let steps = control["steps"].as_array_mut().unwrap();
    steps.pop();
    let skip = json!({"point":"insert", "choice":{"kind":"skip"}});
    steps.extend([skip.clone(), skip]);
    control["expect_result"] = json!({
        "outcome":"defeat", "termination":"av_budget_exhausted", "actions":3,
        "state":{"elapsed_av":90, "units":[{"id":1,"energy":100,"ultimate_resource":5.5}]}
    });
    let script = serde_json::from_value(control).unwrap();
    replay(&file, 42, &script).unwrap();
}
