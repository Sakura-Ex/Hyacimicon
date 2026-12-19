//! 严格回放按伤害段指定元素，实际伤害仍由面板与受击者抗性决定。
use super::{damage_events, draw, input, normal_script, run, skip, target};
use battle_core::{
    diagnostics::ScenarioFile,
    elements::{DamageElement, Element, ElementProfile},
    expression::Expression,
    model::*,
};
use serde_json::{json, Value};

fn element(name: &str) -> Value {
    draw(
        Some(1),
        "strike",
        json!({"kind":"damage_element", "element":name}),
    )
}

fn hit(element: DamageElement) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element,
        attack_type: AttackType::Direct,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut s = input(effects);
    for id in ["hero", "left", "right"] {
        let mut panel = ElementProfile {
            damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
            resistance: Element::ALL.map(|e| (e, 0.)).into(),
        };
        if id == "hero" {
            panel.damage_bonus.insert(Element::Fire, 1.);
        }
        if id == "right" {
            panel.resistance.insert(Element::Ice, 0.5);
        }
        s.mechanics.element_profiles.insert(id.into(), panel);
    }
    s
}

#[test]
fn draws_once_per_dynamic_segment_across_all_targets_and_skips_fixed_elements() {
    let battle = scene(vec![
        hit(DamageElement::Fixed {
            element: Element::Wind,
        }),
        Effect::DynamicElementalDamage {
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 1. },
            flat: Expression::Constant { value: 0. },
            hits: 2,
            element: DamageElement::RandomAll,
            attack_type: AttackType::Direct,
            can_crit: false,
            target: Target::AllEnemies,
        },
    ]);
    let outcomes = vec![element("fire"), element("ice")];
    for seed in [7, 42] {
        let report = run(&battle, normal_script(None, outcomes.clone()), seed).unwrap();
        assert_eq!(report["random_outcomes"], json!(outcomes));
        assert_eq!(
            damage_events(&report),
            [
                ("left", 10., false),
                ("right", 10., false),
                ("left", 20., false),
                ("right", 20., false),
                ("left", 10., false),
                ("right", 5., false),
            ]
        );
    }
}

