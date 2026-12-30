//! 开场请求进入变身后，用同一组动态条件对照自动、手动、分批和回放入口。
use super::*;
use battle_core::{
    diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    },
    engine::PreparedBattle,
};
use serde_json::json;

const SEED: u64 = 42;
const OWNER: UnitId = UnitId(0);
const FOE: UnitId = UnitId(1);

fn input(ultimate_first: bool, available: f64, field: ResourceField) -> ScenarioFile {
    let mut s = single_turn_form();
    s.max_actions = 2;
    // 普攻与变身终结技同名。开场脚本必须始终登记终结技。
    s.allies[0].actions[0] = action("enter", vec![damage(10., Target::AllEnemies)]);
    if ultimate_first {
        s.allies[0].actions.reverse();
    }
    s.mechanics.set_insert_action_priority(
        OWNER,
        RequestKind::Ultimate,
        "enter",
        InsertActionPriority::Normal,
    );
    s.mechanics.register_trigger(hook(
        OWNER,
        BattleEvent::BattleStart,
        Effect::Request {
            kind: RequestKind::Ultimate,
            action: Some("enter".into()),
            target: Target::SelfUnit,
        },
    ));
    let form = s.mechanics.transformations.get_mut(&OWNER).unwrap();
    form.turns = 2;
    form.enter_effects = vec![Effect::ChangeResource {
        resource: Resource::Punchlines,
        operation: ResourceOperation::Set,
        amount: Expression::Constant { value: available },
        on_result: vec![],
    }];
    form.entity_actions[0] = action("strike", vec![damage(50., Target::AllEnemies)]);
    form.entity_actions
        .push(action("fallback", vec![damage(2., Target::AllEnemies)]));
    form.actions.push(("fallback".into(), vec![]));
    let require = |field, comparison| {
        vec![Condition::Compare {
            left: Resource::Punchlines.read(field),
            comparison,
            right: Expression::Constant { value: 0. },
        }]
    };
    form.required
        .insert("strike".into(), require(field, Comparison::Greater));
    form.required.insert(
        "fallback".into(),
        require(ResourceField::Amount, Comparison::Equal),
    );
    ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap()
}

fn run(s: BattleSession<'_>) -> Result<BattleResult, String> {
    s.run_with_choices(&mut || false, &mut |point, legal| {
        if point == DecisionPoint::Insert {
            None
        } else {
            legal.first().cloned()
        }
    })
}

fn script(action: &str) -> ReplayScript {
    serde_json::from_value(json!({
        "schema_version":1,
        "steps":[
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"extra_turn","choice":{"kind":"action","actor":2,"action":action,"action_kind":"basic"}}
        ]
    })).unwrap()
}

#[test]
fn typed_request_and_form_checks_resolve_the_same_way_in_each_session() -> Result<(), String> {
    for ultimate_first in [false, true] {
        for (amount, action, hp) in [(0., "fallback", 998.), (7., "strike", 950.)] {
            let file = input(ultimate_first, amount, ResourceField::Amount);
            let start = PreparedBattle::new(&file.battle)?;
            let steps = script(action);
            let report = replay(&file, SEED, &steps)?;
            let auto = start.simulate(SEED)?;
            let manual = run(start.start(SEED)?)?;
            let player = run(start.start_player(SEED)?)?;
            for r in [&auto, &manual, &player, report.battle_result()] {
                assert_eq!(
                    (r.actions, state(r, OWNER).energy, state(r, FOE).hp),
                    (2, 0., hp)
                );
            }
        }
    }
    Ok(())
}

#[test]
fn invalid_resource_read_stops_before_any_session_can_choose_the_fallback() -> Result<(), String> {
    let file = input(false, 0., ResourceField::Maximum);
    let start = PreparedBattle::new(&file.battle)?;
    let steps = script("fallback");
    let batch = BatchRequest {
        trials: 2,
        seed: SEED,
    };
    for error in [
        start.simulate(SEED).unwrap_err(),
        run(start.start(SEED)?).unwrap_err(),
        run(start.start_player(SEED)?).unwrap_err(),
        replay(&file, SEED, &steps).unwrap_err(),
        run_batch(&file.battle, &batch, &mut || false).unwrap_err(),
    ] {
        assert!(error.contains("resource maximum"), "{error}");
    }
    Ok(())
}
