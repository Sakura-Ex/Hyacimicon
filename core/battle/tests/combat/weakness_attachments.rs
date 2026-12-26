use crate::common;
use battle_core::{
    diagnostics::simulate, elements::Element, expression::Expression, model::*, modifiers::*,
};
use common::*;

fn add(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value: 1.0 },
        target: Target::EnemyLowestHp,
    }
}
fn remove(id: &str, all: bool) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: all,
        target: Target::EnemyLowestHp,
    }
}
fn mount(owner: UnitId, effects: Vec<Effect>) -> Trigger {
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
fn install(s: &mut Scenario, id: &str, elements: Vec<Element>, lifetime: Option<Lifetime>) {
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.natural_weaknesses.entry(u.id).or_default();
    }
    s.mechanics.modifier_weaknesses.insert(id.into(), elements);
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime,
            properties: vec![],
        },
    );
}

#[test]
fn natural_and_attached_weaknesses_are_unioned_without_implicit_resistance_change() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action(
        "hit",
        vec![add("all"), damage(100.0, Target::AbilityTarget)],
    )];
    let mut e = unit(UnitId(1), 1.0);
    e.stats.resistance = 0.2;
    let mut s = scenario(vec![a], vec![vec![e]]);
    install(&mut s, "all", Element::ALL.to_vec(), None);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![Element::Wind, Element::Fire]);
    s.max_actions = 1;
    let input = s;
    for trace in [false, true] {
        let r = simulate(&input, 3, trace).unwrap();
        let e = state(&r, UnitId(1));
        let w = e.weaknesses.as_ref().unwrap();
        assert_eq!(w.natural.len(), 2);
        assert_eq!(w.attached.len(), 7);
        assert_eq!(w.all.len(), 7);
        close(e.hp, 920.0);
    }
}

#[test]
fn refresh_and_source_removal_preserve_other_sources_and_natural_weaknesses() {
    let mut a = unit(UnitId(0), 100.0);
    a.actions = vec![action("remove_own", vec![remove("wind", false)])];
    let mut s = scenario(
        vec![a, unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 1.0)]],
    );
    install(&mut s, "wind", vec![Element::Wind], None);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(2), vec![Element::Fire]);
    s.mechanics.triggers = vec![
        mount(UnitId(0), vec![add("wind"), add("wind")]),
        mount(UnitId(1), vec![add("wind")]),
    ];
    s.max_actions = 1;
    let r = simulate(&s.clone(), 0, true).unwrap();
    let e = state(&r, UnitId(2));
    assert_eq!(e.modifiers.len(), 1);
    assert_eq!(e.modifiers[0].source, EventId::Unit(UnitId(1)));
    assert_eq!(e.weaknesses.as_ref().unwrap().all.len(), 2);
    s.allies[0].actions[0].effects.push(remove("wind", true));
    let r = simulate(&s, 0, true).unwrap();
    let w = state(&r, UnitId(2)).weaknesses.as_ref().unwrap();
    assert!(w.attached.is_empty());
    assert_eq!(w.all, [Element::Fire].into());
    let counts: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "weakness_count")
        .map(|e| e.amount.unwrap())
        .collect();
    assert_eq!(counts, vec![2.0, 1.0]);
}

#[test]
fn owner_expiry_is_observed_before_same_event_listener_attaches_another_element() {
    let mut s = scenario(
        vec![unit(UnitId(0), 1.0)],
        vec![vec![unit(UnitId(1), 100.0)]],
    );
    install(
        &mut s,
        "wind",
        vec![Element::Wind],
        Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks: 1,
        }),
    );
    install(&mut s, "ice", vec![Element::Ice], None);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![Element::Physical]);
    s.mechanics.triggers = vec![
        mount(UnitId(0), vec![add("wind")]),
        Trigger {
            owner: EventId::Unit(UnitId(0)),
            event: BattleEvent::TurnEnd,
            subject: Some(EventId::Unit(UnitId(1))),
            action: None,
            uses: 1,
            effects: vec![add("ice")],
            expires_on: None,
            duration: 0,
        },
    ];
    s.max_actions = 2;
    use battle_core::decision::{DecisionPoint, Observation, Operation};
    let mut seen = Vec::new();
    let mut first = |point: DecisionPoint, o: &Observation, legal: &[Operation]| {
        if point == DecisionPoint::NormalTurn {
            seen.push(o.units[1].weaknesses.as_ref().unwrap().attached.clone());
        }
        legal.first().cloned()
    };
    let r = battle_core::diagnostics::simulate_with_policy(&s, 0, true, &mut || false, &mut first)
        .unwrap();
    assert_eq!(seen, [[Element::Wind].into(), [Element::Ice].into()]);
    let automatic = simulate(&s, 0, true).unwrap();
    assert_eq!(
        serde_json::to_value(&r).unwrap(),
        serde_json::to_value(&automatic).unwrap()
    );
    let w = state(&r, UnitId(1)).weaknesses.as_ref().unwrap();
    assert_eq!(w.all, [Element::Physical, Element::Ice].into());
    let counts: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "weakness_count")
        .map(|e| e.amount.unwrap())
        .collect();
    assert_eq!(counts, vec![2.0, 1.0, 2.0]);
}

