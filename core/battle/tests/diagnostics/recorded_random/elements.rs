//! 严格回放按伤害段指定元素，实际伤害仍由面板与受击者抗性决定。
use super::{damage_events, draw, input_with_allies, normal_script, run, skip, target};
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

fn scene(effects: Vec<Effect>, teammates: Vec<Unit>) -> Scenario {
    let mut s = input_with_allies(effects, teammates);
    for unit in s.allies.iter().chain(&s.waves[0]) {
        let id = unit.id;
        let mut panel = ElementProfile {
            damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
            resistance: Element::ALL.map(|e| (e, 0.)).into(),
        };
        if id == s.allies[0].id {
            panel.damage_bonus.insert(Element::Fire, 1.);
        }
        if id == s.waves[0][1].id {
            panel.resistance.insert(Element::Ice, 0.5);
        }
        s.mechanics.element_profiles.insert(id, panel);
    }
    s
}

#[test]
fn draws_once_per_dynamic_segment_across_all_targets_and_skips_fixed_elements() {
    let battle = scene(
        vec![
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
        ],
        vec![],
    );
    let outcomes = vec![element("fire"), element("ice")];
    for seed in [7, 42] {
        let report = run(&battle, normal_script(None, outcomes.clone()), seed).unwrap();
        assert_eq!(report["random_outcomes"], json!(outcomes));
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(1), 10., false),
                (UnitId(2), 10., false),
                (UnitId(1), 20., false),
                (UnitId(2), 20., false),
                (UnitId(1), 10., false),
                (UnitId(2), 5., false),
            ]
        );
    }
}

