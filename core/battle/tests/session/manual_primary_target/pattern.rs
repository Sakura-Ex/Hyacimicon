//! 对每个合法中心核对最终命中名单，包括两端和只剩一个单位的阵列。
use super::*;
use battle_core::expression::TargetContextField;

fn primary_damage() -> Effect {
    Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: Expression::TargetContext {
            field: TargetContextField::IsPrimary,
        },
        flat: Expression::Constant { value: 2. },
        hits: 1,
        can_crit: false,
        target: Target::ContextTarget,
    }
}

#[test]
fn single_and_blast_follow_every_manual_center_including_both_edges() {
    for size in 1..=5 {
        let ids = (1..=size).map(UnitId).collect::<Vec<_>>();
        for pattern in [TargetPattern::Single, TargetPattern::Blast] {
            let mut hero = unit(UnitId(0), 100.);
            hero.actions = vec![action(
                "cast",
                vec![pattern.with_effects(TargetSide::Opposing, vec![primary_damage()])],
            )];
            let enemies = ids.iter().map(|&id| unit(id, 1.)).collect();
            let mut s = scenario(vec![hero], vec![enemies]);
            s.max_actions = 1;
            for (center, &chosen) in ids.iter().enumerate() {
                let mut battle = BattleSession::new_player(&s, 42).unwrap();
                let d = next_turn(&mut battle);
                let op = d.legal[0].clone();
                assert_eq!(battle.legal_primary_targets(d.id, &op).unwrap(), ids);
                battle.submit_targeted(d.id, op, chosen).unwrap();
                let result = finish_without_inserts(battle);
                for (slot, &id) in ids.iter().enumerate() {
                    let hp = match slot.abs_diff(center) {
                        0 => 988.,
                        1 if pattern == TargetPattern::Blast => 998.,
                        _ => 1000.,
                    };
                    assert_eq!(
                        state(&result, id).hp,
                        hp,
                        "{pattern:?} {size} {center} {slot}"
                    );
                }
            }
        }
    }
}

#[test]
fn friendly_blast_uses_the_chosen_ally_and_only_its_neighbors() {
    let ids = (0..4).map(UnitId).collect::<Vec<_>>();
    let mut allies = ids.iter().map(|&id| unit(id, 1.)).collect::<Vec<_>>();
    allies[0].stats.speed = 100.;
    allies[0].actions = vec![action(
        "recharge",
        vec![TargetPattern::Blast.with_effects(
            TargetSide::Friendly,
            vec![Effect::Energy {
                target: Target::ContextTarget,
                amount: 4.,
            }],
        )],
    )];
    let mut s = scenario(allies, vec![vec![unit(UnitId(4), 1.)]]);
    s.max_actions = 1;
    for (center, &chosen) in ids.iter().enumerate() {
        let mut battle = BattleSession::new_player(&s, 42).unwrap();
        let d = next_turn(&mut battle);
        let op = d.legal[0].clone();
        assert_eq!(battle.legal_primary_targets(d.id, &op).unwrap(), ids);
        battle.submit_targeted(d.id, op, chosen).unwrap();
        let result = finish_without_inserts(battle);
        for (slot, &id) in ids.iter().enumerate() {
            let expected = if slot.abs_diff(center) <= 1 { 4. } else { 0. };
            common::close(state(&result, id).energy, expected);
        }
    }
}

#[test]
fn a_group_keeps_its_declared_scope_against_one_enemy() {
    let selection = TargetPattern::All.selection(TargetSide::Opposing);
    assert_eq!(selection.pattern(), Some(TargetPattern::All));
    let random = TargetSelection {
        order: TargetOrder::Random,
        count: Some(1),
        ..selection
    };
    assert_eq!(random.pattern(), None);
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action(
        "area",
        vec![TargetPattern::All.with_effects(
            TargetSide::Opposing,
            vec![damage(7., Target::ContextTarget)],
        )],
    )];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_actions = 1;
    assert_eq!(
        s.allies[0].actions[0].target_pattern(),
        Some(TargetPattern::All)
    );
    let mut battle = BattleSession::new_player(&s, 42).unwrap();
    let d = next_turn(&mut battle);
    let op = d.legal[0].clone();
    assert!(battle
        .optional_primary_targets(d.id, &op)
        .unwrap()
        .is_empty());
    battle.submit(d.id, Some(op)).unwrap();
    let result = finish_without_inserts(battle);
    common::close(state(&result, UnitId(1)).hp, 993.);
}

