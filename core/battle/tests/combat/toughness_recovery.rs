//! Natural turn recovery of an enemy's ordinary toughness gauge.
use crate::common;

use battle_core::{engine::BattleSession, model::*};
#[cfg(feature = "diagnostics")]
use common::action;
use common::{damage, scenario, unit};

fn recovery_case(broken: bool) -> Scenario {
    let mut enemy = unit("enemy", 80.0);
    enemy.stats.toughness_broken = broken;
    let mut input = scenario(vec![unit("hero", 200.0)], vec![vec![enemy]]);
    input.max_av = 155.0;
    input.mechanics.toughness_recovery.insert("enemy".into());
    input.mechanics.max_toughness.insert("enemy".into(), 90.0);
    input
        .mechanics
        .toughness
        .insert("enemy".into(), if broken { 0.0 } else { 90.0 });
    input
}

#[test]
fn gauge_inputs_must_be_valid_for_every_opted_in_enemy() {
    let mut input = recovery_case(true);
    input.mechanics.max_toughness.clear();
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("max_toughness"));
    input.mechanics.max_toughness.insert("enemy".into(), 90.0);
    input.mechanics.toughness.insert("enemy".into(), 100.0);
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("between zero"));
    input.mechanics.toughness.insert("enemy".into(), 25.0);
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("broken state"));
    input.mechanics.toughness.insert("enemy".into(), 0.0);
    let mut same_id = input.waves[0][0].clone();
    same_id.stats.toughness_broken = false;
    input.waves.push(vec![same_id]);
    assert!(BattleSession::new(&input, 7)
        .err()
        .unwrap()
        .contains("broken state"));
}

#[test]
fn the_normal_recovery_rule_does_not_run_on_an_extra_turn() {
    use battle_core::engine::simulate;

    let mut input = recovery_case(true);
    input.max_actions = 1;
    input.mechanics.triggers.push(Trigger {
        owner: "enemy".into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        }],
    });
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.termination, Termination::ActionLimit);
    assert_eq!(result.actions, 1);
    common::close(result.elapsed_av, 0.0);
    common::close(common::state(&result, "enemy").toughness, 0.0);
}

#[test]
fn ordinary_opening_elimination_finishes_before_recovery_or_action() {
    use battle_core::engine::simulate;

    for recover in [false, true] {
        let mut input = recovery_case(true);
        input.allies[0].stats.speed = 50.0;
        input.allies[0].initial_hp = 50.0;
        if !recover {
            input.mechanics.toughness_recovery.clear();
        }
        input.mechanics.triggers.push(Trigger {
            owner: "enemy".into(),
            event: BattleEvent::TurnStart,
            subject: Some("enemy".into()),
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![damage(100.0, Target::AllEnemies)],
        });
        let result = simulate(&input, 42).unwrap();
        assert_eq!(result.termination, Termination::AlliesDefeated);
        assert_eq!(result.actions, 0);
        common::close(result.elapsed_av, 125.0);
        common::close(common::state(&result, "enemy").toughness, 0.0);
    }
}

#[cfg(feature = "diagnostics")]
fn give_enemy_a_burn(input: &mut Scenario) {
    use battle_core::{
        elements::{Element, ElementProfile},
        expression::Expression,
        modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
    };

    for id in ["hero", "enemy"] {
        input.mechanics.element_profiles.insert(
            id.into(),
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.0)].into(),
                resistance: [(Element::Fire, 0.0)].into(),
            },
        );
    }
    input.mechanics.modifier_definitions.insert(
        "burn".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
            properties: vec![battle_core::modifiers::PropertyChange {
                property: battle_core::modifiers::Property::Dot(
                    battle_core::elements::Element::Fire,
                ),
                value: Expression::Constant { value: 10.0 },
            }],
        },
    );
    input.mechanics.triggers.push(Trigger {
        owner: "hero".into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::AddModifier {
            id: "burn".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::AllEnemies,
        }],
    });
}

#[test]
#[cfg(feature = "diagnostics")]
fn burn_sees_the_broken_state_then_recovery_restores_the_gauge_and_damage_factor() {
    use battle_core::diagnostics::simulate;

    let mut input = recovery_case(false);
    give_enemy_a_burn(&mut input);
    input.allies[0].actions = vec![action(
        "strike",
        vec![
            damage(100.0, Target::AbilityTarget),
            Effect::Toughness {
                amount: 90.0,
                target: Target::AbilityTarget,
            },
        ],
    )];
    let result = simulate(&input, 42, true).unwrap();
    let enemy = common::state(&result, "enemy");
    common::close(enemy.hp, 620.0);
    common::close(enemy.toughness, 0.0);
    let events: Vec<_> = result
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.kind.as_str(),
                "damage" | "break" | "toughness_recovered"
            )
        })
        .map(|event| (event.kind.as_str(), event.av, event.amount))
        .collect();
    assert_eq!(
        events,
        [
            ("damage", 50.0, Some(90.0)),
            ("break", 50.0, None),
            ("damage", 100.0, Some(100.0)),
            ("damage", 125.0, Some(100.0)),
            ("toughness_recovered", 125.0, Some(90.0)),
            ("damage", 150.0, Some(90.0)),
            ("break", 150.0, None),
        ]
    );
}

#[test]
#[cfg(feature = "diagnostics")]
fn lethal_opening_damage_leaves_nothing_to_recover() {
    use battle_core::diagnostics::simulate;

    let mut input = recovery_case(true);
    input.waves[0][0].initial_hp = 50.0;
    give_enemy_a_burn(&mut input);
    let result = simulate(&input, 42, true).unwrap();
    assert_eq!(result.termination, Termination::EnemiesDefeated);
    assert!(result
        .events
        .iter()
        .all(|event| event.kind != "toughness_recovered"));
}