#[test]
fn requires_exactly_one_typed_element_from_the_executing_step_actor_and_action() {
    let battle = scene(vec![hit(DamageElement::RandomAll)]);
    let check = |draws| run(&battle, normal_script(None, draws), 42);
    for name in [
        "physical",
        "fire",
        "ice",
        "thunder",
        "wind",
        "quantum",
        "imaginary",
    ] {
        let report = check(vec![element(name)]).unwrap();
        let kind = format!("damage_element_{name}");
        assert!(report["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == kind));
    }
    assert!(check(vec![])
        .unwrap_err()
        .contains("script step 1, decision 1: missing random outcome 0: damage_element"));
    assert!(check(vec![element("fire"), element("wind")])
        .unwrap_err()
        .contains("unused random outcome 1"));
    let mut late = element("wind");
    late["step"] = json!(2);
    assert!(check(vec![late])
        .unwrap_err()
        .contains("next record is for step Some(2)"));
    let mut wrong_actor = element("wind");
    wrong_actor["actor"] = json!("other");
    let mut wrong_action = element("wind");
    wrong_action["action"] = json!("other");
    for invalid in [wrong_actor, wrong_action, target("uniform_enemy", "left")] {
        let error = check(vec![invalid]).unwrap_err();
        assert!(
            error.contains("random outcome 0 mismatch: expected damage_element"),
            "{error}"
        );
    }
    for (result, reason) in [
        (
            json!({"kind":"damage_element","element":"stone"}),
            "unknown variant",
        ),
        (json!({"kind":"damage_element","element":1}), "invalid type"),
        (
            json!({"kind":"damage_element","element":{"fire":null}}),
            "invalid type",
        ),
        (json!({"kind":"damage_element"}), "missing field"),
        (
            json!({"kind":"damage_element","element":"wind","target":"left"}),
            "unknown field",
        ),
    ] {
        let error = check(vec![draw(Some(1), "strike", result)]).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn seeded_elements_use_the_existing_stream_but_recordings_require_a_unique_actor() {
    let mut battle = scene(vec![hit(DamageElement::RandomAll)]);
    battle.allies.push(crate::common::unit("hero", 1.));
    let strict = normal_script(None, vec![element("fire")]);
    let error = run(&battle, strict, 42).unwrap_err();
    assert!(
        error.contains("ambiguous recorded actor \"hero\""),
        "{error}"
    );

    let mut seeded = normal_script(None, vec![]);
    seeded.as_object_mut().unwrap().remove("random_outcomes");
    // 原元素流的种子 42 首次抽到火，攻击 10、火增伤 100%。
    let report = run(&battle, seeded, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [("left", 20., false), ("right", 20., false)]
    );
    assert!(report.get("random_outcomes").is_none());
}

#[test]
fn anaxa_additional_damage_consumes_retarget_then_element_then_critical() {
    let mut battle = ScenarioFile::from_slice(include_bytes!(
        "../../../examples/anaxa-s2-full-battle.json"
    ))
    .unwrap()
    .battle;
    // 缩短到一次战技，预置到下次施放达到五层。两个敌人均在五段伤害后存活。
    battle.max_actions = 1;
    let values = battle.mechanics.dynamic_values.get_mut("anaxa").unwrap();
    values.insert("Skill_Count".into(), 1.);
    values.insert("GridFight_S2_Current_MagicLayer".into(), 4.);
    let record =
        |result: Value| json!({"step":1,"actor":"anaxa","action":"140502_skill","result":result});
    // 第二段只剩一个未选目标，前两段各记录一次暴击判定。第三段起恢复全体随机。
    let mut draws = vec![
        record(json!({"kind":"critical","target":"enemy_1","critical":false})),
        record(json!({"kind":"critical","target":"enemy_2","critical":false})),
    ];
    for target in ["enemy_1", "enemy_2", "enemy_1"] {
        draws.push(record(json!({"kind":"uniform_enemy","target":target})));
        draws.push(record(
            json!({"kind":"critical","target":target,"critical":false}),
        ));
    }
    draws.extend([
        record(json!({"kind":"hit_retarget","target":"enemy_2"})),
        record(json!({"kind":"damage_element","element":"quantum"})),
        record(json!({"kind":"critical","target":"enemy_2","critical":true})),
    ]);
    let script = |records| {
        json!({
            "schema_version":1,
            "steps":[skip(), {"point":"normal_turn","choice":{"kind":"action","actor":"anaxa","action":"140502_skill","target":"enemy_1"}}],
            "random_outcomes":records
        })
    };
    let report = run(&battle, script(draws.clone()), 42).unwrap();
    let hits = damage_events(&report);
    assert_eq!(hits.len(), 6);
    assert_eq!((hits[5].0, hits[5].2), ("enemy_2", true));
    crate::common::close(hits[5].1, 600. * 0.7 * 1.3 * 0.9 * 0.3 * 2.1);
    let selected: Vec<_> = report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["kind"].as_str().unwrap().strip_prefix("damage_element_"))
        .collect();
    assert_eq!(
        selected,
        ["wind", "wind", "wind", "wind", "wind", "quantum"]
    );
    for (index, expected) in [(8, "hit_retarget"), (9, "damage_element")] {
        let mut wrong = draws.clone();
        wrong.swap(index, index + 1);
        let error = run(&battle, script(wrong), 42).unwrap_err();
        assert!(
            error.contains(&format!(
                "random outcome {index} mismatch: expected {expected}"
            )),
            "{error}"
        );
    }
}

#[test]
fn anaxa_replays_both_skills_and_their_additional_hits_before_one_ally_follow_up() {
    use super::{action, damage, trigger, unit};

    let mut s = ScenarioFile::from_slice(include_bytes!(
        "../../../examples/anaxa-s2-full-battle.json"
    ))
    .unwrap()
    .battle;
    s.max_actions = 3;
    s.allies[0].stats.crit_rate = 0.;
    // 预置到首次战技升至五层，开场施加揭秘。两次战技均触发一次附伤。
    let values = s.mechanics.dynamic_values.get_mut("anaxa").unwrap();
    values.insert("Skill_Count".into(), 1.);
    values.insert("GridFight_S2_Current_MagicLayer".into(), 4.);
    let mut ally = unit("hero", 1.);
    ally.initial_energy = 30.;
    ally.actions.push(Action {
        kind: ActionKind::FollowUp,
        energy_cost: 10.,
        ..action("chase", vec![damage(10., Target::AbilityTarget)])
    });
    s.allies.push(ally);
    // 两个监听器均只触发一次，首次攻击收尾登记追击，额外战技不再登记。
    s.mechanics.triggers.extend([
        trigger(
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "sublimation_disclosure".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllEnemies,
            }],
        ),
        trigger(
            BattleEvent::AfterAttack,
            vec![Effect::RequestFollowUpOnAllyAttack {
                action: "chase".into(),
            }],
        ),
    ]);

    // 手选 2 号，次段只有 1 号尚未命中。末段和附伤都选 1 号，使其血量更低。
    let mut draws = Vec::new();
    for (step, element) in [(1, "quantum"), (2, "ice")] {
        let record = |result: Value| json!({"step":step,"actor":"anaxa","action":"140502_skill","result":result});
        for target in ["enemy_1", "enemy_2", "enemy_1"] {
            draws.push(record(json!({"kind":"uniform_enemy","target":target})));
        }
        draws.push(record(json!({"kind":"hit_retarget","target":"enemy_1"})));
        draws.push(record(json!({"kind":"damage_element","element":element})));
    }
    let after = |energy, ally| {
        json!({"ally_skill_points":2, "units":[
            {"id":"anaxa","energy":energy}, {"id":"hero","energy":ally}
        ]})
    };
    let script = json!({
        "schema_version":1, "expect_opening":{"ally_skill_points":3},
        "steps":[
            skip(),
            {"point":"normal_turn","choice":{
                "kind":"action","actor":"anaxa","action":"140502_skill","target":"enemy_2"
            }, "expect_after":after(30, 30)},
            {"point":"insert","choice":{"kind":"skip"},"expect_after":after(60, 30)},
            skip()
        ],
        "random_outcomes":draws,
        "expect_result":{"actions":3,"state":after(60, 20)}
    });
    let report = run(&s, script, 42).unwrap();
    let events = report["events"].as_array().unwrap();
    let fields = |kind: &str, field: &str| {
        events
            .iter()
            .filter(|e| e["kind"] == kind)
            .map(|e| e[field].as_str().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(fields("request_queued", "actor"), ["anaxa", "hero"]);
    assert_eq!(fields("action", "actor"), ["anaxa", "anaxa", "hero"]);
    assert_eq!(
        fields("action", "action"),
        ["140502_skill", "140502_skill", "chase"]
    );
    assert_eq!(fields("action", "target"), ["enemy_2"; 3]);
    let mut targets = [
        "enemy_2", "enemy_1", "enemy_1", "enemy_2", "enemy_1", "enemy_1",
    ]
    .repeat(2);
    targets.push("enemy_2");
    assert_eq!(fields("damage", "target"), targets);
    // 战技附伤分类为 pursued，队友的独立追击使用普通直伤。
    let mut kinds = ["direct", "direct", "direct", "direct", "direct", "pursued"].repeat(2);
    kinds.push("direct");
    assert_eq!(fields("damage", "attack_type"), kinds);
}