/// 主目标落在最左侧。后续随机一击必须与原生单体效果使用同一抽取结果。
#[test]
fn submitting_without_a_target_keeps_default_selection_and_the_next_random_draw() {
    let run = |first: Effect, seed| {
        let mut hero = unit(UnitId(0), 100.);
        hero.actions = vec![action(
            "cast",
            vec![first, damage(100., Target::EnemyRandomUniform)],
        )];
        let mut enemies = (1..=4).map(|i| unit(UnitId(i), 1.)).collect::<Vec<_>>();
        enemies[0].initial_hp = 500.;
        let mut s = scenario(vec![hero], vec![enemies]);
        s.max_actions = 1;
        let mut battle = BattleSession::new_player(&s, seed).unwrap();
        let d = next_turn(&mut battle);
        battle.submit(d.id, Some(d.legal[0].clone())).unwrap();
        let result = finish_without_inserts(battle);
        [1, 2, 3, 4].map(|i| state(&result, UnitId(i)).hp)
    };
    for seed in [0, 1, 42, 49, u64::MAX] {
        let expected = run(damage(7., Target::AbilityTarget), seed);
        assert!(expected[0] == 493. || expected[0] == 393.);
        for pattern in [
            TargetPattern::Single,
            TargetPattern::Blast,
            TargetPattern::All,
        ] {
            let effect = pattern.with_effects(
                TargetSide::Opposing,
                vec![damage(7., Target::ContextTarget)],
            );
            let actual = run(effect, seed);
            let mut hp = expected;
            match pattern {
                TargetPattern::Single => {}
                TargetPattern::Blast => hp[1] -= 7.,
                TargetPattern::All => hp[1..].iter_mut().for_each(|v| *v -= 7.),
            }
            assert_eq!(actual, hp, "{pattern:?} seed {seed}");
        }
    }
}

#[test]
fn default_ally_selection_keeps_an_edge_center_beside_a_gap() {
    use BattlePosition::Line;
    use BattleRow::{Back, Front};
    let mut allies = (0..4).map(|i| unit(UnitId(i), 1.)).collect::<Vec<_>>();
    allies[0].stats.speed = 100.;
    allies[2].initial_hp = 400.;
    // 最左边的 2 血量最低。右边一格为空，另一排的 3 在 1 号格。
    let mut s = scenario(allies, vec![vec![unit(UnitId(4), 1.)]]);
    s.mechanics.ally_positions = vec![
        Line {
            row: Front,
            slot: 3,
        },
        Line {
            row: Front,
            slot: 2,
        },
        Line {
            row: Front,
            slot: 0,
        },
        Line { row: Back, slot: 1 },
    ];
    s.max_actions = 1;
    for pattern in [
        TargetPattern::Single,
        TargetPattern::Blast,
        TargetPattern::All,
    ] {
        s.allies[0].actions = vec![action(
            "recharge",
            vec![pattern.with_effects(
                TargetSide::Friendly,
                vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 4.,
                }],
            )],
        )];
        let mut battle = BattleSession::new_player(&s, 42).unwrap();
        let d = next_turn(&mut battle);
        battle.submit(d.id, Some(d.legal[0].clone())).unwrap();
        let result = finish_without_inserts(battle);
        for i in 0..4 {
            let hit = i == 2 || pattern == TargetPattern::All;
            assert_eq!(
                state(&result, UnitId(i)).energy,
                if hit { 4. } else { 0. },
                "{pattern:?} {i}"
            );
        }
    }
}

#[test]
fn enemy_support_uses_the_casters_side_for_defaults_and_both_manual_edges() {
    for front_only in [false, true] {
        check_enemy_support(front_only);
    }
}

