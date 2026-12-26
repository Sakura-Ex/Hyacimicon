//! 核对公开位置、场景预分配实例与战斗中新增实例之间的对应关系。
use super::{
    crit, damage_events, input, input_with_allies, normal_script, run, skip, strike, target,
};
use crate::common::{self, action, scenario, unit};
use battle_core::{
    diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    },
    model::*,
};
use serde_json::json;

#[test]
fn unit_fields_reject_decimal_strings_in_operations_checks_and_draws() {
    let mut valid = normal_script(
        Some(UnitId(1)),
        vec![crit(Some(1), "strike", UnitId(1), true)],
    );
    valid["expect_opening"] = json!({"units":[{"id":0}]});
    serde_json::from_value::<ReplayScript>(valid.clone()).unwrap();
    for path in [
        "/steps/1/choice/actor",
        "/steps/1/choice/target",
        "/random_outcomes/0/result/target",
        "/expect_opening/units/0/id",
    ] {
        let mut script = valid.clone();
        let field = script.pointer_mut(path).unwrap();
        *field = json!(field.to_string());
        let error = serde_json::from_value::<ReplayScript>(script).unwrap_err();
        assert!(
            error.to_string().contains("invalid type: string"),
            "{path} {error}"
        );
    }
    // 事件名允许字符串，建场时按独立来源校验，不能把 "0" 解析为单位 0。
    valid["random_outcomes"][0]["actor"] = json!("0");
    let error = run(
        &input(vec![strike(100., Target::AbilityTarget, true)]),
        valid,
        42,
    )
    .unwrap_err();
    assert!(error.contains("invalid random source"), "{error}");
}

#[test]
fn same_template_attackers_cannot_exchange_random_draws_or_operations() {
    let effect = strike(100.0, Target::EnemyRandomUniform, false);
    let mut twin = unit(UnitId(1), 100.0);
    twin.stats.crit_rate = 0.5;
    twin.actions = vec![action("strike", vec![effect.clone()])];
    let battle = input_with_allies(vec![effect], vec![twin]);
    let script = normal_script(None, vec![target("uniform_enemy", UnitId(2))]);
    let report = run(&battle, script.clone(), 42).unwrap();
    assert_eq!(damage_events(&report), [(UnitId(2), 100., false)]);
    assert_eq!(report["random_outcomes"][0]["actor"], 0);
    let mut wrong_draw = script.clone();
    wrong_draw["random_outcomes"][0]["actor"] = json!(1);
    let error = run(&battle, wrong_draw, 42).unwrap_err();
    assert!(error.contains("random outcome 0 mismatch"), "{error}");
    let mut wrong_choice = script;
    wrong_choice["steps"][1]["choice"]["actor"] = json!(1);
    let error = run(&battle, wrong_choice, 42).unwrap_err();
    assert!(error.contains("illegal operation"), "{error}");
}

