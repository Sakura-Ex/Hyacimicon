//! 合成内容，所有数值仅用于验证装配边界，不代表实机规则。
use crate::common::*;
use battle_core::{
    assembly::*,
    decision::DecisionPoint,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::{instances::InstanceSource, ActionKind, Condition},
    model::{
        priority, Action, BattleEvent, BattlePosition, BattleRow, Effect, Scenario, Target, Trigger,
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const HERO: Identity = Identity {
    base_id: 10,
    path: Some(BattlePath::Harmony),
};

mod cone;
mod hero;

const CHARACTER: CharacterRegistration = CharacterRegistration {
    id: 101,
    identity: HERO,
    install: hero::install,
};
const CONE: LightConeRegistration = LightConeRegistration {
    id: 201,
    path: BattlePath::Harmony,
    install: cone::install,
};

fn wearer(owner: &str) -> UnitBuild<'_> {
    UnitBuild {
        owner,
        character: CharacterSource::Registered(101),
        light_cone: Some(LightConeBuild {
            id: 201,
            superimposition: 3,
        }),
    }
}

fn template() -> Scenario {
    let mut s = scenario(
        vec![unit("a", 120.), unit("b", 100.)],
        vec![vec![unit("enemy", 80.)]],
    );
    for u in &mut s.allies {
        u.actions.clear();
    }
    s.max_actions = 1;
    s
}

#[test]
fn assemble_then_simulate_without_runtime_catalog() {
    let input = template();
    let mut b = wearer("b");
    b.light_cone = None;
    let built = BattleCatalog::new(&[CHARACTER], &[CONE])
        .unwrap()
        .builder(&input)
        .unit(b)
        .unit(wearer("a"))
        .build()
        .unwrap();
    assert!(input.allies[0].actions.is_empty());
    assert!(input.mechanics.triggers_by_priority().next().is_none());
    assert_eq!(built.mechanics.dynamic_values["a"].len(), 3);
    let result = simulate(&built, 42).unwrap();
    close(state(&result, "a").energy, 6.);
    close(state(&result, "b").energy, 0.);
    close(state(&result, "enemy").hp, 880.);
    #[cfg(feature = "diagnostics")]
    {
        let encoded = serde_json::to_string(&built).unwrap();
        let decoded: Scenario = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.instances(), built.instances());
        let replay = simulate(&decoded, 42).unwrap();
        close(state(&replay, "enemy").hp, 880.);
        close(state(&replay, "a").energy, 6.);
    }
}

