//! 从场景文件回放重名技能，用同一决策上的实际提交校验动作身份。
use crate::common::{action, damage, scenario, state, unit};
use battle_core::{
    decision::DecisionPoint,
    diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    },
    engine::{BattleSession, BattleStep},
    model::*,
};
use serde_json::{json, Value};

fn duplicate_actions(reverse: bool) -> ScenarioFile {
    let mut owner = unit(UnitId(0), 100.);
    owner.actions = vec![
        action("shared", vec![damage(10., Target::AllEnemies)]),
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("shared", vec![damage(20., Target::AllEnemies)])
        },
    ];
    if reverse {
        owner.actions.reverse();
    }
    let mut s = scenario(vec![owner], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.ally_skill_points.initial = 1;
    ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap()
}

fn choices() -> Value {
    json!({"schema_version":1, "steps":[
        {"point":"insert","choice":{"kind":"skip"}},
        {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"shared"}}
    ]})
}

fn run(file: &ScenarioFile, steps: Value) -> Result<Value, String> {
    let script: ReplayScript = serde_json::from_value(steps).map_err(|e| e.to_string())?;
    let report = replay(file, 42, &script)?;
    Ok(serde_json::to_value(report).unwrap())
}

#[test]
fn replay_can_select_each_legal_kind_independent_of_declaration_order() -> Result<(), String> {
    for reverse in [false, true] {
        let file = duplicate_actions(reverse);
        let mut session = BattleSession::new(&file.battle, 42)?;
        let BattleStep::Decision(opening) = session.advance()? else {
            panic!("missing insert")
        };
        let id = opening.id;
        session.submit(id, None)?;
        let BattleStep::Decision(turn) = session.advance()? else {
            panic!("missing turn")
        };
        assert_eq!(turn.point, DecisionPoint::NormalTurn);
        let (id, legal) = (turn.id, turn.legal.clone());
        assert_eq!(legal.len(), 2);
        assert!(run(&file, choices())
            .unwrap_err()
            .contains("ambiguous operation"));
        for (index, op) in legal.into_iter().enumerate() {
            let (actor, name, kind) = session.legal_operation_identity(id, &op)?;
            assert_eq!((actor, name), session.legal_operation_names(id, &op)?);
            assert_eq!((actor, name), (UnitId(0), "shared"));
            assert_eq!(kind, file.battle.allies[op.actor].actions[op.action].kind);
            assert!(session.legal_operation_identity(id + 1, &op).is_err());
            let mut branch = session.fork()?;
            branch.submit(id, Some(op))?;
            let BattleStep::Finished(result) = branch.advance()? else {
                panic!("expected end")
            };
            let mut steps = choices();
            steps["steps"][1]["choice"]["action_kind"] = json!(kind);
            let report = run(&file, steps)?;
            assert_eq!(
                report["steps"][1]["legal"][index]["action_kind"],
                json!(kind)
            );
            assert_eq!(report["steps"][1]["choice"]["action_kind"], json!(kind));
            assert_eq!(report["units"][1]["hp"], state(result, UnitId(1)).hp);
            assert_eq!(report["ally_skill_points"], result.ally_skill_points);
        }
    }
    Ok(())
}

#[test]
fn replay_applies_a_supplied_kind_even_when_only_one_operation_is_legal() {
    let mut file = duplicate_actions(false);
    file.battle.ally_skill_points.initial = 0;
    let mut steps = choices();
    let untyped = run(&file, steps.clone()).unwrap();
    assert_eq!(untyped["units"][1]["hp"], 990.);
    assert!(untyped["steps"][1]["legal"][0].get("action_kind").is_none());
    steps["steps"][1]["choice"]["action_kind"] = json!("skill");
    let error = run(&file, steps.clone()).unwrap_err();
    assert!(
        error.contains("illegal operation") && error.contains("shared"),
        "{error}"
    );
    file.battle.ally_skill_points.initial = 1;
    let skill = file.battle.allies[0].actions[1].clone();
    file.battle.allies[0].actions.push(skill);
    let error = run(&file, steps).unwrap_err();
    assert!(error.contains("ambiguous operation"), "{error}");
}

#[test]
fn replay_rejects_unused_or_invalid_kind_fields() {
    for (index, value) in [(0, json!("skill")), (1, Value::Null), (1, json!("skil"))] {
        let mut steps = choices();
        steps["steps"][index]["choice"]["action_kind"] = value;
        assert!(serde_json::from_value::<ReplayScript>(steps).is_err());
    }
}

/// 直接解析与先读成 JSON 对象再装配时，都要检查无参数标签的其余字段。
#[test]
fn no_argument_variants_reject_misplaced_fields_at_any_depth() {
    use battle_core::{elements::DamageElement, expression::Expression};
    use serde::{de::DeserializeOwned, Serialize};

    fn check<T: DeserializeOwned + Serialize>(example: T, key: &str) {
        let mut value = serde_json::to_value(example).unwrap();
        let restored: T = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(restored).unwrap(), value);
        value[key] = Value::Null;
        let bytes = serde_json::to_vec(&value).unwrap();
        for result in [
            serde_json::from_slice::<T>(&bytes),
            serde_json::from_value(value),
        ] {
            let Err(error) = result else {
                panic!("accepted unexpected {key}")
            };
            assert!(error.to_string().contains(key), "{error}");
        }
    }
    check(Effect::AttackFinish, "target");
    check(Condition::CopiedAction, "action");
    check(Expression::MaxHp, "unit");
    check(DamageElement::RandomAll, "element");

    let mut s = duplicate_actions(false).battle;
    s.allies[0].actions[0].effects = vec![Effect::Conditional {
        condition: Condition::CopiedAction,
        then_effects: vec![Effect::AttackFinish],
        else_effects: vec![],
    }];
    let mut input = serde_json::to_value(s).unwrap();
    let nested = &mut input["allies"][0]["actions"][0]["effects"][0];
    nested["then_effects"][0]["target"] = json!("self_unit");
    let error = ScenarioFile::from_slice(&serde_json::to_vec(&input).unwrap()).unwrap_err();
    assert!(error.contains("target"), "{error}");
}