#[test]
fn hidden_opening_draw_and_second_wave_target_keep_their_own_ids() {
    let mut battle = input(vec![strike(100., Target::AbilityTarget, true)]);
    battle.waves[0].truncate(1);
    battle.waves[0][0].initial_hp = 150.;
    battle
        .waves
        .push(vec![unit(UnitId(2), 1.), unit(UnitId(3), 1.)]);
    battle.max_actions = 2;
    battle.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "train".into(),
        stats: battle.allies[0].stats.clone(),
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("pass", vec![strike(100., Target::AllEnemies, true)])
        },
    });
    // 开场事件按独立名称记录，后续两波敌人都使用预分配的实例号。
    let mut opening = crit(Some(0), "pass", UnitId(1), true);
    opening["actor"] = json!("train");
    let mut script = json!({
        "schema_version":1,
        "steps":[skip(),skip(),{"point":"normal_turn","choice":{
            "kind":"action","actor":0,"action":"strike","target":3
        }}],
        "random_outcomes":[opening,crit(Some(2), "strike", UnitId(3), false)]
    });
    let report = run(&battle, script.clone(), 42).unwrap();
    assert_eq!(report["random_outcomes"], script["random_outcomes"]);
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 200., true), (UnitId(3), 100., false)]
    );
    let turn = &report["steps"][2];
    assert_eq!(turn["wave"], 2);
    let observed: Vec<UnitId> = turn["observation"]["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|unit| serde_json::from_value(unit["id"].clone()).unwrap())
        .collect();
    assert_eq!(observed, [UnitId(0), UnitId(1), UnitId(2), UnitId(3)]);
    // 即使 4 正好是内部临时槽，也只能用开场事件名指认这次抽取。
    for actor in [json!(2), json!(4)] {
        script["random_outcomes"][0]["actor"] = actor;
        let error = run(&battle, script.clone(), 42).unwrap_err();
        assert!(error.contains("random outcome 0 mismatch"), "{error}");
        assert!(
            error.contains(r#"expected critical from "train"/"pass""#),
            "{error}"
        );
    }
    for actor in [json!("other"), json!({"owner":0,"key":"train"})] {
        script["random_outcomes"][0]["actor"] = actor;
        let error = run(&battle, script.clone(), 42).unwrap_err();
        assert!(error.contains("invalid random source"), "{error}");
    }
    script["random_outcomes"][0]["actor"] = json!("train");
    for path in [
        "/random_outcomes/1/actor",
        "/random_outcomes/1/result/target",
    ] {
        let mut invalid = script.clone();
        *invalid.pointer_mut(path).unwrap() = json!(usize::MAX);
        let error = run(&battle, invalid, 42).unwrap_err();
        assert!(
            error.contains("random outcome 1") && error.contains("overflows"),
            "{path}: {error}"
        );
    }
}

fn resummon_scenario() -> Scenario {
    let mut owner = unit(UnitId(0), 200.);
    owner.actions = vec![action(
        "call",
        vec![Effect::SummonMemosprite { id: UnitId(3) }],
    )];
    let mut battle = scenario(
        vec![owner],
        vec![vec![unit(UnitId(1), 1.)], vec![unit(UnitId(2), 1.)]],
    );
    let mut mark = common::damage_mark(&mut battle, "sprite_mark", 0.1);
    if let Effect::AddModifier { target, .. } = &mut mark {
        *target = Target::AbilityTarget;
    }
    let mut sprite = unit(UnitId(3), 400.);
    sprite.stats.crit_rate = 0.5;
    sprite.actions = vec![action(
        "strike",
        vec![
            strike(100., Target::AbilityTarget, true),
            mark,
            Effect::DismissMemosprite { id: UnitId(3) },
        ],
    )];
    battle.mechanics.memosprites.push(Memosprite {
        owner: UnitId(0),
        unit: sprite,
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    battle.max_av = 130.;
    battle.max_actions = 4;
    battle
}

#[test]
fn resummoned_sprite_replays_its_new_id_across_a_gap_in_the_visible_roster() {
    let battle = resummon_scenario();
    // 第二波的 2 号尚未入场。两次出场的忆灵占据公开位置 2 和 3，实例分别是 3 和 4。
    let call =
        || json!({"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"call"}});
    let attack = |actor| {
        json!({"point":"normal_turn","choice":{
            "kind":"action","actor":actor,"action":"strike","target":1
        }})
    };
    let roll = |step, actor, critical| {
        json!({"step":step,"actor":actor,"action":"strike",
        "result":{"kind":"critical","target":1,"critical":critical}})
    };
    let script = json!({
        "schema_version":1,
        "steps":[skip(),call(),skip(),skip(),attack(3),skip(),skip(),call(),skip(),skip(),attack(4)],
        "random_outcomes":[roll(4,3,false),roll(10,4,true)],
        "expect_result":{"actions":4,"state":{"elapsed_av":125,"units":[
            {"id":1,"hp":700},{"id":3,"alive":false},{"id":4,"alive":false}
        ]}}
    });
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&battle).unwrap()).unwrap();
    let parsed = serde_json::from_value(script.clone()).unwrap();
    let replayed = replay(&file, 42, &parsed).unwrap();
    // 两次召唤留下同名标记，按施加时的实例区分来源。
    let victim = common::state(replayed.battle_result(), UnitId(1));
    let sources: Vec<EventId> = victim
        .modifiers
        .iter()
        .map(|state| state.source.clone())
        .collect();
    assert_eq!(sources, [UnitId(3), UnitId(4)].map(EventId::Unit));
    let report = serde_json::to_value(&replayed).unwrap();
    assert_eq!(report["random_outcomes"], script["random_outcomes"]);
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 100., false), (UnitId(1), 200., true)]
    );
    for (step, position, actor) in [(4usize, 2usize, 3), (10, 3, 4)] {
        let decision = &report["steps"][step];
        assert_eq!(decision["observation"]["units"][position]["id"], actor);
        assert_eq!(decision["legal"][0]["actor"], actor);
    }
    let mut stale = script.clone();
    stale["random_outcomes"][1]["actor"] = json!(3);
    let error = run(&battle, stale, 42).unwrap_err();
    assert!(error.contains("random outcome 1 mismatch"), "{error}");
    let mut stale = script;
    stale["steps"][10]["choice"]["actor"] = json!(3);
    let error = run(&battle, stale, 42).unwrap_err();
    assert!(error.contains("illegal operation 3/"), "{error}");
}

