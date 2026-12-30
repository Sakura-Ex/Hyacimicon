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

fn opening(actor: UnitId, effects: Vec<Effect>) -> Trigger {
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
    named_request(RequestKind::FollowUp, name)
}

fn named_request(kind: RequestKind, name: &str) -> Effect {
    Effect::Request {
        kind,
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
        let left_id = UnitId(usize::from(swap));
        let right_id = UnitId(usize::from(!swap));
        let mut left = unit(left_id, 100.);
        let mut right = unit(right_id, 90.);
        left.actions
            .extend([follow(NAME, 11.), follow("other", 111.)]);
        right
            .actions
            .extend([follow("other", 222.), follow(NAME, 23.)]);
        let mut party = vec![left, right];
        if swap {
            party.reverse();
        }
        let mut s = scenario(party, vec![vec![unit(UnitId(2), 1.)]]);
        s.max_actions = 2;
        damage_mark(&mut s, NAME, 0.);
        for (actor, amount) in [(left_id, 2.), (right_id, 3.)] {
            s.mechanics.triggers.push(opening(
                actor,
                vec![apply(NAME, amount, Target::AllEnemies), request(NAME)],
            ));
        }
        let result = simulate(&s, 42).unwrap();
        let target = state(&result, UnitId(2));
        close(target.hp, 966.);
        assert_eq!(target.modifiers.len(), 2);
        for (actor, amount) in [(left_id, 2), (right_id, 3)] {
            assert!(target
                .modifiers
                .iter()
                .any(|m| m.id == NAME && m.source == EventId::Unit(actor) && m.stacks == amount));
        }
        #[cfg(feature = "diagnostics")]
        {
            let mut session = BattleSession::with_trace(&s, 42, true).unwrap();
            while let BattleStep::Decision(d) = session.advance().unwrap() {
                let (id, op) = (d.id, d.legal.first().cloned());
                session.submit(id, op).unwrap();
            }
            let trace = session.into_result().unwrap();
            let actors: Vec<_> = trace
                .events
                .iter()
                .filter(|e| e.kind == "damage" && e.action.as_deref() == Some(NAME))
                .map(|e| e.actor.clone())
                .collect();
            assert_eq!(actors.len(), 2);
            assert!(actors.contains(&EventId::Unit(left_id)));
            assert!(actors.contains(&EventId::Unit(right_id)));
        }
    }
}

#[test]
fn owner_only_removal_and_reapplication_are_independent_in_forks() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    damage_mark(&mut s, NAME, 0.);
    damage_mark(&mut s, "共鸣/010", 0.);
    s.mechanics.triggers.extend([
        opening(
            UnitId(0),
            vec![
                apply(NAME, 2., Target::AllEnemies),
                apply("共鸣/010", 4., Target::AllEnemies),
            ],
        ),
        opening(UnitId(1), vec![apply(NAME, 3., Target::AllEnemies)]),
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
        let mods = &state(&result, UnitId(2)).modifiers;
        assert!(mods.iter().any(|m| m.id == "共鸣/010" && m.stacks == 4));
        if index == 1 {
            assert_eq!(mods.len(), 1)
        } else {
            assert_eq!(mods.len(), 3);
            for (source, count) in [(UnitId(0), 1), (UnitId(1), 3)] {
                assert!(mods.iter().any(|m| m.id == NAME
                    && m.source == EventId::Unit(source)
                    && m.stacks == count));
            }
        }
    }
}

#[test]
fn names_and_indices_above_one_byte_do_not_wrap() {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    for i in 1..=257 {
        let name = format!("slot-{i:03}");
        s.allies[0].actions.push(follow(&name, f64::from(i)));
        damage_mark(&mut s, &name, 0.);
    }
    s.mechanics.triggers.push(opening(
        UnitId(0),
        vec![
            apply("slot-001", 1., Target::SelfUnit),
            apply("slot-257", 2., Target::SelfUnit),
            request("slot-257"),
        ],
    ));
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(1)).hp, 743.);
    let mods = &state(&result, UnitId(0)).modifiers;
    assert_eq!(mods.len(), 2);
    for (name, amount) in [("slot-001", 1), ("slot-257", 2)] {
        assert!(mods.iter().any(|m| m.id == name && m.stacks == amount));
    }
}

