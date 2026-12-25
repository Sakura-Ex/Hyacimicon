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

fn trigger(effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: String::new(),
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
        trigger(vec![v.set(Expression::Add {
            left: v.read().into(),
            right: Expression::Constant { value: 10. }.into(),
        })]),
    )
}
const fn rule(id: RelicSetId, kind: RelicKind) -> RelicSetRule {
    RelicSetRule {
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
fn build(name: &str, id: u32, rank: u8, sets: &[(RelicSetId, u8)]) -> UnitBuild {
    UnitBuild {
        character: CharacterBuild::new(name, id),
        light_cone: Some(LightConeBuild {
            id: CONE,
            superimposition: rank,
        }),
        relic_sets: sets
            .iter()
            .map(|&(id, pieces)| RelicSetBuild { id, pieces })
            .collect(),
    }
}
fn raw(names: &[&str]) -> Scenario {
    let mut s = scenario(
        names.iter().map(|n| unit(n, 100.)).collect(),
        vec![vec![unit("enemy", 1.)]],
    );
    s.max_actions = 1;
    s
}

#[test]
fn owners_and_sources_are_independent_in_battle() {
    let mut s = raw(&["clara", "fixed", "blade"]);
    let builds = [
        build("blade", 1205, 5, &[(C, 2), (A, 4)]),
        build("clara", 1107, 1, &[(B, 2), (C, 2), (A, 2)]),
    ];
    s.install_units_with_fixed_allies(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
    assert_eq!(s.unit_instance(0).unwrap().character_id, 1107);
    assert!(s.unit_instance(1).is_none());
    assert_eq!(s.unit_instance(2).unwrap().relic_sets[0].id, A);
    assert!(s.unit_instance(3).is_none());
    let result = simulate(&s, 42).unwrap();
    for (name, cone, outer) in [("clara", 11., 12.), ("blade", 15., 14.)] {
        let values = &state(&result, name).dynamic_values;
        assert_eq!(values["cone.stacks"], cone);
        assert_eq!(values["relic.1.stacks"], outer);
        assert_eq!(values["relic.3.stacks"], 12.);
        assert_eq!(
            values.get("relic.2.stacks").copied(),
            (name == "clara").then_some(12.)
        );
    }
    assert!(s
        .install_units_with_fixed_allies(&builds, TeamBuild::default(), CATALOG)
        .is_err());
}

#[test]
fn inactive_sources_keep_metadata() {
    let mut s = raw(&["sunday"]);
    let b = build("sunday", 1313, 2, &[(A, 1)]);
    s.install_units(std::slice::from_ref(&b), TeamBuild::default(), CATALOG)
        .unwrap();
    let instance = s.unit_instance(0).unwrap();
    assert_eq!(instance.light_cone, b.light_cone);
    assert_eq!(instance.relic_sets, b.relic_sets);
    let result = simulate(&s, 1).unwrap();
    let values = &state(&result, "sunday").dynamic_values;
    assert!(!values.contains_key("cone.stacks") && !values.contains_key("relic.1.stacks"));
}

#[test]
fn invalid_catalog_and_slots_allow_retry() {
    let mut s = raw(&["clara"]);
    for sets in [
        &[(A, 0)][..],
        &[(C, 3)],
        &[(A, 4), (B, 1)],
        &[(A, 2), (A, 2)],
        &[(B, 255)],
    ] {
        let b = build("clara", 1107, 1, sets);
        assert!(s
            .install_units(&[b], TeamBuild::default(), CATALOG)
            .is_err());
    }
    let builds = [build("clara", 1107, 1, &[(A, 4)])];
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
    let mut s = raw(&["clara"]);
    let builds = [build("clara", 1107, 1, &[(A, 4)])];
    let catalog = UnitCatalog {
        relic_sets: &[RelicSetRule {
            id: A,
            kind: RelicKind::Cavern,
            install: |setup, _| {
                setup.variable("stacks", 1.)?;
                let mut t = trigger(vec![]);
                t.owner = "other".into();
                setup.add_trigger_at(0, t)
            },
        }],
        ..CATALOG
    };
    assert!(s
        .install_units(&builds, TeamBuild::default(), catalog)
        .unwrap_err()
        .contains("trigger owner"));
    assert!(s.unit_instance(0).is_none());
    assert!(s.mechanics.dynamic_values.is_empty() && s.mechanics.triggers.is_empty());
    s.install_units(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_preserves_loadouts_and_rejects_swapped_owners() {
    let mut s = raw(&["clara", "blade"]);
    s.install_units(
        &[
            build("clara", 1107, 1, &[(A, 4)]),
            build("blade", 1205, 3, &[]),
        ],
        TeamBuild::default(),
        CATALOG,
    )
    .unwrap();
    let mut restored: Scenario = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(restored.unit_instance(0), s.unit_instance(0));
    simulate(&restored, 2).unwrap();
    restored.allies.push(unit("late", 1.));
    assert!(simulate(&restored, 2)
        .unwrap_err()
        .contains("unit lineup length mismatch"));
    restored.allies.pop();
    restored.allies.swap(0, 1);
    assert!(simulate(&restored, 2).is_err());
}

#[test]
fn transformation_reindexes_survivors_and_skips_removed_passives() {
    use BattleRow::*;
    let mut s = raw(&["fox", "front", "back"]);
    s.mechanics.ally_positions = [(Front, 0), (Front, 1), (Back, 0)]
        .map(|(row, slot)| BattlePosition::Line { row, slot })
        .into();
    let mut seen = vec![];
    let builds = [
        build("back", 140802, 1, &[(C, 2)]),
        build("front", 140802, 2, &[]),
        build("fox", 122002, 3, &[(A, 4)]),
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
    assert_eq!(seen, [(0, 1), (1, 2)]);
    assert_eq!(s.unit_instance(0).unwrap().owner, "front");
    assert_eq!(s.unit_instance(1).unwrap().owner, "back");
    assert!(s.unit_instance(2).is_none());
    assert!(!s.mechanics.dynamic_values.contains_key("fox"));
    assert_eq!(s.mechanics.dynamic_values["front"]["cone.stacks"], 2.);
    assert!(!s.mechanics.dynamic_values["back"].contains_key("cone.stacks"));
    simulate(&s, 42).unwrap();
}

#[test]
fn non_participant_preserves_hole_and_installs_nothing() {
    let mut s = raw(&["red", "clara"]);
    s.mechanics.ally_positions = [BattleRow::Back, BattleRow::Front]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    let builds = [
        build("clara", 1107, 1, &[]),
        build("red", 140202, 1, &[(A, 4)]),
    ];
    s.install_units(&builds, TeamBuild::default(), CATALOG)
        .unwrap();
    assert!(s.unit_instance(0).is_none());
    assert_eq!(s.unit_instance(1).unwrap().owner, "clara");
    assert!(!s.mechanics.dynamic_values.contains_key("red"));
    simulate(&s, 1).unwrap();
}

#[test]
fn equipment_revive_speed_precedes_hanya_snapshot() {
    let mut s = raw(&["h", "clara"]);
    s.mechanics.ally_positions = [BattleRow::Back, BattleRow::Front]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    let builds = [
        CharacterBuild::new("h", 121502).into(),
        build("clara", 1107, 1, &[]),
    ];
    let catalog = UnitCatalog {
        light_cones: &[LightConeRule {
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
                let mut t = trigger(vec![Effect::AddModifier {
                    id,
                    target: Target::AllAllies,
                    stacks: Expression::Constant { value: 1. },
                }]);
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
    assert!(order.any(|t| t.owner == "clara"));
    assert!(order.any(|t| t.owner == "h" && t.subject.as_deref() == Some("h")));
    simulate(&s, 42).unwrap();
}