#[test]
fn hidden_event_preserves_resummoned_actor_selected_target_and_chance_target() {
    let mut battle = resummon_scenario();
    battle.max_actions = 7;
    battle.max_av = 180.;
    battle.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "train".into(),
        stats: battle.allies[0].stats.clone(),
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("pass", vec![strike(10., Target::AllEnemies, false)])
        },
    });
    let sprite = &mut battle.mechanics.memosprites[0].unit;
    sprite.actions[0].effects.insert(
        1,
        Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::Random,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::Chance {
                chance: Chance::Fixed(0.5),
                target: Target::ContextTarget,
                effects: vec![Effect::Energy {
                    amount: 3.,
                    target: Target::ContextTarget,
                }],
            }],
        },
    );
    let call = json!({"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"call"}});
    let attack = |actor| {
        json!({"point":"normal_turn","choice":{
            "kind":"action","actor":actor,"action":"strike","target":1
        }})
    };
    let draws = |step, actor| {
        [
            json!({"step":step,"actor":actor,"action":"strike",
            "result":{"kind":"critical","target":1,"critical":false}}),
            json!({"step":step,"actor":actor,"action":"strike",
            "result":{"kind":"formation","target":actor}}),
            json!({"step":step,"actor":actor,"action":"strike",
            "result":{"kind":"effect_chance","target":actor,"success":true}}),
        ]
    };
    // 开场事件占内部槽 4。两次重召的内部实例为 5、6，公开编号仍连续为 4、5。
    let mut script = json!({
        "schema_version":1,
        "steps":[skip(),skip(),call,skip(),skip(),attack(3),
                 skip(),skip(),call,skip(),skip(),attack(4),
                 skip(),skip(),call,skip(),skip(),attack(5)],
        "random_outcomes":([draws(5,3), draws(11,4), draws(17,5)].concat()),
        "expect_result":{"actions":7,"state":{"units":[
            {"id":1,"hp":690},{"id":4,"alive":false},{"id":5,"alive":false}
        ]}}
    });
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&battle).unwrap()).unwrap();
    let parsed = serde_json::from_value(script.clone()).unwrap();
    let replayed = replay(&file, 42, &parsed).unwrap();
    let report = serde_json::to_value(&replayed).unwrap();
    assert_eq!(report["random_outcomes"], script["random_outcomes"]);
    assert_eq!(report["steps"][11]["legal"][0]["actor"], 4);
    assert_eq!(report["steps"][11]["observation"]["units"][3]["id"], 4);
    let damage_actors: Vec<_> = report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "damage")
        .map(|e| &e["actor"])
        .collect();
    assert_eq!(json!(damage_actors), json!(["train", 3, 4, 5]));
    let mut stale = script.clone();
    stale["random_outcomes"][5]["result"]["target"] = json!(3);
    let error = run(&battle, stale, 42).unwrap_err();
    assert!(error.contains("random outcome 5 mismatch"), "{error}");
    assert!(
        error.contains(r#"from UnitId(4)/"strike" for UnitId(4)"#),
        "{error}"
    );
    script["random_outcomes"][7]["result"]["target"] = json!(4);
    let error = run(&battle, script, 42).unwrap_err();
    assert!(
        error.contains("illegal formation target 4 from UnitId(5)"),
        "{error}"
    );
    // 直接结算搬出状态，分步回放复用观测缓存。两条路径都应只导出公开实例号。
    let auto = battle_core::diagnostics::simulate(&battle, 42, true).unwrap();
    let sources = |result: &BattleResult| {
        common::state(result, UnitId(1))
            .modifiers
            .iter()
            .map(|state| state.source.clone())
            .collect::<Vec<EventId>>()
    };
    let reported = sources(replayed.battle_result());
    assert_eq!(sources(&auto), reported);
    assert_eq!(
        reported,
        [UnitId(3), UnitId(4), UnitId(5)].map(EventId::Unit)
    );
    assert_eq!(
        report["steps"][17]["observation"]["units"][1]["modifiers"][1]["source"],
        4
    );
    assert_eq!(report["units"][1]["modifiers"][2]["source"], 5);
}

