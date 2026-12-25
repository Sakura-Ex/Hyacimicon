//! 合成内容，所有数值仅用于验证装配边界，不代表实机规则。
use crate::common::*;
use battle_core::{
    assembly::*,
    engine::simulate,
    expression::Expression,
    model::{
        priority, Action, BattleEvent, BattlePosition, BattleRow, Effect, Scenario, Target, Trigger,
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const HERO: Identity = Identity {
    base_id: 10,
    path: Some(BattlePath::Harmony),
};

fn hero(setup: &mut UnitSetup<'_>) -> Result<Vec<Action>, String> {
    setup.variable("count", 1.)?;
    Ok(vec![action(
        "hit",
        vec![damage(100., Target::AbilityTarget)],
    )])
}

fn cone(setup: &mut UnitSetup<'_>, rank: u8) -> Result<(), String> {
    assert_eq!(setup.identity(), HERO);
    assert!(!setup.unit().actions.is_empty());
    let count = setup.team().filter(|m| m.path == HERO.path).count();
    let key = setup.variable("count", f64::from(rank) * count as f64)?;
    let id = setup.register_modifier(
        "bonus",
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: Expression::Constant { value: 0.2 },
            }],
        },
        None,
    )?;
    setup.add_trigger_at(
        priority::EnterBattle::CharacterBuff as i32,
        Trigger::new(
            "",
            BattleEvent::BattleStart,
            vec![
                Effect::DynamicEnergy {
                    amount: Expression::Variable { key },
                    target: Target::SelfUnit,
                },
                Effect::AddModifier {
                    id,
                    stacks: Expression::Constant { value: 1. },
                    target: Target::SelfUnit,
                },
            ],
        ),
    )
}

const CHARACTER: CharacterRegistration = CharacterRegistration {
    id: 101,
    identity: HERO,
    install: hero,
};
const CONE: LightConeRegistration = LightConeRegistration {
    id: 201,
    path: BattlePath::Harmony,
    install: cone,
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
        .assemble(&input, &[b, wearer("a")])
        .unwrap();
    assert!(input.allies[0].actions.is_empty());
    assert!(input.mechanics.triggers_by_priority().next().is_none());
    assert_eq!(built.mechanics.dynamic_values["a"].len(), 2);
    let result = simulate(&built, 42).unwrap();
    close(state(&result, "a").energy, 6.);
    close(state(&result, "b").energy, 0.);
    close(state(&result, "enemy").hp, 880.);
    #[cfg(feature = "diagnostics")]
    {
        let encoded = serde_json::to_string(&built).unwrap();
        let decoded: Scenario = serde_json::from_str(&encoded).unwrap();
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
    let built = BattleCatalog::new(&[], &[CONE])
        .unwrap()
        .assemble(&input, &[b, a])
        .unwrap();
    assert_eq!(
        built
            .mechanics
            .triggers_by_priority()
            .map(|t| t.owner.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(built.mechanics.modifier_definitions.len(), 2);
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
        install: hero,
    };
    let mut a = wearer("a");
    a.character = CharacterSource::Registered(102);
    let built = BattleCatalog::new(&[CHARACTER, other], &[CONE])
        .unwrap()
        .assemble(&input, &[a, wearer("b")])
        .unwrap();
    assert!(built.mechanics.triggers_by_priority().next().is_none());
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
    assert!(catalog
        .assemble(&built, &[a])
        .unwrap_err()
        .contains("already configured"));
}