#[test]
fn requires_exactly_one_typed_element_from_the_executing_step_actor_and_action() {
    let battle = scene(vec![hit(DamageElement::RandomAll)], vec![]);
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
    wrong_actor["actor"] = json!(1);
    let mut wrong_action = element("wind");
    wrong_action["action"] = json!("other");
    for invalid in [
        wrong_actor,
        wrong_action,
        target("uniform_enemy", UnitId(1)),
    ] {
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
            json!({"kind":"damage_element","element":"wind","target":1}),
            "unknown field",
        ),
    ] {
        let error = check(vec![draw(Some(1), "strike", result)]).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn seeded_and_recorded_elements_identify_the_executing_instance() {
    let battle = scene(
        vec![hit(DamageElement::RandomAll)],
        vec![crate::common::unit(UnitId(1), 1.)],
    );
    let mut strict = normal_script(None, vec![element("fire")]);
    let recorded = run(&battle, strict.clone(), 42).unwrap();
    assert_eq!(
        damage_events(&recorded),
        [(UnitId(2), 20., false), (UnitId(3), 20., false)]
    );
    strict["random_outcomes"][0]["actor"] = json!(1);
    let error = run(&battle, strict, 42).unwrap_err();
    assert!(error.contains("random outcome 0 mismatch"), "{error}");

    let mut seeded = normal_script(None, vec![]);
    seeded.as_object_mut().unwrap().remove("random_outcomes");
    // 原元素流的种子 42 首次抽到火，攻击 10、火增伤 100%。
    let report = run(&battle, seeded, 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [(UnitId(2), 20., false), (UnitId(3), 20., false)]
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
    let values = battle.mechanics.dynamic_values.get_mut(&UnitId(0)).unwrap();
    values.insert("Skill_Count".into(), 1.);
    values.insert("GridFight_S2_Current_MagicLayer".into(), 4.);
    let record =
        |result: Value| json!({"step":1,"actor":0,"action":"140502_skill","result":result});
    // 第二段只剩一个未选目标，前两段各记录一次暴击判定。第三段起恢复全体随机。
    let mut draws = vec![
        record(json!({"kind":"critical","target":1,"critical":false})),
        record(json!({"kind":"critical","target":2,"critical":false})),
    ];
    for target in [1, 2, 1] {
        draws.push(record(json!({"kind":"uniform_enemy","target":target})));
        draws.push(record(
            json!({"kind":"critical","target":target,"critical":false}),
        ));
    }
    draws.extend([
        record(json!({"kind":"hit_retarget","target":2})),
        record(json!({"kind":"damage_element","element":"quantum"})),
        record(json!({"kind":"critical","target":2,"critical":true})),
    ]);
    let script = |records| {
        json!({
            "schema_version":1,
            "steps":[skip(), {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"140502_skill","target":1}}],
            "random_outcomes":records
        })
    };
    let report = run(&battle, script(draws.clone()), 42).unwrap();
    let hits = damage_events(&report);
    assert_eq!(hits.len(), 6);
    assert_eq!((hits[5].0, hits[5].2), (UnitId(2), true));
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
    use super::{action, damage, unit};

    let mut s = ScenarioFile::from_slice(include_bytes!(
        "../../../examples/anaxa-s2-full-battle.json"
    ))
    .unwrap()
    .battle;
    s.max_actions = 3;
    s.allies[0].stats.crit_rate = 0.;
    // 预置到首次战技升至五层，开场施加揭秘。两次战技均触发一次附伤。
    let values = s.mechanics.dynamic_values.get_mut(&UnitId(0)).unwrap();
    values.insert("Skill_Count".into(), 1.);
    values.insert("GridFight_S2_Current_MagicLayer".into(), 4.);
    let mut ally = unit(UnitId(1), 1.);
    ally.initial_energy = 30.;
    ally.actions.push(Action {
        kind: ActionKind::FollowUp,
        energy_cost: 10.,
        ..action("chase", vec![damage(10., Target::AbilityTarget)])
    });
    s.allies.push(ally);
    // 加入队友后敌人整体后移一位，倒序搬移面板和弱点以免覆盖下一位的规则。
    for enemy in s.waves.iter_mut().flatten().rev() {
        let old = enemy.id;
        enemy.id = UnitId(old.index() + 1);
        let profile = s.mechanics.element_profiles.remove(&old).unwrap();
        let weaknesses = s.mechanics.natural_weaknesses.remove(&old).unwrap();
        s.mechanics.element_profiles.insert(enemy.id, profile);
        s.mechanics.natural_weaknesses.insert(enemy.id, weaknesses);
    }
    // 两个监听器均只触发一次，首次攻击收尾登记追击，额外战技不再登记。
    let assist = |event, effects| Trigger {
        uses: 1,
        ..Trigger::new(UnitId(1), event, effects)
    };
    s.mechanics.triggers.extend([
        assist(
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "sublimation_disclosure".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllEnemies,
            }],
        ),
        assist(
            BattleEvent::AfterAttack,
            vec![Effect::RequestFollowUpOnAllyAttack {
                action: "chase".into(),
            }],
        ),
    ]);

    // 手选第二名敌人，次段只有首名敌人尚未命中。末段和附伤也选首名敌人。
    let mut draws = Vec::new();
    for (step, element) in [(1, "quantum"), (2, "ice")] {
        let record =
            |result: Value| json!({"step":step,"actor":0,"action":"140502_skill","result":result});
        for target in [2, 3, 2] {
            draws.push(record(json!({"kind":"uniform_enemy","target":target})));
        }
        draws.push(record(json!({"kind":"hit_retarget","target":2})));
        draws.push(record(json!({"kind":"damage_element","element":element})));
    }
    let after = |energy, ally| {
        json!({"ally_skill_points":2, "units":[
            {"id":0,"energy":energy}, {"id":1,"energy":ally}
        ]})
    };
    let script = json!({
        "schema_version":1, "expect_opening":{"ally_skill_points":3},
        "steps":[
            skip(),
            {"point":"normal_turn","choice":{
                "kind":"action","actor":0,"action":"140502_skill","target":3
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
            .map(|e| e[field].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(fields("request_queued", "actor"), [0, 1]);
    assert_eq!(fields("action", "actor"), [0, 0, 1]);
    assert_eq!(
        fields("action", "action"),
        ["140502_skill", "140502_skill", "chase"]
    );
    assert_eq!(fields("action", "target"), [3; 3]);
    let mut targets = [3, 2, 2, 3, 2, 2].repeat(2);
    targets.push(3);
    assert_eq!(fields("damage", "target"), targets);
    // 战技附伤分类为 pursued，队友的独立追击使用普通直伤。
    let mut kinds = ["direct", "direct", "direct", "direct", "direct", "pursued"].repeat(2);
    kinds.push("direct");
    assert_eq!(fields("damage", "attack_type"), kinds);
}

#[test]
fn revival_stops_element_and_target_draws_before_the_next_segment() -> Result<(), String> {
    let mut battle = scene(
        vec![
            Effect::DynamicElementalDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 1. },
                flat: Expression::Constant { value: 0. },
                hits: 2,
                element: DamageElement::RandomAll,
                attack_type: AttackType::Direct,
                can_crit: false,
                target: Target::EnemyRandomUniform,
            },
            hit(DamageElement::RandomAll),
        ],
        vec![],
    );
    battle.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    battle.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    battle.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            UnitId(0),
            BattleEvent::AttackSegmentEnd,
            vec![Effect::ForceDefeatSelf],
        )
    });
    let outcomes = vec![element("fire"), target("uniform_enemy", UnitId(1))];
    let report = run(&battle, normal_script(None, outcomes.clone()), 42)?;
    assert_eq!(report["random_outcomes"], json!(outcomes));
    assert_eq!(damage_events(&report), [(UnitId(1), 20., false)]);
    Ok(())
}