#[test]
fn missing_action_cannot_resolve_to_a_teammates_move_or_to_zero() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 90.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.allies[1].actions.push(follow(NAME, 31.));
    s.mechanics
        .triggers
        .push(opening(UnitId(0), vec![request(NAME)]));
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains(NAME), "{error}");
}

#[test]
fn one_request_binds_each_recipients_own_follow_up_slot() {
    let mut first = unit(UnitId(0), 100.);
    let mut second = unit(UnitId(1), 90.);
    first.actions = vec![action(NAME, vec![]), follow(NAME, 11.)];
    second.actions = vec![follow(NAME, 31.), action(NAME, vec![])];
    let mut s = scenario(vec![first, second], vec![vec![unit(UnitId(2), 1.)]]);
    s.max_actions = 2;
    s.mechanics.triggers.push(opening(
        UnitId(0),
        vec![Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some(NAME.into()),
            target: Target::AllAllies,
        }],
    ));
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(2)).hp, 958.);
}

#[test]
fn a_phase_change_rebinds_names_and_dispatches_only_matching_listeners() {
    let mut hero = unit(UnitId(0), 110.);
    hero.actions = vec![action(NAME, vec![damage(1500., Target::AllEnemies)])];
    let mut boss = unit(UnitId(1), 5.);
    boss.actions
        .push(action(NAME, vec![damage(200., Target::AllEnemies)]));
    let mut s = scenario(vec![hero], vec![vec![boss]]);
    s.max_actions = 2;
    s.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 500.,
            toughness: None,
            clear_modifiers: false,
            actions: Some(vec![idle(), follow("other", 300.), follow(NAME, 31.)]),
        }],
    );
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::EnemyPhaseChanged,
        subject: Some(UnitId(1).into()),
        ..opening(UnitId(1), vec![request(NAME)])
    });
    s.mechanics
        .set_insert_ability_priority(UnitId(1), NAME, InsertAbilityPriority::EnemyAttack);
    for (subject, name, amount) in [
        (UnitId(1), NAME, 7.),
        (UnitId(0), NAME, 3.),
        (UnitId(1), "other", 20.),
        (UnitId(0), "unregistered", 40.),
    ] {
        s.mechanics.triggers.push(Trigger {
            event: BattleEvent::ActionEnd,
            subject: Some(subject.into()),
            action: Some(name.into()),
            ..opening(
                UnitId(0),
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount,
                }],
            )
        });
    }
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(0)).hp, 969.);
    close(state(&result, UnitId(0)).energy, 10.);
    assert_eq!(state(&result, UnitId(1)).phase, 2);

    // 后续阶段可以声明该追击的优先级，首阶段的同名普攻不能代为执行。
    s.mechanics.triggers[0] = opening(UnitId(1), vec![request(NAME)]);
    let error = simulate(&s, 42).unwrap_err();
    assert!(
        error.contains(NAME) && error.contains("FollowUp") && error.contains("Basic"),
        "{error}"
    );
}

#[test]
fn different_scenarios_can_assign_different_definitions_to_the_same_name() {
    for reverse in [false, true, false] {
        let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_actions = 1;
        if reverse {
            damage_mark(&mut s, "000", 0.);
        }
        damage_mark(&mut s, NAME, if reverse { 0.75 } else { 0.25 });
        s.mechanics
            .triggers
            .push(opening(UnitId(0), vec![apply(NAME, 2., Target::SelfUnit)]));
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
            state(&result, UnitId(1)).hp,
            if reverse { 750. } else { 850. },
        );
        close(state(&result, UnitId(0)).dynamic_values[&"seen".into()], 2.);
    }
}

