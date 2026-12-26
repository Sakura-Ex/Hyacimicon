use crate::common;

#[cfg(feature = "diagnostics")]
use battle_core::{diagnostics::simulate, modifiers::Property};
use battle_core::{
    elements::{Element, ElementProfile},
    expression::Expression,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, PropertyChange, StackMode, TickUnit},
};
use common::*;

fn add(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value: 1.0 },
        target,
    }
}

fn trigger(
    owner: UnitId,
    event: BattleEvent,
    subject: Option<UnitId>,
    uses: u32,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(EventId::Unit),
        action: None,
        uses,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn modifier(max_stacks: u32, properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        stack_mode: StackMode::AddBySource,
        max_stacks,
        properties,
        lifetime: None,
    }
}

#[cfg(feature = "diagnostics")]
fn modifier_value(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: Expression::Constant { value },
    }
}

fn burn_case() -> Scenario {
    let mut caster = unit(UnitId(0), 200.0);
    caster.stats.attack = 1000.0;
    caster.stats.crit_rate = 1.0;
    let mut enemy = unit(UnitId(1), 100.0);
    enemy.stats.max_hp = 100_000.0;
    enemy.initial_hp = enemy.stats.max_hp;
    enemy.stats.toughness_broken = false;
    let mut scenario = scenario(vec![caster], vec![vec![enemy]]);
    scenario.max_av = 410.0;
    for id in [UnitId(0), UnitId(1)] {
        scenario.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.0)].into(),
                resistance: [(Element::Fire, 0.0)].into(),
            },
        );
    }
    let mut burn = modifier(5, vec![]);
    burn.lifetime = Some(Lifetime {
        event: BattleEvent::NormalTurnStartEnd,
        unit: TickUnit::Owner,
        ticks: 3,
    });
    burn.properties
        .push(battle_core::modifiers::PropertyChange {
            property: battle_core::modifiers::Property::Dot(battle_core::elements::Element::Fire),
            value: Expression::Constant { value: 3.2 },
        });
    scenario
        .mechanics
        .modifier_definitions
        .insert("burn".into(), burn);
    scenario.mechanics.triggers.push(trigger(
        UnitId(0),
        BattleEvent::BattleStart,
        None,
        1,
        vec![add("burn", Target::AllEnemies)],
    ));
    scenario
}

#[test]
fn active_dot_bonus_applies_after_burn_was_attached() {
    let mut s = burn_case();
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    let buff = war_buff(
        &mut s,
        "dot",
        &[(battle_core::modifiers::CurrencyWarsProperty::DotBonus, 0.5)],
    );
    s.mechanics.triggers[0].effects.push(buff);
    close(
        state(&battle_core::engine::simulate(&s, 1).unwrap(), UnitId(1)).hp,
        100_000.0 - 3.0 * 2880.0 * 1.5,
    );
}

#[test]
fn non_critical_burn_keeps_dot_bonus_without_lucky_hits() {
    let mut input = burn_case();
    input.mechanics.currency_wars.push(CurrencyWarsPanel {
        damage_bonus: 0.25,
        dot_bonus: 0.5,
        basic_bonus: 3.0,
        break_bonus: 2.0,
        lucky_hit_rate: 1.0,
        ..Default::default()
    });
    let result = battle_core::engine::simulate(&input, 42).unwrap();
    // 3 次灼烧，每次 2880 × 1.25 × 1.5。
    close(state(&result, UnitId(1)).hp, 83_800.0);
}

#[test]
#[cfg(feature = "diagnostics")]
fn burn_uses_three_recipient_natural_starts_and_expires_after_the_last_damage() {
    let mut input = burn_case();
    input.mechanics.ally_damage_factor = 0.3;
    let actions = &mut input.waves[0][0].actions;
    let mut ultimate = action("ultimate", idle().effects);
    ultimate.kind = ActionKind::Ultimate;
    ultimate.energy_cost = 10.0;
    actions.push(ultimate);
    input.waves[0][0].initial_energy = 10.0;
    input.mechanics.triggers.push(trigger(
        UnitId(1),
        BattleEvent::BattleStart,
        None,
        1,
        vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        }],
    ));
    let report = simulate(&input, 13, true).unwrap();
    let events = &report.events;
    assert!(events
        .iter()
        .any(|event| event.kind == "extra_turn_start" && event.av == 0.0));
    assert!(events
        .iter()
        .any(|event| event.kind == "ultimate_turn_start" && event.av == 0.0));
    let hits: Vec<_> = events
        .iter()
        .filter(|event| event.kind == "damage")
        .collect();
    assert_eq!(hits.len(), 3);
    for (hit, av) in hits.iter().zip([100.0, 200.0, 300.0]) {
        close(hit.av, av);
        close(hit.amount.unwrap(), 2880.0);
        assert_eq!(hit.actor, EventId::Unit(UnitId(0)));
        assert_eq!(hit.target.clone(), Some(EventId::Unit(UnitId(1))));
        assert_eq!(hit.critical, Some(false));
        assert_eq!(hit.attack_type, Some(AttackType::Dot));
    }
    let expiry = events
        .iter()
        .find(|event| event.kind == "modifier_expired")
        .unwrap();
    close(expiry.av, 300.0);
    assert!(hits[2].index < expiry.index);
    assert!(report
        .units
        .iter()
        .find(|unit| unit.id == UnitId(1))
        .unwrap()
        .modifiers
        .is_empty());
}

