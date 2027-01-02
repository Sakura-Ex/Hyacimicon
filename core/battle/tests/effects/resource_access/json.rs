//! 资源定位、读写和范围声明共用模型层的 JSON 校验。
use super::*;
use battle_core::diagnostics::ScenarioFile;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::fmt::Debug;

fn rejects<T: DeserializeOwned + Debug>(raw: &str, reason: &str) {
    let json = serde_json::from_str::<Value>(raw).unwrap();
    for result in [
        serde_json::from_str::<T>(raw),
        serde_json::from_value::<T>(json),
    ] {
        let error = result.unwrap_err().to_string();
        assert!(error.contains(reason), "{raw}: {error}");
    }
}

fn check_tag<T: DeserializeOwned + Serialize + PartialEq + Debug>(
    expected: T,
    raw: &str,
    misplaced: &str,
) {
    assert_eq!(serde_json::from_str::<T>(raw).unwrap(), expected);
    assert_eq!(serde_json::to_string(&expected).unwrap(), raw);
    let fields = &raw[1..raw.len() - 1];
    for key in [misplaced, "unexpected"] {
        let error = format!("unknown field `{key}`");
        rejects::<T>(&format!(r#"{{{fields},"{key}":null}}"#), &error);
        rejects::<T>(&format!(r#"{{"{key}":1,{fields}}}"#), &error);
    }
}

#[test]
fn each_scope_and_kind_accepts_only_its_own_fields() {
    check_tag(Resource::Punchlines, r#"{"scope":"punchlines"}"#, "unit");
    check_tag(
        points(),
        r#"{"scope":"skill_points","side":"friendly"}"#,
        "kind",
    );
    check_tag(
        energy(),
        r#"{"scope":"target","target":"self_unit","kind":{"kind":"energy"}}"#,
        "unit",
    );
    check_tag(
        of(ALLY, UnitResource::Ultimate),
        r#"{"scope":"unit","unit":1,"kind":{"kind":"ultimate"}}"#,
        "target",
    );
    check_tag(UnitResource::Energy, r#"{"kind":"energy"}"#, "key");
    check_tag(UnitResource::Ultimate, r#"{"kind":"ultimate"}"#, "id");
    check_tag(
        UnitResource::SkillPoints,
        r#"{"kind":"skill_points"}"#,
        "side",
    );
    check_tag(UnitResource::Banger, r#"{"kind":"banger"}"#, "unit");
    check_tag(field("stock"), r#"{"kind":"variable","key":"stock"}"#, "id");
    check_tag(
        UnitResource::Local {
            id: VariableId::new(0),
        },
        r#"{"kind":"local","id":0}"#,
        "key",
    );
}

#[test]
fn resource_fields_operations_and_domains_round_trip_as_names() {
    fn check<T: DeserializeOwned + Serialize + Debug>(names: &[&str]) {
        for name in names {
            let value = serde_json::from_value::<T>(json!(name)).unwrap();
            assert_eq!(serde_json::to_value(value).unwrap(), json!(name));
            rejects::<T>(&format!(r#"{{"{name}":{{"unit":null}}}}"#), "expected unit");
        }
    }

    check::<ResourceField>(&["amount", "minimum", "maximum"]);
    check::<ResourceOperation>(&["add", "subtract", "set"]);
    check::<ResourceChangeField>(&[
        "before",
        "after",
        "requested",
        "actual",
        "overflow",
        "underflow",
    ]);
    check::<ResourceDomain>(&["real", "integer"]);
}

#[test]
fn local_binding_rejects_nested_selectors_and_preserves_the_registered_id() {
    let mut s = scene(vec![]);
    let id = s
        .mechanics
        .variables_for(HERO)
        .variable("stock", 1.)
        .unwrap();
    let kind = UnitResource::Local { id };
    let mut json = serde_json::to_value(&kind).unwrap();
    assert_eq!(
        serde_json::from_value::<UnitResource>(json.clone()).unwrap(),
        kind
    );
    json["id"]["unit"] = Value::Null;
    rejects::<UnitResource>(&json.to_string(), "unknown field `unit`");
    let binding = json["id"].clone();
    rejects::<battle_core::variables::VariableId>(&binding.to_string(), "unknown field `unit`");
    let mut effect = serde_json::to_value(Effect::SetLocalVariable {
        id,
        value: battle_core::expression::Expression::Constant { value: 1. },
    })
    .unwrap();
    effect["id"] = binding;
    rejects::<Effect>(&effect.to_string(), "unknown field `unit`");
    rejects::<UnitResource>(r#"{"kind":"local","id":null}"#, "local resource id");
    rejects::<UnitResource>(r#"{"kind":"local","id":65536}"#, "local resource id");
    let duplicate = r#"{"kind":"local","id":{"slot":0,"slot":1,"field":[]}}"#;
    let error = serde_json::from_str::<UnitResource>(duplicate).unwrap_err();
    assert!(
        error.to_string().contains("duplicate field `slot`"),
        "{error}"
    );
}

#[test]
fn tags_can_follow_their_fields_and_each_tag_is_required_once() {
    let raw = r#"{"kind":{"key":"stock","kind":"variable"},"unit":1,"scope":"unit"}"#;
    assert_eq!(
        serde_json::from_str::<Resource>(raw).unwrap(),
        of(ALLY, field("stock"))
    );
    rejects::<Resource>(r#"{"unit":1}"#, "missing field `scope`");
    rejects::<UnitResource>(r#"{"id":0}"#, "missing field `kind`");
    rejects::<Resource>(r#"{"scope":"global"}"#, "unknown variant `global`");
    rejects::<UnitResource>(r#"{"kind":"hp"}"#, "unknown variant `hp`");
    rejects::<Resource>(
        r#"{"scope":"unit","unit":null,"kind":{"kind":"energy"}}"#,
        "expected usize",
    );
    rejects::<UnitResource>(r#"{"kind":"variable","key":null}"#, "expected a string");
    let duplicate = r#"{"scope":"punchlines","scope":"punchlines"}"#;
    let error = serde_json::from_str::<Resource>(duplicate).unwrap_err();
    assert!(
        error.to_string().contains("duplicate field `scope`"),
        "{error}"
    );
}

#[test]
fn scenario_and_direct_reads_and_writes_reject_misplaced_selectors() {
    let s = scene(vec![
        write(Resource::Punchlines, Set, fixed(4.), vec![]),
        save("global", Resource::Punchlines.read(Amount)),
    ]);
    let json = serde_json::to_value(&s).unwrap();
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&json).unwrap()).unwrap();
    let round_trip = serde_json::to_vec(&file.battle).unwrap();
    assert_eq!(
        ScenarioFile::from_slice(&round_trip).unwrap().fingerprint,
        file.fingerprint
    );
    assert_eq!(
        value(&simulate(&file.battle, 7).unwrap(), HERO, "global"),
        4.
    );

    for path in ["/0/resource", "/1/value/resource"] {
        let mut invalid = json.clone();
        let effects = &mut invalid["allies"][0]["actions"][0]["effects"];
        effects.pointer_mut(path).unwrap()["unit"] = json!(1);
        let reason = "unknown field `unit`";
        let raw = invalid.to_string();
        rejects::<Scenario>(&raw, reason);
        let error = ScenarioFile::from_slice(raw.as_bytes()).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn nested_receipts_and_amounts_validate_the_inner_kind() {
    let read = of(ALLY, UnitResource::Energy).read(Amount);
    let effect = write(
        energy(),
        Set,
        read,
        vec![write(points(), Add, After.read(), vec![])],
    );
    let mut json = serde_json::to_value(effect).unwrap();
    json["amount"]["resource"]["kind"]["id"] = Value::Null;
    rejects::<E>(&json["amount"].to_string(), "unknown field `id`");
    rejects::<Effect>(&json.to_string(), "unknown field `id`");
    json["amount"] = json!({"op":"constant","value":1.0});
    json["on_result"][0]["resource"] = json!({
        "scope": "target",
        "target": "self_unit",
        "kind": {"kind": "skill_points", "side": "opposing"}
    });
    rejects::<Effect>(&json.to_string(), "unknown field `side`");
    let mut s = serde_json::to_value(scene(vec![])).unwrap();
    s["allies"][0]["actions"][0]["effects"] = json!([json]);
    let error = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap_err();
    assert!(error.contains("unknown field `side`"), "{error}");
}

#[test]
fn maximum_has_one_named_bound_and_rejects_extra_fields_in_any_order() {
    check_tag(ResourceMaximum::Fixed(5.), r#"{"fixed":5.0}"#, "unit");
    check_tag(
        ResourceMaximum::Variable("cap".into()),
        r#"{"variable":"cap"}"#,
        "unit",
    );
    rejects::<ResourceMaximum>(r#"{}"#, "ResourceMaximum");
    rejects::<ResourceMaximum>(r#"[5]"#, "ResourceMaximum");
    rejects::<ResourceMaximum>(r#"{"fixed":5,"variable":"cap"}"#, "ResourceMaximum");
    let duplicate =
        serde_json::from_str::<ResourceMaximum>(r#"{"fixed":1,"fixed":2}"#).unwrap_err();
    assert!(
        duplicate.to_string().contains("ResourceMaximum"),
        "{duplicate}"
    );
    rejects::<ResourceMaximum>(r#"{"fixed":null}"#, "expected f64");
    rejects::<ResourceMaximum>(r#"{"variable":null}"#, "expected a string");
    rejects::<ResourceLimit>(
        r#"{"maximum":{"fixed":1},"side":null}"#,
        "unknown field `side`",
    );
    rejects::<ResourceDefinition>(
        r#"{"initial":0,"maximum":1,"threshold":1,"unit":1}"#,
        "unknown field `unit`",
    );
    let mut s = serde_json::to_value(scene(vec![])).unwrap();
    s["mechanics"]["resource_limits"] =
        json!({"0":{"stock":{"maximum":{"variable":"cap","owner":null}}}});
    let error = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap_err();
    assert!(error.contains("unknown field `owner`"), "{error}");
}