#[test]
fn simultaneous_expiry_records_one_change_per_unit_after_all_expirations() {
    let mut s = scenario(
        vec![unit(UnitId(0), 200.)],
        vec![[UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
            .map(|id| unit(id, 1.))
            .to_vec()],
    );
    s.max_actions = 2;
    install(&mut s, "permanent", Element::ALL.to_vec(), None);
    for (id, element) in [("ice", Element::Ice), ("wind", Element::Wind)] {
        install(
            &mut s,
            id,
            vec![element, element],
            Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Source,
                ticks: 1,
            }),
        );
    }
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(2), vec![Element::Wind, Element::Ice]);
    s.mechanics.natural_weaknesses.remove(&UnitId(4));
    let all = |id: &str| Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
    };
    s.mechanics.triggers = vec![mount(
        UnitId(0),
        vec![add("permanent"), all("ice"), all("wind")],
    )];
    let r = simulate(&s, 0, true).unwrap();
    let expired: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "modifier_expired")
        .collect();
    assert_eq!(expired.len(), 8);
    let counts: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "weakness_count" && e.index > expired[0].index)
        .map(|e| {
            assert!(e.index > expired[7].index);
            (e.actor.clone(), e.amount.unwrap())
        })
        .collect();
    // 第一名仍持有全部附加弱点。第二名失去的附加弱点和自然弱点重合。
    assert_eq!(
        counts,
        [
            (EventId::Unit(UnitId(2)), 2.),
            (EventId::Unit(UnitId(3)), 0.)
        ]
    );
    assert_eq!(
        state(&r, UnitId(1))
            .weaknesses
            .as_ref()
            .unwrap()
            .attached
            .len(),
        7
    );
    assert!(state(&r, UnitId(4)).weaknesses.is_none());
}

#[test]
fn automatic_and_stepped_results_preserve_statuses_variables_and_derived_stats() {
    use battle_core::{decision::Automatic, diagnostics::simulate_with_policy};
    let mut s = scenario(vec![unit(UnitId(0), 200.)], vec![vec![unit(UnitId(1), 1.)]]);
    install(&mut s, "ice_guard", vec![Element::Ice], None);
    s.mechanics
        .modifier_definitions
        .get_mut("ice_guard")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::DamageReduction,
            value: Expression::Constant { value: 0.25 },
        });
    let write = |value| Effect::SetDynamicValue {
        key: "counter".into(),
        value: Expression::Constant { value },
        target: Target::EnemyLowestHp,
    };
    s.allies[0].actions = vec![action(
        "setup",
        vec![write(2.), add("ice_guard"), write(-0.)],
    )];
    s.max_actions = 1;
    let direct = simulate(&s, 7, true).unwrap();
    let observed = simulate_with_policy(&s, 7, true, &mut || false, &mut Automatic).unwrap();
    assert_eq!(
        serde_json::to_vec(&direct).unwrap(),
        serde_json::to_vec(&observed).unwrap()
    );
    let enemy = state(&direct, UnitId(1));
    assert_eq!(
        enemy.dynamic_values[&"counter".into()].to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(enemy.modifiers.len(), 1);
    assert_eq!(enemy.modifiers[0].id, "ice_guard");
    assert_eq!(enemy.modifiers[0].source, EventId::Unit(UnitId(0)));
    close(enemy.damage_reduction, 0.25);
    assert!(enemy
        .weaknesses
        .as_ref()
        .unwrap()
        .attached
        .contains(&Element::Ice));
}

#[test]
fn unknown_natural_input_is_distinct_from_empty() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0)],
        vec![vec![unit(UnitId(1), 1.0)]],
    );
    s.mechanics.natural_weaknesses.insert(UnitId(1), vec![]);
    s.max_actions = 1;
    let r = simulate(&s, 0, false).unwrap();
    assert!(state(&r, UnitId(0)).weaknesses.is_none());
    assert!(state(&r, UnitId(1))
        .weaknesses
        .as_ref()
        .unwrap()
        .all
        .is_empty());
}