fn check_enemy_support(front_only: bool) {
    let ids = [UnitId(1), UnitId(2), UnitId(3)];
    let mut enemies = ids.map(|id| unit(id, 1.));
    enemies[0].stats.speed = 100.;
    enemies[2].initial_hp = 250.;
    let mut s = scenario(vec![unit(UnitId(0), 1.)], vec![Vec::from(enemies)]);
    s.max_actions = 1;
    if front_only {
        s.mechanics.ally_action_rules.insert(
            ids[0],
            [(
                "recharge".into(),
                AllyActionRule {
                    front_only: true,
                    ..Default::default()
                },
            )]
            .into(),
        );
    }
    for pattern in [
        TargetPattern::Single,
        TargetPattern::Blast,
        TargetPattern::All,
    ] {
        s.waves[0][0].actions = vec![action(
            "recharge",
            vec![pattern.with_effects(
                TargetSide::Friendly,
                vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 4.,
                }],
            )],
        )];
        let check = |r: &BattleResult, center| {
            assert_eq!(state(r, UnitId(0)).energy, 0.);
            for id in ids {
                let included = pattern == TargetPattern::All
                    || id == center
                    || (pattern == TargetPattern::Blast && id == UnitId(2));
                assert_eq!(
                    state(r, id).energy,
                    if included { 4. } else { 0. },
                    "{pattern:?} {center:?} {id:?}"
                );
            }
        };
        check(&battle_core::engine::simulate(&s, 42).unwrap(), UnitId(3));
        let mut b = BattleSession::new(&s, 42).unwrap();
        let d = next_turn(&mut b);
        let op = d.legal[0].clone();
        let options = b.optional_primary_targets(d.id, &op).unwrap();
        if pattern == TargetPattern::All {
            assert!(options.is_empty());
        } else {
            assert_eq!(options, ids);
            for center in [UnitId(1), UnitId(3)] {
                let mut branch = b.fork().unwrap();
                branch.submit_targeted(d.id, op.clone(), center).unwrap();
                check(&finish_without_inserts(branch), center);
            }
        }
        b.submit(d.id, Some(op)).unwrap();
        check(&finish_without_inserts(b), UnitId(3));
    }
}

#[test]
fn an_opposing_debuff_and_caster_energy_share_the_declared_blast_at_an_edge() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![(1..=3).map(|i| unit(UnitId(i), 1.)).collect()],
    );
    s.max_actions = 1;
    let mark = common::timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::ContextTarget,
    )
    .unwrap();
    let cast = action(
        "mark",
        vec![
            TargetPattern::Blast.with_effects(TargetSide::Opposing, vec![mark]),
            Effect::Energy {
                target: Target::SelfUnit,
                amount: 5.,
            },
        ],
    );
    assert_eq!(cast.target_pattern(), Some(TargetPattern::Blast));
    s.allies[0].actions = vec![cast];
    let mut b = BattleSession::new_player(&s, 42).unwrap();
    let d = next_turn(&mut b);
    b.submit_targeted(d.id, d.legal[0].clone(), UnitId(3))
        .unwrap();
    let r = finish_without_inserts(b);
    assert_eq!(state(&r, UnitId(0)).energy, 5.);
    assert_eq!(
        [1, 2, 3].map(|i| state(&r, UnitId(i)).modifiers.len()),
        [0, 1, 1]
    );
}