#[test]
fn handwritten_units_need_no_character_registry_and_share_no_state() {
    let input = scenario(
        vec![unit("a", 120.), unit("b", 100.)],
        vec![vec![unit("enemy", 80.)]],
    );
    let mut a = wearer("a");
    a.character = CharacterSource::Handwritten(HERO);
    let mut b = a;
    b.owner = "b";
    b.light_cone.as_mut().unwrap().superimposition = 5;
    let definitions = [CONE];
    let catalog = BattleCatalog::new(&[], &definitions).unwrap();
    let built = catalog.assemble(&input, &[b, a]).unwrap();
    assert!(catalog.assemble(&built, &[a, b]).is_err());
    assert_eq!(
        built
            .mechanics
            .triggers_by_priority()
            .map(|t| t.owner.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(built.mechanics.modifier_definitions.len(), 2);
    let table = built.instances();
    let cones: Vec<_> = table.light_cones().collect();
    assert_eq!(cones.len(), 2);
    assert_ne!(cones[0].0, cones[1].0);
    for ((id, item), (owner, rank)) in cones.into_iter().zip([("a", 3), ("b", 5)]) {
        assert!(std::ptr::eq(
            catalog.light_cone(item.definition_id).unwrap(),
            &definitions[0]
        ));
        assert_eq!(item.superimposition, rank);
        assert!(item.active);
        assert_eq!(table.character(item.owner).unwrap().owner, owner);
        assert_eq!(table.equipped(item.owner).unwrap().0, id);
        assert!(table.character(item.owner).unwrap().definition_id.is_none());
        let key = table
            .modifier_id(InstanceSource::LightCone(id), "bonus")
            .unwrap();
        assert!(built.mechanics.modifier_definitions.contains_key(&key));
    }
    let result = simulate(&built, 1).unwrap();
    close(state(&result, "a").energy, 6.);
    close(state(&result, "b").energy, 10.);
}

#[test]
fn mismatched_and_back_row_skip_only_the_passive() {
    let mut input = template();
    input.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
    ];
    let other = CharacterRegistration {
        id: 102,
        identity: Identity {
            path: Some(BattlePath::Hunt),
            ..HERO
        },
        install: hero::install,
    };
    let mut a = wearer("a");
    a.character = CharacterSource::Registered(102);
    let built = BattleCatalog::new(&[CHARACTER, other], &[CONE])
        .unwrap()
        .assemble(&input, &[a, wearer("b")])
        .unwrap();
    assert!(built.mechanics.triggers_by_priority().next().is_none());
    assert_eq!(built.instances().light_cones().count(), 2);
    assert!(built
        .instances()
        .light_cones()
        .all(|(_, item)| !item.active));
    assert!(built.allies.iter().all(|u| u.actions[0].id == "hit"));
}

#[test]
fn invalid_inputs_do_not_silently_drop_rules() {
    assert!(BattleCatalog::new(&[CHARACTER, CHARACTER], &[]).is_err());
    assert!(BattleCatalog::new(&[], &[CONE, CONE]).is_err());
    let input = template();
    let catalog = BattleCatalog::new(&[CHARACTER], &[CONE]).unwrap();
    let a = wearer("a");
    let mut b = wearer("b");
    assert!(catalog.assemble(&input, &[a, a]).is_err());
    assert!(catalog.assemble(&input, &[a]).is_err());
    assert!(catalog.assemble(&input, &[a, b, wearer("ghost")]).is_err());
    for rank in [0, 6] {
        b.light_cone.as_mut().unwrap().superimposition = rank;
        assert!(catalog
            .assemble(&input, &[a, b])
            .unwrap_err()
            .contains("superimposition"));
    }
    b.light_cone = Some(LightConeBuild {
        id: 999,
        superimposition: 1,
    });
    assert!(catalog
        .assemble(&input, &[a, b])
        .unwrap_err()
        .contains("unknown light cone"));
}

#[test]
fn failed_binding_leaves_template_reusable() {
    let bad = LightConeRegistration {
        install: |s, _| {
            s.variable("partial", 1.)?;
            s.add_trigger_at(0, Trigger::new("wrong", BattleEvent::BattleStart, vec![]))
        },
        ..CONE
    };
    let input = template();
    let builds = [wearer("a"), wearer("b")];
    let err = BattleCatalog::new(&[CHARACTER], &[bad])
        .unwrap()
        .assemble(&input, &builds)
        .unwrap_err();
    assert!(err.contains("trigger owner"));
    assert!(input.mechanics.dynamic_values.is_empty());
    BattleCatalog::new(&[CHARACTER], &[CONE])
        .unwrap()
        .assemble(&input, &builds)
        .unwrap();
}

#[test]
fn character_only_skips_roster_slots_and_rejects_action_overwrites() {
    let mut input = template();
    input.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
    ];
    input.mechanics.roster_only.insert(1);
    let mut a = wearer("a");
    a.light_cone = None;
    let catalog = BattleCatalog::new(&[CHARACTER], &[]).unwrap();
    let built = catalog.assemble(&input, &[a]).unwrap();
    assert_eq!(built.allies[0].actions[0].id, "hit");
    assert!(built.allies[1].actions.is_empty());
    assert_eq!(built.instances().characters().count(), 1);
    assert_eq!(built.instances().light_cones().count(), 0);
    assert!(catalog
        .assemble(&built, &[a])
        .unwrap_err()
        .contains("already configured"));
}