#[test]
fn duplicate_names_preserve_declaration_order_and_unique_request_errors() {
    let mut owner = unit(UnitId(0), 100.);
    owner.actions.extend([follow(NAME, 13.), follow(NAME, 51.)]);
    let mut s = scenario(vec![owner], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.mechanics
        .triggers
        .push(opening(UnitId(0), vec![request(NAME)]));
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(1)).hp, 987.);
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

#[test]
fn both_sides_of_a_target_score_bind_to_declared_units() {
    let mut scene = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    for (actor, target, value) in [
        (0, 2, 1.),
        (usize::MAX, 1, 1.),
        (0, 1, -1.),
        (0, 1, f64::NAN),
        (0, 1, f64::INFINITY),
    ] {
        scene.mechanics.target_scores = [(UnitId(actor), [(UnitId(target), value)].into())].into();
        assert!(
            matches!(BattleSession::new(&scene, 42), Err(e) if e.contains("target_scores")),
            "actor {actor}, target {target}, score {value}"
        );
        #[cfg(feature = "diagnostics")]
        if value.is_finite() {
            let bytes = serde_json::to_vec(&scene).unwrap();
            assert!(
                matches!(battle_core::diagnostics::ScenarioFile::from_slice(&bytes), Err(e) if e.contains("target_scores"))
            );
        }
    }
    scene.mechanics.target_scores = [(UnitId(0), [(UnitId(1), 0.)].into())].into();
    BattleSession::new(&scene, 42).unwrap();
}

#[test]
fn invalid_instance_cannot_create_an_inert_rule_or_owner() {
    let s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    let invalid = UnitId(2);
    for field in [
        "base_speed",
        "dynamic_values",
        "automatic_allies",
        "action_input_permissions",
        "controlled_summons",
    ] {
        let mut scene = s.clone();
        match field {
            "base_speed" => {
                scene.mechanics.base_speed.insert(invalid, 1.);
            }
            "dynamic_values" => {
                scene
                    .mechanics
                    .dynamic_values
                    .insert(invalid, [("a".into(), 1.)].into());
            }
            "automatic_allies" => {
                scene.mechanics.automatic_allies.insert(invalid);
            }
            "action_input_permissions" => {
                scene.mechanics.action_input_permissions.insert(
                    invalid,
                    [("wait".into(), InputPermission::Exclusive)].into(),
                );
            }
            "controlled_summons" => {
                scene
                    .mechanics
                    .controlled_summons
                    .insert("absent".into(), true);
            }
            _ => unreachable!(),
        }
        assert!(
            matches!(BattleSession::new(&scene, 42), Err(e) if e.contains(field)),
            "{field}"
        );
    }
}

#[test]
fn challenge_only_counts_defeated_enemies_that_have_entered() {
    for queued in [false, true] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.)],
            vec![vec![unit(UnitId(1), 1.)], vec![unit(UnitId(2), 1.)]],
        );
        if queued {
            let reserve = s.waves.pop().unwrap();
            s.waves[0].extend(reserve);
            s.mechanics.queue_capacity = Some(1);
        }
        s.max_av = 1.;
        s.mechanics
            .dynamic_values
            .insert(UnitId(0), [("reduction".into(), 3.)].into());
        s.mechanics.challenge_reduction = Some((UnitId(0), "reduction".into()));
        s.mechanics.challenge_weights = [(UnitId(1), 3), (UnitId(2), 97)].into();
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.termination, Termination::AvBudgetExhausted);
        assert_eq!(r.units.len(), 2);
        assert!(state(&r, UnitId(1)).alive);
        close(r.elapsed_av, 1.);

        s.max_av = 150.;
        s.allies[0].actions = vec![action("strike", vec![damage(1200., Target::AllEnemies)])];
        s.mechanics.challenge_weights = [(UnitId(1), 97), (UnitId(2), 3)].into();
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.termination, Termination::ChallengeProgressReached);
        assert!(!state(&r, UnitId(1)).alive);
        close(r.elapsed_av, 100.);
    }
}

#[test]
fn challenge_reduction_requires_a_participating_ally() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 100.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.mechanics.ally_positions = [BattleRow::Front, BattleRow::Back]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    s.mechanics.roster_only.insert(1);
    s.mechanics.challenge_reduction = Some((UnitId(1), "reduction".into()));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("challenge_reduction"));
}