#[test]
fn common_patterns_round_trip_through_the_existing_selection_format() {
    for side in [TargetSide::Opposing, TargetSide::Friendly] {
        for pattern in [
            TargetPattern::Single,
            TargetPattern::Blast,
            TargetPattern::All,
        ] {
            let selection = pattern.selection(side);
            let raw = to_value(selection).unwrap();
            let restored: TargetSelection = serde_json::from_value(raw).unwrap();
            assert_eq!(restored, selection);
            assert_eq!(restored.pattern(), Some(pattern));
        }
    }
}
#[test]
fn automatic_and_controlled_openings_bind_once_after_the_branch_is_chosen() {
    use battle_core::engine::simulate;
    for shape in [TargetPattern::Single, TargetPattern::Blast] {
        let mut hero = unit(UnitId(0), 100.);
        let mut enemies = (1..=3).map(|i| unit(UnitId(i), 1.)).collect::<Vec<_>>();
        enemies[2].initial_hp = 500.;
        hero.actions = vec![action(
            "opening",
            vec![Effect::Conditional {
                condition: Condition::HasLivingEnemy,
                then_effects: vec![
                    shape.with_effects(
                        TargetSide::Opposing,
                        vec![Effect::DynamicDamage {
                            scale: Scale::Attack,
                            ratio: Expression::TargetContext {
                                field: TargetContextField::IsPrimary,
                            },
                            flat: Expression::Constant { value: 1. },
                            hits: 1,
                            can_crit: false,
                            target: Target::ContextTarget,
                        }],
                    ),
                    damage(2., Target::AbilityTarget),
                ],
                else_effects: vec![],
            }],
        )];
        let mut s = scenario(vec![hero], vec![enemies]);
        s.max_actions = 1;
        let automatic = simulate(&s, 42).unwrap();
        assert_eq!(state(&automatic, UnitId(3)).hp, 487.);
        let control = common::timed_status(
            &mut s,
            "control",
            StatusKind::Control,
            1,
            &[],
            None,
            Target::EnemyLowestHp,
        )
        .unwrap();
        s.mechanics
            .control_basics
            .insert("cw/status/control".into());
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![control],
        ));
        let mut seen = [false; 3];
        for seed in 0..24 {
            let result = simulate(&s, seed).unwrap();
            let loss = (1..=3)
                .map(|i| s.waves[0][i - 1].initial_hp - state(&result, UnitId(i)).hp)
                .collect::<Vec<_>>();
            let primary = loss.iter().position(|&value| value == 13.).unwrap();
            seen[primary] = true;
            for (i, amount) in loss.iter().enumerate() {
                let expected = if i == primary {
                    13.
                } else if i.abs_diff(primary) == 1 && shape == TargetPattern::Blast {
                    1.
                } else {
                    0.
                };
                assert_eq!(
                    *amount, expected,
                    "{shape:?} seed {seed} center {primary} slot {i}"
                );
            }
        }
        assert_eq!(seen, [true; 3]);
    }
}
#[test]
fn ally_selection_rules_and_conflicting_configuration_use_the_same_declaration() {
    for p in [TargetPattern::Single, TargetPattern::Blast] {
        for preference in [true, false] {
            let mut allies = (0..4).map(|i| unit(UnitId(i), 1.)).collect::<Vec<_>>();
            let enemies = vec![unit(UnitId(4), 1.)];
            allies[0].stats.speed = 100.;
            allies[3].initial_hp = 200.;
            allies[0].actions = vec![Action {
                kind: ActionKind::Skill,
                ..action(
                    "ally",
                    vec![Effect::Conditional {
                        condition: Condition::HasLivingEnemy,
                        then_effects: vec![p.with_effects(
                            TargetSide::Friendly,
                            vec![Effect::Energy {
                                target: Target::ContextTarget,
                                amount: 4.,
                            }],
                        )],
                        else_effects: vec![],
                    }],
                )
            }];
            let mut s = scenario(allies, vec![enemies]);
            s.max_actions = 1;
            let weights = [(UnitId(1), 10.)].into();
            if preference {
                s.mechanics
                    .ally_preferences
                    .entry(UnitId(0))
                    .or_default()
                    .insert(
                        "ally".into(),
                        AllyPreference {
                            weights,
                            promoted: None,
                            random_bonus: None,
                        },
                    );
            } else {
                s.mechanics
                    .ally_target_weights
                    .entry(UnitId(0))
                    .or_default()
                    .insert("ally".into(), weights);
            }
            s.mechanics
                .automatic_actions
                .entry(UnitId(0))
                .or_default()
                .entry("ally".into())
                .or_default()
                .minimum_score = Some(1);
            let result = battle_core::engine::simulate(&s, 42).unwrap();
            assert_eq!(state(&result, UnitId(1)).energy, 4.);
            assert_eq!(state(&result, UnitId(3)).energy, 0.);
            s.mechanics
                .self_target_actions
                .entry(UnitId(0))
                .or_default()
                .insert("ally".into());
            let err = BattleSession::new_player(&s, 42).err().unwrap();
            assert!(err.contains("invalid self target action"), "{err}");
            s.mechanics.self_target_actions.clear();
            s.mechanics
                .required_enemy_marks
                .entry(UnitId(0))
                .or_default()
                .insert("ally".into(), "mark".into());
            let err = BattleSession::new_player(&s, 42).err().unwrap();
            assert!(err.contains("invalid enemy target action"), "{err}");
        }
    }
}

#[test]
fn an_explicit_ally_binding_keeps_opposing_single_effects_out_of_the_friendly_scope() {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action(
        "ambiguous",
        vec![TargetPattern::Single.with_effects(TargetSide::Opposing, vec![primary_damage()])],
    )];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 1.)]]);
    s.mechanics
        .ally_target_actions
        .entry(UnitId(0))
        .or_default()
        .insert("ambiguous".into());
    let mut battle = BattleSession::new_player(&s, 42).unwrap();
    let d = next_turn(&mut battle);
    let op = d.legal[0].clone();
    assert_eq!(
        battle.legal_primary_targets(d.id, &op).unwrap(),
        [UnitId(0)]
    );
    battle.submit_targeted(d.id, op, UnitId(0)).unwrap();
    let result = finish_without_inserts(battle);
    for i in [0, 1] {
        common::close(state(&result, UnitId(i)).hp, 1000.);
    }
}