#[test]
#[cfg(feature = "diagnostics")]
fn burn_uses_first_source_snapshot_but_reads_new_vulnerability_before_damage() {
    let mut input = burn_case();
    input.allies.push(unit(UnitId(1), 1.0));
    crate::common::number_enemies(&mut input);
    let enemy = input.mechanics.element_profiles.remove(&UnitId(1)).unwrap();
    input.mechanics.element_profiles.insert(UnitId(2), enemy);
    input.mechanics.modifier_definitions.insert(
        "damage_bonus".into(),
        modifier(1, vec![modifier_value(Property::DamageBonus, 0.5)]),
    );
    input.mechanics.modifier_definitions.insert(
        "firekiss".into(),
        modifier(3, vec![modifier_value(Property::Vulnerability, 0.0625)]),
    );
    input.mechanics.triggers.push(trigger(
        UnitId(0),
        BattleEvent::TurnStart,
        Some(UnitId(0)),
        1,
        vec![
            add("damage_bonus", Target::SelfUnit),
            add("burn", Target::AllEnemies),
        ],
    ));
    input.mechanics.triggers.push(trigger(
        UnitId(1),
        BattleEvent::BeforeBurnDamage,
        Some(UnitId(2)),
        0,
        vec![add("firekiss", Target::ContextTarget)],
    ));
    let report = simulate(&input, 7, true).unwrap();
    let hits: Vec<_> = report
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .collect();
    let applications: Vec<_> = report
        .events
        .iter()
        .filter(|event| {
            event.kind == "modifier_applied" && event.action.as_deref() == Some("firekiss")
        })
        .collect();
    assert_eq!(hits.len(), 3);
    assert_eq!(applications.len(), 3);
    for ((hit, applied), expected) in hits.iter().zip(applications).zip([6120.0, 6480.0, 6840.0]) {
        close(hit.amount.unwrap(), expected);
        assert_eq!(applied.actor, EventId::Unit(UnitId(1)));
        assert_eq!(applied.target.clone(), Some(EventId::Unit(UnitId(2))));
        assert!(applied.index < hit.index);
    }
    input.mechanics.triggers.pop();
    let no_oil = simulate(&input, 7, true).unwrap();
    let hits: Vec<_> = no_oil
        .events
        .iter()
        .filter(|event| event.kind == "damage")
        .collect();
    assert_eq!(hits.len(), 3);
    for hit in hits {
        close(hit.amount.unwrap(), 5760.0);
    }
}

#[test]
fn a_lethal_burn_clears_the_enemy_before_its_action() {
    let mut input = burn_case();
    input.max_av = 150.0;
    input.allies[0].stats.speed = 180.0;
    input.waves[0][0].initial_hp = 2800.0;
    input.waves[0][0].actions = vec![action(
        "enemy_attack",
        vec![damage(999.0, Target::AllEnemies)],
    )];
    let report = battle_core::engine::simulate(&input, 13).unwrap();
    assert_eq!(report.outcome, Outcome::Victory);
    close(report.remaining_av, 50.0);
    close(state(&report, UnitId(0)).hp, 1000.0);
    assert_eq!(report.actions, 1);
    assert!(!state(&report, UnitId(1)).alive);
}

