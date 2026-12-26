//! 人工被动验证整队装配和运行时归属。
use crate::common::*;
use battle_core::{
    content::*,
    engine::simulate,
    expression::Expression,
    model::*,
    variables::{VariableDefinition, VariableRegistrar},
};
const CONE: LightConeId = LightConeId::new(1).unwrap();
const A: RelicSetId = RelicSetId::new(1).unwrap();
const B: RelicSetId = RelicSetId::new(2).unwrap();
const C: RelicSetId = RelicSetId::new(3).unwrap();

fn trigger(owner: UnitId, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}
fn passive(setup: &mut UnitSetup<'_>, value: u8) -> Result<(), String> {
    let v = VariableDefinition {
        name: "stacks",
        initial: f64::from(value),
    }
    .bind(setup)?;
    setup.add_trigger_at(
        0,
        trigger(
            setup.owner(),
            vec![v.set(Expression::Add {
                left: v.read().into(),
                right: Expression::Constant { value: 10. }.into(),
            })],
        ),
    )
}
const fn rule(id: RelicSetId, kind: RelicKind) -> RelicSetRule {
    RelicSetRule {
        #[cfg(feature = "diagnostics")]
        name: "测试套装",
        id,
        kind,
        install: |s, b| {
            assert_eq!(s.source(), UnitSource::RelicSet(b.id));
            passive(s, b.pieces)
        },
    }
}
const CATALOG: UnitCatalog<'static> = UnitCatalog {
    light_cones: &[LightConeRule {
        #[cfg(feature = "diagnostics")]
        name: "测试光锥",
        id: CONE,
        target: LightConeTarget::Front(CharacterPath::Destruction),
        install: |s, b| {
            assert_eq!(s.source(), UnitSource::LightCone);
            assert!(!s.unit().actions.is_empty());
            passive(s, b.superimposition)
        },
    }],
    relic_sets: &[
        rule(A, RelicKind::Cavern),
        rule(B, RelicKind::Cavern),
        rule(C, RelicKind::Planar),
    ],
};
fn build(owner: UnitId, id: u32, rank: u8, sets: &[(RelicSetId, u8)]) -> UnitDefinition {
    let mut u = UnitDefinition::new(id, unit(owner, 100.).stats);
    u.light_cone = Some(LightConeBuild {
        id: CONE,
        superimposition: rank,
    });
    for (i, &(id, pieces)) in sets.iter().enumerate() {
        u.relic_sets[i] = Some(RelicSetBuild { id, pieces });
    }
    u
}
fn raw(allies: Vec<Unit>, enemy: UnitId) -> Scenario {
    let mut s = scenario(allies, vec![vec![unit(enemy, 1.)]]);
    s.max_actions = 1;
    s
}