#[test]
fn forks_share_equipment_and_isolate_live_counts() {
    let light_cone = LightConeRegistration {
        install: |s, _| {
            let key = s.variable("count", 0.)?;
            let mut trigger = Trigger::new(
                "",
                BattleEvent::ActionEnd,
                vec![Effect::Conditional {
                    condition: Condition::ActionKind {
                        kind: ActionKind::Skill,
                    },
                    then_effects: vec![key.set(Expression::Add {
                        left: Box::new(key.read()),
                        right: Box::new(Expression::Constant { value: 1. }),
                    })],
                    else_effects: vec![],
                }],
            );
            trigger.subject = Some(s.owner().into());
            s.add_trigger_at(0, trigger)
        },
        ..CONE
    };
    let scene = BattleCatalog::new(&[CHARACTER], &[light_cone])
        .unwrap()
        .assemble(&template(), &[wearer("b"), wearer("a")])
        .unwrap();
    let table = scene.instances();
    let (actor, a) = table.characters().next().unwrap();
    assert_eq!(a.owner, "a");
    assert_eq!(a.definition_id, Some(101));
    let (cone, _) = table.equipped(actor).unwrap();
    let (owner, key) = table
        .variable_key(InstanceSource::LightCone(cone), "count")
        .unwrap();
    let (_, character_key) = table
        .variable_key(InstanceSource::Character(actor), "count")
        .unwrap();
    assert_ne!(key, character_key);
    let mut root = BattleSession::new(&scene, 1).unwrap();
    let decision = loop {
        let BattleStep::Decision(d) = root.advance().unwrap() else {
            panic!("expected turn")
        };
        if d.point == DecisionPoint::NormalTurn {
            break d.clone();
        }
        let id = d.id;
        root.submit(id, None).unwrap();
    };
    for (index, expected) in [(1, 1.), (0, 0.)] {
        let mut branch = root.fork().unwrap();
        let op = decision
            .legal
            .iter()
            .find(|op| op.action == index)
            .unwrap()
            .clone();
        branch.submit(decision.id, Some(op)).unwrap();
        while let BattleStep::Decision(d) = branch.advance().unwrap() {
            let (id, op) = (d.id, d.legal.first().cloned());
            branch.submit(id, op).unwrap();
        }
        let result = branch.into_result().unwrap();
        let values = &state(&result, owner).dynamic_values;
        close(values[&key], expected);
        close(values[&character_key], 1.);
        close(values["character/101/recorded"], 1. + expected);
        close(state(&result, "b").dynamic_values[&key], 0.);
    }
    close(scene.mechanics.dynamic_values[owner][&key], 0.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn legacy_scenes_and_invalid_equipment_references() {
    let input = template();
    let raw = serde_json::to_value(&input).unwrap();
    assert!(raw["mechanics"].get("instances").is_none());
    let old: Scenario = serde_json::from_value(raw).unwrap();
    assert!(old.instances().is_empty());
    let built = BattleCatalog::new(&[CHARACTER], &[CONE])
        .unwrap()
        .assemble(&old, &[wearer("a"), wearer("b")])
        .unwrap();
    let encoded = serde_json::to_value(&built).unwrap();
    for (field, value) in [
        ("owner", serde_json::json!(0)),
        ("owner", serde_json::json!(42)),
        ("superimposition", serde_json::json!(6)),
        ("active", serde_json::json!(false)),
    ] {
        let mut bad = encoded.clone();
        bad["mechanics"]["instances"]["light_cones"][1][field] = value;
        let scene: Scenario = serde_json::from_value(bad).unwrap();
        assert!(simulate(&scene, 1).is_err(), "{field}");
    }
}

#[test]
fn duplicate_local_name_fails_without_changing_the_template() {
    let cone = LightConeRegistration {
        install: |s, _| {
            variables! { Extra { extra as "count" = 1.; } }
            s.variable("count", 0.)?;
            let _ = Extra::bind(s)?.extra;
            Ok(())
        },
        ..CONE
    };
    let input = template();
    let error = BattleCatalog::new(&[CHARACTER], &[cone])
        .unwrap()
        .assemble(&input, &[wearer("a"), wearer("b")])
        .unwrap_err();
    assert!(error.contains("duplicate variable lc/201/count"));
    assert!(input.mechanics.dynamic_values.is_empty());
}

#[test]
fn automatic_slots_are_independent_beyond_the_old_u8_limit() {
    let cone = LightConeRegistration {
        install: |s, _| {
            for n in 0..=256 {
                s.variable(&format!("counter_{n}"), f64::from(n))?;
            }
            Ok(())
        },
        ..CONE
    };
    let mut scene = BattleCatalog::new(&[CHARACTER], &[cone])
        .unwrap()
        .assemble(&template(), &[wearer("a"), wearer("b")])
        .unwrap();
    let (id, _) = scene.instances().light_cones().next().unwrap();
    let source = InstanceSource::LightCone(id);
    let first = scene
        .instances()
        .bound_variable(source, "counter_0")
        .unwrap();
    let last = scene
        .instances()
        .bound_variable(source, "counter_256")
        .unwrap();
    scene.allies[0].actions[0]
        .effects
        .push(first.set(last.read()));
    let result = simulate(&scene, 42).unwrap();
    close(state(&result, "a").dynamic_values["lc/201/counter_0"], 256.);
    close(state(&result, "b").dynamic_values["lc/201/counter_0"], 0.);
}

#[test]
fn named_and_bound_access_share_one_value() {
    let cone = LightConeRegistration {
        install: |s, _| {
            let key = s.variable("count", 2.)?;
            s.add_trigger_at(
                0,
                Trigger::new(
                    "",
                    BattleEvent::BattleStart,
                    vec![
                        Effect::SetDynamicValue {
                            key: "lc/201/count".into(),
                            value: Expression::Constant { value: 7. },
                            target: Target::SelfUnit,
                        },
                        Effect::DynamicEnergy {
                            amount: key.read(),
                            target: Target::SelfUnit,
                        },
                        key.set(Expression::Constant { value: 9. }),
                        Effect::DynamicEnergy {
                            amount: Expression::Variable {
                                key: "lc/201/count".into(),
                            },
                            target: Target::SelfUnit,
                        },
                    ],
                ),
            )
        },
        ..CONE
    };
    let scene = BattleCatalog::new(&[CHARACTER], &[cone])
        .unwrap()
        .assemble(&template(), &[wearer("a"), wearer("b")])
        .unwrap();
    let result = simulate(&scene, 42).unwrap();
    for owner in ["a", "b"] {
        close(state(&result, owner).energy, 16.);
        close(state(&result, owner).dynamic_values["lc/201/count"], 9.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_rejects_invalid_layout() {
    let scene = BattleCatalog::new(&[CHARACTER], &[CONE])
        .unwrap()
        .assemble(&template(), &[wearer("a"), wearer("b")])
        .unwrap();
    let mut encoded = serde_json::to_value(&scene).unwrap();
    let key = &mut encoded["mechanics"]["instances"]["variables"]["a"][2]["key"];
    assert!(key.get("local").is_none());
    key["local"] = serde_json::json!(255);
    let legacy: Scenario = serde_json::from_value(encoded.clone()).unwrap();
    close(state(&simulate(&legacy, 42).unwrap(), "a").energy, 6.);
    encoded["mechanics"]["instances"]["variables"]["a"][2]["key"]["slot"] = serde_json::json!(0);
    let invalid: Scenario = serde_json::from_value(encoded).unwrap();
    assert!(simulate(&invalid, 42)
        .unwrap_err()
        .contains("invalid variable binding"));
}

#[test]
fn recipient_can_read_the_caster_but_cannot_reuse_its_handle() {
    let mut scene = BattleCatalog::new(&[CHARACTER], &[CONE])
        .unwrap()
        .assemble(&template(), &[wearer("a"), wearer("b")])
        .unwrap();
    let (a, _) = scene.instances().characters().next().unwrap();
    let (cone, _) = scene.instances().equipped(a).unwrap();
    let key = scene
        .instances()
        .bound_variable(InstanceSource::LightCone(cone), "count")
        .unwrap();
    scene.allies[0].actions[0]
        .effects
        .push(Effect::SetDynamicValue {
            key: "observed".into(),
            value: key.read_from(Target::ActionCaster),
            target: Target::AbilityTarget,
        });
    let result = simulate(&scene, 42).unwrap();
    close(state(&result, "enemy").dynamic_values["observed"], 6.);

    scene.allies[1].actions[0]
        .effects
        .push(key.set(Expression::Constant { value: 8. }));
    scene.allies[1].stats.speed = 150.;
    assert!(simulate(&scene, 42)
        .unwrap_err()
        .contains("unbound variable"));
}

#[test]
fn declarations_are_enumerable_before_binding() {
    assert_eq!(hero::Variables::NAMES, ["count", "recorded"]);
    assert_eq!(hero::Variables::DEFINITIONS[0].initial, 1.);
    assert_eq!(hero::Variables::DEFINITIONS[1].initial, 0.);
    assert_eq!(cone::Variables::NAMES, ["count"]);
    assert_eq!(cone::Variables::definitions(5, 2)[0].initial, 10.);
}