#[test]
fn occupation_exclusions_bind_only_to_declared_enemies() {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.mechanics.hp_occupation = Some(HpOccupation {
        owner: UnitId(0),
        loss_ratio: 0.25,
        minimum: 0.1,
        phase_retention: 1.,
        phase_limit: 0.2,
        excluded: [UnitId(1)].into(),
    });
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 1000.);
    for invalid in [UnitId(0), UnitId(2), UnitId(usize::MAX)] {
        s.mechanics.hp_occupation.as_mut().unwrap().excluded = [invalid].into();
        assert!(
            matches!(BattleSession::new(&s,42), Err(e) if e.contains("hp_occupation.excluded"))
        );
    }
}

#[test]
fn same_id_cannot_be_reused_across_waves_or_shared_with_the_roster() {
    let valid = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 1.)], vec![unit(UnitId(2), 1.)]],
    );
    BattleSession::new(&valid, 42).unwrap();
    for invalid in [0, 1, 3, usize::MAX] {
        let mut input = valid.clone();
        input.waves[1][0].id = UnitId(invalid);
        let expected = format!("expected 2, got {invalid} in wave 2 slot 0");
        assert!(matches!(BattleSession::new(&input,42),Err(e) if e.contains(&expected)));
        #[cfg(feature = "diagnostics")]
        {
            let bytes = serde_json::to_vec(&input).unwrap();
            assert!(
                matches!(battle_core::diagnostics::ScenarioFile::from_slice(&bytes), Err(e) if e.contains(&expected))
            );
        }
    }
}

#[test]
fn planned_enemy_replacement_keeps_slot_weight_and_releases_only_that_instances_rules() {
    let (ally, first, second) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(ally, 100.)],
        vec![vec![unit(first, 80.)], vec![unit(second, 80.)]],
    );
    let m = &mut s.mechanics;
    m.challenge_weights.extend([(first, 5), (second, 17)]);
    for id in [first, second] {
        m.action_input_permissions
            .insert(id, [("wait".into(), InputPermission::Exclusive)].into());
        m.boss_enemies.insert(id);
        m.toughness_bars.insert(id, 3);
        m.register_variable_key(id, VariableKey::new(0, "original"))
            .unwrap();
        m.dynamic_values
            .entry(id)
            .or_default()
            .insert("original".into(), 1.);
        m.target_scores.entry(ally).or_default().insert(id, 4.);
        m.triggers.push(opening(id, vec![]));
        m.priority_triggers.entry(1).or_default().push(Trigger {
            subject: Some(EventId::Timer {
                owner: id,
                key: "clock".into(),
            }),
            ..opening(ally, vec![])
        });
    }
    m.triggers.push(Trigger {
        subject: Some(EventId::Unit(second)),
        ..opening(ally, vec![])
    });
    m.triggers.push(Trigger {
        owner: EventId::Axis("2".into()),
        ..opening(ally, vec![])
    });
    m.action_input_permissions.entry(ally).or_default().insert(
        "wait".into(),
        InputPermission::HideCustom {
            registrant: Some(second),
        },
    );
    let mut visited = Vec::new();
    s.replace_planned_enemies(|index, original| {
        visited.push((index, original.id));
        (index == 1).then(|| unit(UnitId(99), 120.))
    })
    .unwrap();
    assert_eq!(visited, [(0, first), (1, second)]);
    assert_eq!(s.waves[0][0].id, first);
    assert_eq!(s.waves[1][0].id, second);
    close(s.waves[0][0].stats.speed, 80.);
    close(s.waves[1][0].stats.speed, 120.);
    let m = &mut s.mechanics;
    assert_eq!(m.toughness_bars, [(first, 3)].into());
    assert_eq!(
        m.action_input_permissions[&first]["wait"],
        InputPermission::Exclusive
    );
    assert!(!m.action_input_permissions.contains_key(&second));
    assert_eq!(
        m.action_input_permissions[&ally]["wait"],
        InputPermission::HideCustom { registrant: None }
    );
    assert_eq!(m.challenge_weights[&first], 5);
    assert_eq!(m.challenge_weights[&second], 17);
    assert_eq!(m.boss_enemies.iter().copied().collect::<Vec<_>>(), [first]);
    assert!(!m.dynamic_values.contains_key(&second));
    assert_eq!(m.dynamic_values[&first][&"original".into()], 1.);
    assert_eq!(
        m.target_scores[&ally].keys().copied().collect::<Vec<_>>(),
        [first]
    );
    assert_eq!(m.triggers.len(), 2);
    assert_eq!(m.triggers[0].owner, EventId::Unit(first));
    assert_eq!(m.triggers[1].owner, EventId::Axis("2".into()));
    assert_eq!(m.priority_triggers[&1].len(), 1);
    assert_eq!(
        m.priority_triggers[&1][0].subject,
        Some(EventId::Timer {
            owner: first,
            key: "clock".into()
        })
    );
    m.register_variable_key(second, VariableKey::new(0, "replacement"))
        .unwrap();
    assert!(m
        .register_variable_key(first, VariableKey::new(0, "replacement"))
        .is_err());
}

