use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression as E,
    model::*,
};

const NAME: &str = "共鸣/01";

fn apply(name: &str, count: f64, target: Target) -> Effect {
    Effect::AddModifier {
        id: name.into(),
        stacks: E::Constant { value: count },
        target,
    }
}

fn opening(actor: &str, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: actor.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn request(name: &str) -> Effect {
    Effect::Request {
        kind: RequestKind::FollowUp,
        action: Some(name.into()),
        target: Target::SelfUnit,
    }
}

fn follow(name: &str, amount: f64) -> Action {
    Action {
        kind: ActionKind::FollowUp,
        ..action(name, vec![damage(amount, Target::AllEnemies)])
    }
}

#[test]
fn local_action_indices_and_modifier_names_do_not_alias() {
    for swap in [false, true] {
        let mut left = unit("left", 100.);
        let mut right = unit("right", 90.);
        left.actions
            .extend([follow(NAME, 11.), follow("other", 111.)]);
        right
            .actions
            .extend([follow("other", 222.), follow(NAME, 23.)]);
        let mut party = vec![left, right];
        if swap {
            party.reverse();
        }
        let mut s = scenario(party, vec![vec![unit("target", 1.)]]);
        s.max_actions = 2;
        damage_mark(&mut s, NAME, 0.);
        for (actor, amount) in [("left", 2.), ("right", 3.)] {
            s.mechanics.triggers.push(opening(
                actor,
                vec![apply(NAME, amount, Target::AllEnemies), request(NAME)],
            ));
        }
        let result = simulate(&s, 42).unwrap();
        let target = state(&result, "target");
        close(target.hp, 966.);
        assert_eq!(target.modifiers.len(), 2);
        for (actor, amount) in [("left", 2), ("right", 3)] {
            assert!(target
                .modifiers
                .iter()
                .any(|m| m.id == NAME && m.source == actor && m.stacks == amount));
        }
        #[cfg(feature = "diagnostics")]
        {
            let mut session = BattleSession::with_trace(&s, 42, true).unwrap();
            while let BattleStep::Decision(d) = session.advance().unwrap() {
                let (id, op) = (d.id, d.legal.first().cloned());
                session.submit(id, op).unwrap();
            }
            let trace = session.into_result().unwrap();
            let mut actors: Vec<_> = trace
                .events
                .iter()
                .filter(|e| e.kind == "damage" && e.action.as_deref() == Some(NAME))
                .map(|e| e.actor.as_str())
                .collect();
            actors.sort_unstable();
            assert_eq!(actors, ["left", "right"]);
        }
    }
}

#[test]
fn owner_only_removal_and_reapplication_are_independent_in_forks() {
    let mut s = scenario(
        vec![unit("left", 100.), unit("right", 90.)],
        vec![vec![unit("target", 1.)]],
    );
    s.max_actions = 1;
    damage_mark(&mut s, NAME, 0.);
    damage_mark(&mut s, "共鸣/010", 0.);
    s.mechanics.triggers.extend([
        opening(
            "left",
            vec![
                apply(NAME, 2., Target::AllEnemies),
                apply("共鸣/010", 4., Target::AllEnemies),
            ],
        ),
        opening("right", vec![apply(NAME, 3., Target::AllEnemies)]),
    ]);
    let remove = |from_any_source| Effect::RemoveModifier {
        id: NAME.into(),
        from_any_source,
        target: Target::AllEnemies,
    };
    s.allies[0].actions = vec![
        action(
            "one",
            vec![remove(false), apply(NAME, 1., Target::AllEnemies)],
        ),
        Action {
            kind: ActionKind::Skill,
            ..action("all", vec![remove(true)])
        },
    ];
    let mut root = BattleSession::new(&s, 42).unwrap();
    let decision = loop {
        let BattleStep::Decision(d) = root.advance().unwrap() else {
            panic!("missing turn")
        };
        let id = d.id;
        if !d.legal.is_empty() {
            break d.clone();
        }
        root.submit(id, None).unwrap();
    };
    for index in [1, 0] {
        let mut child = root.fork().unwrap();
        let op = decision
            .legal
            .iter()
            .find(|o| o.action == index)
            .unwrap()
            .clone();
        child.submit(decision.id, Some(op)).unwrap();
        while let BattleStep::Decision(d) = child.advance().unwrap() {
            let id = d.id;
            child.submit(id, None).unwrap();
        }
        let result = child.into_result().unwrap();
        let mods = &state(&result, "target").modifiers;
        assert!(mods.iter().any(|m| m.id == "共鸣/010" && m.stacks == 4));
        if index == 1 {
            assert_eq!(mods.len(), 1)
        } else {
            assert_eq!(mods.len(), 3);
            for (source, count) in [("left", 1), ("right", 3)] {
                assert!(mods
                    .iter()
                    .any(|m| m.id == NAME && m.source == source && m.stacks == count));
            }
        }
    }
}

#[test]
fn names_and_indices_above_one_byte_do_not_wrap() {
    let mut s = scenario(vec![unit("owner", 100.)], vec![vec![unit("target", 1.)]]);
    s.max_actions = 1;
    for i in 1..=257 {
        let name = format!("slot-{i:03}");
        s.allies[0].actions.push(follow(&name, f64::from(i)));
        damage_mark(&mut s, &name, 0.);
    }
    s.mechanics.triggers.push(opening(
        "owner",
        vec![
            apply("slot-001", 1., Target::SelfUnit),
            apply("slot-257", 2., Target::SelfUnit),
            request("slot-257"),
        ],
    ));
    let result = simulate(&s, 42).unwrap();
    close(state(&result, "target").hp, 743.);
    let mods = &state(&result, "owner").modifiers;
    assert_eq!(mods.len(), 2);
    for (name, amount) in [("slot-001", 1), ("slot-257", 2)] {
        assert!(mods.iter().any(|m| m.id == name && m.stacks == amount));
    }
}

#[test]
fn missing_action_cannot_resolve_to_a_teammates_move_or_to_zero() {
    let mut s = scenario(
        vec![unit("left", 100.), unit("right", 90.)],
        vec![vec![unit("target", 1.)]],
    );
    s.allies[1].actions.push(follow(NAME, 31.));
    s.mechanics
        .triggers
        .push(opening("left", vec![request(NAME)]));
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains(NAME), "{error}");
}