#[test]
#[cfg(feature = "diagnostics")]
fn a_burn_created_during_the_opening_phase_keeps_all_its_ticks() {
    for id in ["burn", "late_burn"] {
        let mut input = burn_case();
        let mut effects = Vec::new();
        if id == "burn" {
            effects.push(Effect::RemoveModifier {
                id: "burn".into(),
                from_any_source: false,
                target: Target::ContextTarget,
            });
        } else {
            let late = input.mechanics.modifier_definitions["burn"].clone();
            input.mechanics.modifier_definitions.insert(id.into(), late);
        }
        effects.push(add(id, Target::ContextTarget));
        input.mechanics.triggers.push(trigger(
            UnitId(0),
            BattleEvent::BeforeBurnDamage,
            Some(UnitId(1)),
            1,
            effects,
        ));
        let report = simulate(&input, 13, true).unwrap();
        let new_hits: Vec<_> = report
            .events
            .iter()
            .filter(|event| event.kind == "damage" && event.action.as_deref() == Some(id))
            .map(|event| event.av)
            .collect();
        assert_eq!(new_hits, [200.0, 300.0, 400.0]);
        assert!(report
            .events
            .iter()
            .any(|event| event.kind == "modifier_expired"
                && event.action.as_deref() == Some(id)
                && event.av == 400.0));
    }
}

#[test]
fn same_template_burn_owners_keep_independent_lifetimes() {
    let mut input = burn_case();
    let mut slower = input.waves[0][0].clone();
    slower.stats.speed = 80.0;
    slower.id = UnitId(2);
    input.mechanics.element_profiles.insert(
        UnitId(2),
        input.mechanics.element_profiles[&UnitId(1)].clone(),
    );
    input.waves[0].push(slower);
    input.mechanics.queue_capacity = Some(2);

    let report = battle_core::engine::simulate(&input, 13).unwrap();
    let enemies: Vec<_> = report.units.iter().filter(|unit| !unit.ally).collect();
    assert_eq!(enemies.len(), 2);
    for enemy in enemies {
        close(enemy.hp, 91_360.0);
        assert!(enemy.modifiers.is_empty());
    }
}

#[test]
fn source_only_removal_does_not_remove_another_same_template_casters_burn() {
    let mut input = burn_case();
    let mut other = input.allies[0].clone();
    other.id = UnitId(1);
    input.waves[0][0].id = UnitId(2);
    input.mechanics.element_profiles.insert(
        UnitId(2),
        input.mechanics.element_profiles[&UnitId(1)].clone(),
    );
    other.stats.speed = 70.0;
    input.allies[0].stats.speed = 100.0;
    input.allies.push(other);
    input.waves[0][0].stats.speed = 40.0;
    input.max_av = 260.0;
    input.mechanics.triggers.clear();
    input.allies[0].actions = vec![action(
        "refresh",
        vec![
            Effect::RemoveModifier {
                id: "burn".into(),
                from_any_source: false,
                target: Target::AllEnemies,
            },
            add("burn", Target::AllEnemies),
        ],
    )];
    input.allies[1].actions = vec![action("apply", vec![add("burn", Target::AllEnemies)])];
    let report = battle_core::engine::simulate(&input, 13).unwrap();
    let target = state(&report, UnitId(2));
    close(target.hp, 94_240.0);
    assert_eq!(target.modifiers.len(), 2);
}

#[test]
fn burn_phase_elimination_is_checked_before_the_surviving_unit_can_act() {
    let mut input = burn_case();
    input.allies[0].stats.speed = 1.0;
    input.mechanics.triggers.push(trigger(
        UnitId(1),
        BattleEvent::BeforeBurnDamage,
        Some(UnitId(1)),
        1,
        vec![damage(1000.0, Target::AllEnemies)],
    ));
    let report = battle_core::engine::simulate(&input, 13).unwrap();
    assert_eq!(report.termination, Termination::AlliesDefeated);
    assert_eq!(report.actions, 0);
    close(report.elapsed_av, 100.0);
}

#[test]
fn zero_attack_does_not_hide_a_negative_ratio_or_zero_stack_cap() {
    let mut input = burn_case();
    input.allies[0].stats.attack = 0.0;
    let burn = input
        .mechanics
        .modifier_definitions
        .get_mut("burn")
        .unwrap();
    burn.properties[0].value = Expression::Constant { value: -0.1 };
    let result = battle_core::engine::simulate(&input, 13);
    assert_eq!(result.unwrap_err(), "Burn ratio must be non-negative");
    input
        .mechanics
        .modifier_definitions
        .get_mut("burn")
        .unwrap()
        .max_stacks = 0;
    let result = battle_core::engine::simulate(&input, 13);
    assert_eq!(result.unwrap_err(), "DOT requires a positive stack cap");
}