#[test]
fn owners_and_sources_are_independent_in_battle() {
    let mut s = raw(
        vec![
            unit(UnitId(0), 100.),
            unit(UnitId(1), 100.),
            unit(UnitId(2), 100.),
        ],
        UnitId(3),
    );
    let builds = [
        (2, build(UnitId(2), 1205, 5, &[(C, 2), (A, 4)])),
        (0, build(UnitId(0), 1107, 1, &[(B, 2), (C, 2), (A, 2)])),
    ];
    s.install_units_with_fixed_allies(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
    assert_eq!(s.unit_definition(0).unwrap().character.id, 1107);
    assert!(s.unit_definition(1).is_none());
    assert_eq!(s.unit_definition(2).unwrap().relic_sets[0].unwrap().id, A);
    assert!(s.unit_definition(3).is_none());
    let result = simulate(&s, 42).unwrap();
    for (owner, cone, outer) in [(UnitId(0), 11., 12.), (UnitId(2), 15., 14.)] {
        let values = &state(&result, owner).dynamic_values;
        assert_eq!(values[&"cone.stacks".into()], cone);
        assert_eq!(values[&"relic.1.stacks".into()], outer);
        assert_eq!(values[&"relic.3.stacks".into()], 12.);
        assert_eq!(
            values.get(&"relic.2.stacks".into()).copied(),
            (owner == UnitId(0)).then_some(12.)
        );
    }
    assert!(s
        .install_units_with_fixed_allies(&builds, TeamBuild::default(), CATALOG)
        .is_err());
}

#[test]
fn inactive_sources_keep_metadata() {
    let mut s = raw(vec![], UnitId(1));
    let b = build(UnitId(0), 1313, 2, &[]);
    s.install_units(std::slice::from_ref(&b), TeamBuild::default(), CATALOG)
        .unwrap();
    let instance = s.unit_definition(0).unwrap();
    assert_eq!(instance.light_cone, b.light_cone);
    assert_eq!(instance.relic_sets, b.relic_sets);
    let result = simulate(&s, 1).unwrap();
    let values = &state(&result, s.allies[0].id).dynamic_values;
    assert!(
        !values.contains_key(&"cone.stacks".into())
            && !values.contains_key(&"relic.1.stacks".into())
    );
}

#[test]
fn invalid_catalog_and_slots_allow_retry() {
    let mut s = raw(vec![], UnitId(1));
    for sets in [
        &[(A, 0)][..],
        &[(A, 1)],
        &[(A, 3)],
        &[(A, 4), (B, 2)],
        &[(C, 3)],
        &[(A, 4), (B, 1)],
        &[(A, 2), (A, 2)],
        &[(B, 255)],
    ] {
        let b = build(UnitId(0), 1107, 1, sets);
        assert!(s
            .install_units(&[b], TeamBuild::default(), CATALOG)
            .is_err());
    }
    let builds = [build(UnitId(0), 1107, 1, &[(A, 4)])];
    let duplicated = [CATALOG.light_cones[0]; 2];
    for light_cones in [&[][..], &duplicated] {
        let catalog = UnitCatalog {
            light_cones,
            ..CATALOG
        };
        assert!(s
            .install_units(&builds, TeamBuild::default(), catalog)
            .is_err());
    }
    s.install_units(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
}

#[test]
fn failed_passive_rolls_back_character_variables_and_triggers() {
    let mut s = raw(vec![], UnitId(1));
    let builds = [build(UnitId(0), 1107, 1, &[(A, 4)])];
    let catalog = UnitCatalog {
        relic_sets: &[RelicSetRule {
            #[cfg(feature = "diagnostics")]
            name: "测试套装",
            id: A,
            kind: RelicKind::Cavern,
            install: |setup, _| {
                setup.variable("stacks", 1.)?;
                let t = trigger(UnitId(1), vec![]);
                setup.add_trigger_at(0, t)
            },
        }],
        ..CATALOG
    };
    assert!(s
        .install_units(&builds, TeamBuild::default(), catalog)
        .unwrap_err()
        .contains("trigger owner"));
    assert!(s.unit_definition(0).is_none());
    assert!(s.mechanics.dynamic_values.is_empty() && s.mechanics.triggers.is_empty());
    s.install_units(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_preserves_loadouts_and_rejects_swapped_owners() {
    let mut s = raw(vec![], UnitId(2));
    s.install_units(
        &[
            build(UnitId(0), 1107, 1, &[(A, 4)]),
            build(UnitId(1), 1205, 3, &[]),
        ],
        TeamBuild::default(),
        CATALOG,
    )
    .unwrap();
    let mut restored: Scenario = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(restored.unit_definition(0).unwrap().character.id, 1107);
    let json = serde_json::to_string(&restored).unwrap();
    for name in ["克拉拉", "测试光锥", "测试套装"] {
        assert!(json.contains(name), "{name}");
    }
    simulate(&restored, 2).unwrap();
    let mut missing_units: serde_json::Value = serde_json::from_str(&json).unwrap();
    missing_units["mechanics"]["characters"]
        .as_object_mut()
        .unwrap()
        .remove("units")
        .unwrap();
    let incomplete: Scenario = serde_json::from_value(missing_units).unwrap();
    assert!(simulate(&incomplete, 2).unwrap_err().contains("reassemble"));
    restored.allies.push(unit(UnitId(2), 1.));
    restored.waves[0][0].id = UnitId(3);
    assert!(simulate(&restored, 2)
        .unwrap_err()
        .contains("unit lineup length mismatch"));
    let mut swapped = serde_json::to_value(&s).unwrap();
    let units = &mut swapped["mechanics"]["characters"]["units"];
    units[0][0] = serde_json::json!(1);
    units[1][0] = serde_json::json!(0);
    let swapped: Scenario = serde_json::from_value(swapped).unwrap();
    assert!(simulate(&swapped, 2)
        .unwrap_err()
        .contains("invalid owner at 0"));
}

#[test]
fn temporary_flame_keeps_each_owners_passives_and_slot() {
    use BattleRow::*;
    let mut s = raw(vec![], UnitId(3));
    s.mechanics.ally_positions = [(Front, 0), (Front, 1), (Back, 0)]
        .map(|(row, slot)| BattlePosition::Line { row, slot })
        .into();
    let mut seen = vec![];
    let builds = [
        build(UnitId(0), 122002, 3, &[(A, 4)]),
        build(UnitId(1), 140802, 2, &[]),
        build(UnitId(2), 140802, 1, &[(C, 2)]),
    ];
    s.install_units_with_items(
        &builds,
        TeamBuild::default(),
        CATALOG,
        std::iter::once,
        |_, i, old| {
            seen.push((i, old));
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(seen, [(0, 0), (1, 1), (2, 2)]);
    for (i, rank) in [3, 2, 1].into_iter().enumerate() {
        assert_eq!(
            s.unit_definition(i)
                .unwrap()
                .light_cone
                .unwrap()
                .superimposition,
            rank
        );
    }
    let values = &s.mechanics.dynamic_values;
    assert!(values[&UnitId(0)].contains_key(&"relic.1.stacks".into()));
    assert!(!values[&UnitId(1)].contains_key(&"relic.1.stacks".into()));
    close(values[&UnitId(1)][&"cone.stacks".into()], 2.);
    assert!(!values[&UnitId(2)].contains_key(&"cone.stacks".into()));
    close(values[&UnitId(2)][&"relic.3.stacks".into()], 2.);
    simulate(&s, 42).unwrap();
}

#[test]
fn non_participant_preserves_hole_and_installs_nothing() {
    let mut s = raw(vec![], UnitId(2));
    s.mechanics.ally_positions = [BattleRow::Back, BattleRow::Front]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    let builds = [
        build(UnitId(0), 140202, 1, &[(A, 4)]),
        build(UnitId(1), 1107, 1, &[]),
    ];
    s.install_units(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
    assert!(s.unit_definition(0).is_none());
    assert_eq!(s.unit_definition(1).unwrap().character.id, 1107);
    assert!(!s.mechanics.dynamic_values.contains_key(&UnitId(0)));
    simulate(&s, 1).unwrap();
}

#[test]
fn equipment_revive_speed_precedes_hanya_snapshot() {
    let mut s = raw(vec![], UnitId(2));
    s.mechanics.ally_positions = [BattleRow::Back, BattleRow::Front]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    let builds = [
        UnitDefinition::new(121502, unit(UnitId(0), 100.).stats),
        build(UnitId(1), 1107, 1, &[]),
    ];
    let catalog = UnitCatalog {
        light_cones: &[LightConeRule {
            #[cfg(feature = "diagnostics")]
            name: "测试光锥",
            id: CONE,
            target: LightConeTarget::Front(CharacterPath::Destruction),
            install: |setup, _| {
                use battle_core::mechanics::attributes::{Attribute, Layer};
                use battle_core::modifiers::{
                    ModifierDefinition, Property, PropertyChange, StackMode,
                };
                let id = setup.register_modifier(
                    "speed",
                    ModifierDefinition {
                        stack_mode: StackMode::AddBySource,
                        max_stacks: 1,
                        lifetime: None,
                        properties: vec![PropertyChange {
                            property: Property::Snapshot {
                                target: Attribute::Speed,
                                layer: Layer::Basic,
                            },
                            value: Expression::Constant { value: 10. },
                        }],
                    },
                    None,
                )?;
                let mut t = trigger(
                    setup.owner(),
                    vec![Effect::AddModifier {
                        id,
                        target: Target::AllAllies,
                        stacks: Expression::Constant { value: 1. },
                    }],
                );
                t.event = BattleEvent::Revive;
                setup.add_speed_aura(t)
            },
        }],
        ..CATALOG
    };
    s.install_units(
        &builds,
        TeamBuild {
            level_base_attack: 100.,
            ..Default::default()
        },
        catalog,
    )
    .unwrap();
    let mut order = s
        .mechanics
        .triggers
        .iter()
        .filter(|t| t.event == BattleEvent::Revive);
    assert!(order.any(|t| t.owner == s.allies[1].id.into()));
    assert!(order.any(|t| t.owner == s.allies[0].id.into() && t.subject.as_ref() == Some(&t.owner)));
    simulate(&s, 42).unwrap();
}

#[test]
fn definitions_create_the_panel_preserve_growth_and_distinguish_zero_energy() {
    for (energy, expected) in [(None, 55.), (Some(0.), 0.), (Some(17.), 17.)] {
        let mut s = raw(vec![], UnitId(1));
        let mut def = UnitDefinition::new(110702, unit(UnitId(0), 117.).stats);
        def.initial_hp = 700.;
        def.initial_energy = energy;
        def.character.eidolons = 1;
        def.character.levels.skill = 9;
        def.character.equipment_ids = vec![123];
        s.install_units(&[def], TeamBuild::default(), UnitCatalog::default())
            .unwrap();
        let ally = &s.allies[0];
        assert_eq!(ally.id, UnitId(0));
        assert_eq!(ally.stats.speed, 117.);
        assert_eq!(ally.initial_hp, 700.);
        assert_eq!(ally.initial_energy, expected);
        let saved = s.unit_definition(0).unwrap();
        assert_eq!(saved.initial_energy, energy);
        assert_eq!(saved.character.eidolons, 1);
        assert_eq!(saved.character.levels.skill, 9);
        assert_eq!(saved.character.equipment_ids, [123]);
        assert!(!ally.actions.is_empty());
    }
}

#[test]
fn complete_definitions_preserve_existing_scenes_and_roll_back_collisions() {
    let defs = [UnitDefinition::new(1107, unit(UnitId(0), 100.).stats)];
    let mut existing = raw(vec![unit(UnitId(0), 100.)], UnitId(1));
    assert!(existing
        .install_units(&defs, TeamBuild::default(), CATALOG)
        .is_err());
    assert_eq!(existing.allies[0].id, UnitId(0));
    let mut s = raw(vec![], UnitId(1));
    s.waves[0][0].id = UnitId(0);
    assert!(s
        .install_units(&defs, TeamBuild::default(), CATALOG)
        .is_err());
    assert!(s.allies.is_empty());
    s.waves[0][0].id = UnitId(1);
    s.install_units(&defs, TeamBuild::default(), CATALOG)
        .unwrap();
}

#[cfg(feature = "diagnostics")]
#[test]
fn every_form_has_a_name_and_diagnostics_do_not_control_battle() {
    assert!(CHARACTER_REGISTRY.iter().all(|r| !r.name.trim().is_empty()));
    let mut s = raw(vec![], UnitId(1));
    s.install_units(
        &[build(UnitId(0), 1107, 3, &[(A, 4), (C, 2)])],
        TeamBuild::default(),
        CATALOG,
    )
    .unwrap();
    let json = serde_json::to_string(&s).unwrap();
    let renamed: Scenario = serde_json::from_str(
        &json
            .replace("克拉拉", "展示名")
            .replace("测试光锥", "显示光锥")
            .replace("测试套装", "显示套装"),
    )
    .unwrap();
    assert_eq!(
        format!("{:?}", simulate(&s, 42).unwrap()),
        format!("{:?}", simulate(&renamed, 42).unwrap())
    );
}

fn respond(setup: &mut UnitSetup<'_>, amount: f64) -> Result<(), String> {
    use battle_core::modifiers::{ModifierDefinition, StackMode};
    let id = setup.register_modifier(
        "mark",
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 3,
            properties: vec![],
            lifetime: None,
        },
        None,
    )?;
    let response = |event, amount| ModifierTrigger {
        event,
        effects: vec![Effect::Energy {
            amount,
            target: Target::SelfUnit,
        }],
    };
    assert!(setup
        .add_modifier_trigger(&id, response(BattleEvent::BattleStart, 99.))
        .is_err());
    assert!(setup
        .add_modifier_trigger(
            &format!("{id}.missing"),
            response(BattleEvent::TurnStart, 99.)
        )
        .is_err());
    if setup.source() != UnitSource::LightCone {
        assert!(setup
            .add_modifier_trigger("unit.0.cone.mark", response(BattleEvent::TurnStart, 99.))
            .is_err());
    }
    setup.add_modifier_trigger(&id, response(BattleEvent::TurnStart, amount))?;
    setup.add_modifier_trigger(&id, response(BattleEvent::TurnStart, 1.))?;
    setup.add_trigger_at(
        0,
        trigger(
            setup.owner(),
            vec![Effect::AddModifier {
                id,
                stacks: Expression::Constant { value: 3. },
                target: Target::AllEnemies,
            }],
        ),
    )
}

#[test]
fn equipment_marks_keep_source_and_order_on_an_enemy_turn() {
    let mut s = raw(vec![], UnitId(1));
    s.waves[0][0].stats.speed = 300.;
    let mut u = build(UnitId(0), 1107, 1, &[(A, 2)]);
    u.initial_energy = Some(0.);
    let catalog = UnitCatalog {
        light_cones: &[LightConeRule {
            install: |s, _| respond(s, 2.),
            ..CATALOG.light_cones[0]
        }],
        relic_sets: &[RelicSetRule {
            install: |s, _| respond(s, 4.),
            ..CATALOG.relic_sets[0]
        }],
    };
    s.install_units(&[u], TeamBuild::default(), catalog)
        .unwrap();
    assert_eq!(s.mechanics.modifier_triggers.len(), 2);
    for rules in s.mechanics.modifier_triggers.values() {
        assert_eq!(rules.len(), 2);
        assert!(matches!(
            rules[1].effects[0],
            Effect::Energy { amount: 1., .. }
        ));
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 8.);
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn rejected_modifier_event_rolls_back_and_allows_reassembly() {
    let mut s = raw(vec![], UnitId(1));
    let u = [build(UnitId(0), 1107, 1, &[])];
    let catalog = UnitCatalog {
        light_cones: &[LightConeRule {
            install: |s, _| {
                respond(s, 2.)?;
                s.add_modifier_trigger(
                    "unit.0.cone.mark",
                    ModifierTrigger {
                        event: BattleEvent::BattleStart,
                        effects: vec![],
                    },
                )
            },
            ..CATALOG.light_cones[0]
        }],
        ..CATALOG
    };
    assert!(s.install_units(&u, TeamBuild::default(), catalog).is_err());
    assert!(s.mechanics.modifier_triggers.is_empty());
    assert!(s.mechanics.modifier_definitions.is_empty());
    assert!(s.allies.is_empty());
    s.install_units(&u, TeamBuild::default(), CATALOG).unwrap();
}

#[test]
fn template_modifier_cannot_keep_a_required_reference_to_a_non_participant() {
    let mut s = raw(vec![], UnitId(2));
    s.mechanics.ally_positions = [BattleRow::Back, BattleRow::Front]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    let builds = [
        build(UnitId(0), 140202, 1, &[]),
        build(UnitId(1), 1107, 1, &[]),
    ];
    let _ = damage_mark(&mut s, "watch", 0.);
    let mut selection = TargetSelection::new(TargetSide::Friendly);
    selection.area = TargetArea::Ally(UnitId(0));
    s.mechanics.modifier_triggers.insert(
        "watch".into(),
        vec![ModifierTrigger {
            event: BattleEvent::TurnStart,
            effects: vec![Effect::WithTargets {
                selection,
                effects: vec![Effect::Energy {
                    amount: 5.,
                    target: Target::ContextTarget,
                }],
            }],
        }],
    );
    assert!(s
        .install_units(&builds, TeamBuild::default(), CATALOG)
        .is_err());
    assert!(s.allies.is_empty());
    assert_eq!(s.mechanics.modifier_triggers["watch"].len(), 1);
    s.mechanics.modifier_triggers.clear();
    s.install_units(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
}

#[test]
fn template_mark_with_the_right_prefix_still_belongs_to_the_template() {
    let mut s = raw(vec![], UnitId(1));
    let _ = damage_mark(&mut s, "unit.0.cone.mark", 0.);
    let u = [build(UnitId(0), 1107, 1, &[])];
    let catalog = UnitCatalog {
        light_cones: &[LightConeRule {
            install: |s, _| {
                s.add_modifier_trigger(
                    "unit.0.cone.mark",
                    ModifierTrigger {
                        event: BattleEvent::TurnStart,
                        effects: vec![Effect::Energy {
                            amount: 1.,
                            target: Target::SelfUnit,
                        }],
                    },
                )
            },
            ..CATALOG.light_cones[0]
        }],
        ..CATALOG
    };
    assert!(s.install_units(&u, TeamBuild::default(), catalog).is_err());
    assert!(s.mechanics.modifier_triggers.is_empty());
    assert_eq!(s.mechanics.modifier_definitions.len(), 1);
    assert!(s.allies.is_empty());
    s.install_units(&u, TeamBuild::default(), CATALOG).unwrap();
}