#[test]
fn a_phase_change_rebinds_names_and_dispatches_only_matching_listeners() {
    let mut hero = unit("hero", 110.);
    hero.actions = vec![action(NAME, vec![damage(1500., Target::AllEnemies)])];
    let mut boss = unit("boss", 5.);
    boss.actions.push(follow(NAME, 200.));
    let mut s = scenario(vec![hero], vec![vec![boss]]);
    s.max_actions = 2;
    s.mechanics.enemy_phases.insert(
        "boss".into(),
        vec![EnemyPhase {
            max_hp: 500.,
            toughness: None,
            clear_modifiers: false,
            actions: Some(vec![idle(), follow("other", 300.), follow(NAME, 31.)]),
        }],
    );
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::EnemyPhaseChanged,
        subject: Some("boss".into()),
        ..opening("boss", vec![request(NAME)])
    });
    for (subject, name, amount) in [
        ("boss", NAME, 7.),
        ("hero", NAME, 3.),
        ("boss", "other", 20.),
        ("hero", "unregistered", 40.),
    ] {
        s.mechanics.triggers.push(Trigger {
            event: BattleEvent::ActionEnd,
            subject: Some(subject.into()),
            action: Some(name.into()),
            ..opening(
                "hero",
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount,
                }],
            )
        });
    }
    let result = simulate(&s, 42).unwrap();
    close(state(&result, "hero").hp, 969.);
    close(state(&result, "hero").energy, 10.);
    assert_eq!(state(&result, "boss").phase, 2);
}

#[test]
fn different_scenarios_can_assign_different_definitions_to_the_same_name() {
    for reverse in [false, true, false] {
        let mut s = scenario(vec![unit("owner", 100.)], vec![vec![unit("target", 1.)]]);
        s.max_actions = 1;
        if reverse {
            damage_mark(&mut s, "000", 0.);
        }
        damage_mark(&mut s, NAME, if reverse { 0.75 } else { 0.25 });
        s.mechanics
            .triggers
            .push(opening("owner", vec![apply(NAME, 2., Target::SelfUnit)]));
        s.allies[0].actions = vec![action(
            "strike",
            vec![
                Effect::SetDynamicValue {
                    key: "seen".into(),
                    target: Target::SelfUnit,
                    value: E::ModifierStacks {
                        id: NAME.into(),
                        target: Target::SelfUnit,
                    },
                },
                Effect::Conditional {
                    condition: Condition::HasModifier {
                        id: NAME.into(),
                        target: Target::SelfUnit,
                    },
                    then_effects: vec![damage(100., Target::AllEnemies)],
                    else_effects: vec![],
                },
            ],
        )];
        let result = simulate(&s, 42).unwrap();
        close(
            state(&result, "target").hp,
            if reverse { 750. } else { 850. },
        );
        close(state(&result, "owner").dynamic_values[&"seen".into()], 2.);
    }
}

#[test]
fn duplicate_names_preserve_declaration_order_and_unique_request_errors() {
    let mut owner = unit("owner", 100.);
    owner.actions.extend([follow(NAME, 13.), follow(NAME, 51.)]);
    let mut s = scenario(vec![owner], vec![vec![unit("target", 1.)]]);
    s.max_actions = 1;
    s.mechanics
        .triggers
        .push(opening("owner", vec![request(NAME)]));
    let result = simulate(&s, 42).unwrap();
    close(state(&result, "target").hp, 987.);
    s.mechanics.triggers[0].effects = vec![Effect::RequestUniqueFollowUp {
        action: NAME.into(),
        inherit_primary: false,
    }];
    let message = simulate(&s, 42).unwrap_err();
    assert!(
        message.contains("unique follow-up") && message.contains(NAME),
        "{message}"
    );
}