#[test]
fn planned_enemy_replacement_keeps_the_reserve_slot_but_drops_shared_hp() {
    let (owner, replaced, other) = (UnitId(1), UnitId(2), UnitId(3));
    let mut hero = unit(UnitId(0), 200.);
    hero.actions = vec![action("hit", vec![damage(100., Target::EnemyLowestHp)])];
    let mut s = scenario(
        vec![hero],
        vec![vec![
            unit(owner, 10.),
            unit(replaced, 10.),
            unit(other, 10.),
        ]],
    );
    s.max_actions = 1;
    s.mechanics.enemy_reserves = [(replaced, owner), (other, owner)].into();
    s.mechanics.shared_hp_reserves = [replaced, other].into();
    s.mechanics.triggers.push(opening(
        owner,
        vec![Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::BeforeCaster,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    ));
    s.replace_planned_enemies(|_, old| {
        (old.id == replaced).then(|| Unit {
            initial_hp: 500.,
            ..unit(UnitId(9), 10.)
        })
    })
    .unwrap();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, owner).hp, 1000.);
    close(state(&r, replaced).hp, 400.);
    assert_eq!(s.mechanics.shared_hp_reserves, [other].into());
}

fn detached_reserves() -> Scenario {
    let (owner, first, second) = (UnitId(1), UnitId(2), UnitId(3));
    let mut hero = unit(UnitId(0), 200.);
    hero.actions = vec![action("sweep", vec![damage(100., Target::AllEnemies)])];
    let mut s = scenario(
        vec![hero],
        vec![vec![unit(owner, 10.), unit(first, 10.), unit(second, 10.)]],
    );
    s.max_actions = 1;
    s.mechanics.enemy_reserves = [(first, owner), (second, owner)].into();
    let _ = damage_mark(&mut s, "duel", 0.);
    s.mechanics.detached_formations.insert(
        owner,
        DetachedFormation {
            members: [first, second].into(),
            participant_status: "duel".into(),
            redirect: vec![ActionKind::Skill],
        },
    );
    BattleSession::new(&s, 1).unwrap();
    s
}

#[test]
fn replacing_an_enemy_discards_its_detached_formation_before_new_rules_are_installed() {
    let (owner, first) = (UnitId(1), UnitId(2));
    for shared in [false, true] {
        let mut s = detached_reserves();
        s.replace_planned_enemies(|_, old| (old.id == owner).then(|| unit(UnitId(9), 20.)))
            .unwrap();
        if shared {
            s.mechanics.shared_hp_reserves.insert(first);
        }
        s.mechanics.triggers.push(opening(
            owner,
            vec![Effect::SummonEnemy {
                nearest_end: false,
                inherit_hp: false,
                delay_ratio: 1.,
            }],
        ));
        let result = simulate(&s, 1).unwrap();
        let hp = if shared { 800. } else { 900. };
        close(state(&result, owner).hp, hp);
        close(state(&result, first).hp, hp);
        assert!(s.mechanics.detached_formations.is_empty());
    }
}