#[test]
fn spawn_delay_draws_match_each_enemy_in_spawn_order() {
    let mut battle = input(vec![]);
    battle.max_av = 40.;
    battle.mechanics.enemy_spawn_delay_ratios = vec![0., 0.25];
    let birth = |actor, option| {
        json!({
            "actor":actor,"action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":option}
        })
    };
    let mut script = json!({
        "schema_version":1,"steps":[skip()],"random_outcomes":[birth(1,0),birth(2,1)]
    });
    let report = run(&battle, script.clone(), 42).unwrap();
    assert_eq!(report["random_outcomes"], script["random_outcomes"]);
    let delays: Vec<_> = report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "enemy_spawn_delay")
        .map(|e| {
            (
                serde_json::from_value::<UnitId>(e["actor"].clone()).unwrap(),
                e["amount"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(delays, [(UnitId(1), 10_000.), (UnitId(2), 12_500.)]);
    script["random_outcomes"].as_array_mut().unwrap().swap(0, 1);
    let error = run(&battle, script, 42).unwrap_err();
    assert!(
        error.contains("opening: random outcome 0 mismatch"),
        "{error}"
    );
}

#[test]
fn segment_replay_identifies_active_targets_and_rejects_the_queued_instance() {
    let mut battle = input(vec![
        strike(10., Target::AbilityTarget, false),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        strike(20., Target::AbilityTarget, false),
    ]);
    battle.waves[0].push(unit(UnitId(3), 1.));
    battle.mechanics.queue_capacity = Some(2);
    let mut script = normal_script(Some(UnitId(1)), vec![]);
    script["steps"].as_array_mut().unwrap().push(json!({
        "point":"segment_target","choice":{"kind":"action","actor":0,"action":"strike","target":2}
    }));
    let report = run(&battle, script.clone(), 42).unwrap();
    assert_eq!(
        report["steps"][2]["legal"][0]["primary_targets"],
        json!([1, 2])
    );
    assert_eq!(
        damage_events(&report),
        [(UnitId(1), 10., false), (UnitId(2), 20., false)]
    );
    script["steps"][2]["choice"]["target"] = json!(3);
    let error = run(&battle, script, 42).unwrap_err();
    assert!(
        error.contains("script step 2, decision 2: primary target 3 is not an active living enemy"),
        "{error}"
    );
}