#[test]
fn replacing_a_detached_reserve_keeps_other_members_and_releases_the_last_empty_group() {
    let (owner, first, second) = (UnitId(1), UnitId(2), UnitId(3));
    let mut s = detached_reserves();
    for id in [first, second] {
        s.replace_planned_enemies(|_, old| (old.id == id).then(|| unit(UnitId(9), 20.)))
            .unwrap();
        assert_eq!(s.mechanics.enemy_reserves[&id], owner);
        if id == first {
            assert_eq!(
                s.mechanics.detached_formations[&owner].members,
                [second].into()
            );
        } else {
            assert!(s.mechanics.detached_formations.is_empty());
        }
        s.mechanics.shared_hp_reserves.insert(id);
        BattleSession::new(&s, 1).unwrap();
    }
}

#[test]
fn planned_enemy_replacement_validates_before_consuming_rolls() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 80.), unit(UnitId(1), 80.)]],
    );
    assert!(s
        .replace_planned_enemies(|_, _| panic!("invalid scene must not consume a roll"))
        .is_err());
}

#[test]
fn later_phase_modifier_gates_are_checked_before_the_first_turn() {
    let boss = UnitId(1);
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(boss, 50.)]]);
    let phase = EnemyPhase {
        max_hp: 500.,
        toughness: None,
        clear_modifiers: false,
        actions: None,
    };
    s.mechanics.enemy_phases.insert(
        boss,
        vec![
            phase.clone(),
            EnemyPhase {
                actions: Some(vec![action("phase3_skill", vec![])]),
                ..phase
            },
        ],
    );
    s.mechanics.action_modifier_requirements.insert(
        boss,
        [("phase3_skill".into(), ("missing_modifier".into(), true))].into(),
    );
    assert!(matches!(BattleSession::new(&s,42), Err(e)
        if e.contains("missing_modifier") && e.contains("UnitId(1)")));
}

#[test]
fn nested_unknown_status_is_rejected_before_execution() {
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.allies[0].actions.push(follow("unused", 1.));
    s.allies[0]
        .actions
        .last_mut()
        .unwrap()
        .effects
        .push(Effect::Conditional {
            condition: Condition::AfterFirstWave,
            then_effects: vec![apply("missing_nested", 1., Target::SelfUnit)],
            else_effects: vec![],
        });
    assert!(matches!(BattleSession::new(&s,42),Err(e) if e.contains("missing_nested")));
}

#[test]
fn self_request_cannot_borrow_another_units_skill() {
    let mut left = unit(UnitId(0), 100.);
    left.actions[0].effects.push(request(NAME));
    let mut right = unit(UnitId(1), 90.);
    right.actions.push(follow(NAME, 23.));
    let s = scenario(vec![left, right], vec![vec![unit(UnitId(2), 1.)]]);
    assert!(matches!(BattleSession::new(&s,42),Err(e) if e.contains(NAME)));
}

#[test]
fn nested_writes_require_configured_modifiers_even_for_builtin_break_ids() {
    for (name, effect) in [
        (
            "missing_mark",
            Effect::RedistributeModifier {
                id: "missing_mark".into(),
                from_exit: false,
            },
        ),
        ("break/burn", apply("break/burn", 1., Target::SelfUnit)),
    ] {
        let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
        s.allies[0].actions[0].effects.push(Effect::Conditional {
            condition: Condition::AfterFirstWave,
            then_effects: vec![effect],
            else_effects: vec![],
        });
        assert!(
            matches!(BattleSession::new(&s,42),Err(e) if e.contains(name)),
            "{name}"
        );
    }
}

#[test]
fn a_custom_registrant_belongs_to_the_declared_lineup() {
    let owner = UnitId(0);
    let enemy = UnitId(1);
    let mut s = scenario(vec![unit(owner, 100.)], vec![vec![unit(enemy, 1.)]]);
    let permission = |registrant| InputPermission::HideCustom { registrant };
    for registrant in [None, Some(owner), Some(UnitId(2))] {
        s.mechanics
            .action_input_permissions
            .insert(enemy, [("wait".into(), permission(registrant))].into());
        let result = BattleSession::new_player(&s, 42);
        if registrant == Some(UnitId(2)) {
            assert!(matches!(result, Err(e) if e.contains("action_input_permissions")));
        } else {
            result.unwrap();
        }
    }
}

fn shared_name_scene(reverse: bool) -> Scenario {
    let id = UnitId(0);
    let mut owner = unit(id, 100.);
    owner.initial_energy = 100.;
    owner.actions = vec![
        action(NAME, vec![damage(10., Target::AllEnemies)]),
        Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action(NAME, vec![damage(20., Target::AllEnemies)])
        },
        follow(NAME, 30.),
    ];
    if reverse {
        owner.actions.reverse();
    }
    let mut s = scenario(vec![owner], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    s.mechanics.trigger_only_ultimates.insert(id);
    s
}

#[test]
fn named_requests_use_the_matching_kind_in_either_definition_order() {
    let id = UnitId(0);
    for reverse in [false, true] {
        for (kind, energy, hp) in [
            (RequestKind::Ultimate, 0., 980.),
            (RequestKind::FreeUltimate, 100., 980.),
            (RequestKind::ExtraTurn, 100., 990.),
            (RequestKind::FollowUp, 100., 970.),
        ] {
            let mut s = shared_name_scene(reverse);
            if kind == RequestKind::Ultimate {
                // 同名普攻和付费终结技，保留正常登记窗口。
                s.allies[0]
                    .actions
                    .retain(|a| a.kind != ActionKind::FollowUp);
                s.mechanics.trigger_only_ultimates.clear();
            }
            if kind != RequestKind::FollowUp {
                s.mechanics.set_insert_action_priority(
                    id,
                    kind,
                    NAME,
                    InsertActionPriority::Normal,
                );
            }
            s.mechanics
                .triggers
                .push(opening(id, vec![named_request(kind, NAME)]));
            let r = simulate(&s, 42).unwrap();
            assert_eq!(
                (state(&r, id).energy, state(&r, UnitId(1)).hp),
                (energy, hp),
                "{kind:?}, reverse={reverse}"
            );
        }
    }
}

#[test]
fn an_extra_turn_uses_the_first_turn_action_and_keeps_its_own_priority() {
    let id = UnitId(0);
    for skill_first in [false, true] {
        let mut s = shared_name_scene(true);
        let actions = &mut s.allies[0].actions;
        actions.push(Action {
            kind: ActionKind::Skill,
            ..action(NAME, vec![damage(40., Target::AllEnemies)])
        });
        if skill_first {
            actions.swap(2, 3);
        }
        s.mechanics.set_insert_action_priority(
            id,
            RequestKind::Ultimate,
            NAME,
            InsertActionPriority::Chain,
        );
        s.mechanics.set_insert_action_priority(
            id,
            RequestKind::ExtraTurn,
            NAME,
            InsertActionPriority::Normal,
        );
        s.mechanics.triggers.push(opening(
            id,
            vec![
                named_request(RequestKind::Ultimate, NAME),
                named_request(RequestKind::ExtraTurn, NAME),
            ],
        ));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, id).energy, 100.);
        assert_eq!(
            state(&r, UnitId(1)).hp,
            if skill_first { 960. } else { 990. }
        );
    }
}

#[test]
fn a_name_of_the_wrong_kind_is_rejected_in_local_and_runtime_requests() {
    let id = UnitId(0);
    for (kind, wrong) in [
        (RequestKind::Ultimate, ActionKind::Basic),
        (RequestKind::FreeUltimate, ActionKind::Skill),
        (RequestKind::ExtraTurn, ActionKind::FollowUp),
        (RequestKind::FollowUp, ActionKind::Basic),
        (RequestKind::FollowUp, ActionKind::InsertEffects),
    ] {
        let mut s = shared_name_scene(false);
        s.allies[0].actions = vec![
            idle(),
            Action {
                kind: wrong,
                ..action(NAME, vec![])
            },
        ];
        let effect = named_request(kind, NAME);
        s.mechanics.triggers.push(opening(id, vec![effect.clone()]));
        let runtime = simulate(&s, 42).unwrap_err();
        s.mechanics.triggers.clear();
        s.allies[0].actions[0].effects = vec![effect];
        let local = BattleSession::new(&s, 42)
            .err()
            .expect("invalid self request");
        for message in [local, runtime] {
            assert!(
                message.contains(NAME)
                    && message.contains(&format!("{kind:?}"))
                    && message.contains(&format!("{wrong:?}")),
                "{message}"
            );
        }
    }
}

#[test]
fn priority_requires_a_compatible_slot_even_if_the_name_exists() {
    for (kind, wrong) in [
        (RequestKind::Ultimate, ActionKind::Basic),
        (RequestKind::FreeUltimate, ActionKind::Skill),
        (RequestKind::ExtraTurn, ActionKind::Ultimate),
        (RequestKind::ExtraSkill, ActionKind::FollowUp),
        (RequestKind::FollowUp, ActionKind::FollowUp),
    ] {
        let mut s = shared_name_scene(false);
        s.allies[0].actions = vec![Action {
            kind: wrong,
            ..action(NAME, vec![])
        }];
        s.mechanics
            .set_insert_action_priority(UnitId(0), kind, NAME, InsertActionPriority::Normal);
        let error = BattleSession::new(&s, 42).err().expect("invalid priority");
        assert!(
            error.contains("insert_action_priorities")
                && error.contains(NAME)
                && error.contains(&format!("{kind:?}")),
            "{error}"
        );
    }
}

#[test]
fn persistent_extra_turn_binds_a_skill_even_when_a_basic_matches_first() {
    let mut s = shared_name_scene(false);
    s.mechanics.persistent_listeners.push(PersistentListener {
        owner: UnitId(0),
        condition: Condition::HasLivingEnemy,
        response: PersistentResponse::ExtraTurnSkill {
            action: NAME.into(),
        },
    });
    assert!(matches!(BattleSession::new(&s, 42), Err(e) if e.contains("extra-turn skill")));
    s.allies[0].actions.push(Action {
        kind: ActionKind::Skill,
        ..action(NAME, vec![damage(40., Target::AllEnemies)])
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, UnitId(1)).hp, 960.);
}

#[test]
fn registered_ultimate_and_free_replay_keep_the_exact_slot() {
    let mut s = shared_name_scene(false);
    s.mechanics.trigger_only_ultimates.clear();
    s.max_actions = 2;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action(
            NAME,
            vec![Effect::Conditional {
                condition: Condition::IsFreeUltimate,
                then_effects: vec![damage(7., Target::AllEnemies)],
                else_effects: vec![
                    damage(40., Target::AllEnemies),
                    Effect::ReplayUltimateOrExtraTurn,
                ],
            }],
        )
    });
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("missing ultimate registration");
    };
    let id = d.id;
    let second = d.legal.iter().find(|op| op.action == 3).unwrap().clone();
    session.submit(id, Some(second)).unwrap();
    let r = session
        .run_with_choices(&mut || false, &mut |_, _| None)
        .unwrap();
    assert_eq!((r.actions, state(&r, UnitId(0)).energy), (2, 0.));
    close(state(&r, UnitId(1)).hp, 953.);
}

#[test]
fn an_unaffordable_request_cannot_switch_to_another_matching_slot() {
    let mut s = shared_name_scene(false);
    s.max_av = 1.;
    s.allies[0].initial_energy = 0.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        ..action(NAME, vec![damage(40., Target::AllEnemies)])
    });
    s.mechanics.triggers.push(opening(
        UnitId(0),
        vec![named_request(RequestKind::Ultimate, NAME)],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 0);
    close(state(&r, UnitId(1)).hp, 1000.);
}
