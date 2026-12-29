//! 按实例筛选、移除回调和执行者的驱散计数。
use super::*;
use battle_core::{elements::Element, expression::Expression, variables::ValueKey};

fn matching(target: Target) -> Effect {
    Effect::DispelMatching {
        kind: StatusKind::Debuff,
        target,
        any_of: vec![],
        limit: None,
        include_defeated: false,
        count_key: Some("removed".into()),
    }
}

fn removed(result: &BattleResult, actor: UnitId) -> f64 {
    state(result, actor).dynamic_values[&ValueKey::from("removed")]
}

#[test]
fn dispel_filters_instances_before_limiting_and_keeps_unrelated_statuses() {
    let mut s = scene();
    let mut effects = Vec::new();
    for (id, kind, properties) in [
        ("control", StatusKind::Control, vec![]),
        (
            "lock",
            StatusKind::Debuff,
            vec![Property::Restrict(Permission::Timeline)],
        ),
        (
            "both",
            StatusKind::Control,
            vec![Property::Restrict(Permission::Action)],
        ),
        ("protected", StatusKind::Control, vec![]),
        (
            "other",
            StatusKind::Debuff,
            vec![Property::Restrict(Permission::FollowUp)],
        ),
        (
            "benefit",
            StatusKind::Buff,
            vec![Property::Restrict(Permission::Action)],
        ),
    ] {
        effects.push(
            timed_status(&mut s, id, kind, 2, &properties, None, Target::AllEnemies).unwrap(),
        );
    }
    s.mechanics
        .status_rules
        .get_mut("cw/status/protected")
        .unwrap()
        .dispellable = false;
    effects.push(Effect::DispelMatching {
        kind: StatusKind::Debuff,
        any_of: vec![
            DispelFilter::Control,
            DispelFilter::Restricts(Permission::Action),
        ],
        target: Target::AllEnemies,
        include_defeated: false,
        limit: Some(Expression::Constant { value: 3. }),
        count_key: Some("removed".into()),
    });
    s.allies[0].actions = vec![action("clean", effects)];
    let r = simulate(&s, 1).unwrap();
    close(removed(&r, UnitId(0)), 3.);
    let kept: Vec<_> = state(&r, UnitId(1))
        .modifiers
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(
        kept,
        [
            "cw/status/protected",
            "cw/status/other",
            "cw/status/benefit"
        ]
    );
}

#[test]
fn dispel_latest_keeps_older_independent_instances_from_the_same_source() {
    let mut s = scene();
    let apply = timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/mark")
        .unwrap()
        .stack_mode = StackMode::Independent;
    s.allies[0].actions = vec![action(
        "clean",
        vec![
            apply.clone(),
            apply,
            Effect::DispelLatest {
                kind: StatusKind::Debuff,
                target: Target::AllEnemies,
            },
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, UnitId(1)).modifiers.len(), 1);
}

#[test]
fn dispel_counts_each_target_once_per_instance_and_overwrites_a_previous_result_with_zero() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    let mark = timed_status(
        &mut s,
        "mark",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    let last = timed_status(
        &mut s,
        "last",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    let key = ValueKey::from("removed");
    let read = Expression::Variable { key: key.clone() };
    let credit = Effect::DynamicEnergy {
        amount: read.clone(),
        target: Target::SelfUnit,
    };
    let clean = Effect::DispelMatching {
        kind: StatusKind::Debuff,
        target: Target::AllEnemies,
        any_of: vec![],
        limit: Some(read),
        include_defeated: false,
        count_key: Some(key.clone()),
    };
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [(key, 1.)].into());
    s.allies[0].actions = vec![action(
        "clean",
        vec![
            mark,
            last,
            clean.clone(),
            credit.clone(),
            clean.clone(),
            credit,
            clean,
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(0)).energy, 3.);
    close(removed(&r, UnitId(0)), 0.);
    for i in [1, 2] {
        assert!(state(&r, UnitId(i)).modifiers.is_empty());
    }
}

#[test]
fn oldest_dispel_counts_names_and_removes_only_the_selected_installations() {
    for replace in [false, true] {
        let mut s = scene();
        let mut mark = |id| {
            timed_status(
                &mut s,
                id,
                StatusKind::Debuff,
                2,
                &[],
                None,
                Target::AllEnemies,
            )
            .unwrap()
        };
        let first = mark("first");
        let next = mark("next");
        let spare = mark("spare");
        let id = "cw/status/next";
        s.mechanics
            .modifier_definitions
            .get_mut(id)
            .unwrap()
            .stack_mode = StackMode::Independent;
        let mut recast = vec![];
        if replace {
            recast.push(Effect::RemoveModifier {
                id: id.into(),
                from_any_source: true,
                target: Target::EventTarget,
            });
        }
        recast.push(next.clone());
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(UnitId(0), BattleEvent::ModifierDispelled, recast)
        });
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::ModifierDispelled,
            vec![count(1.)],
        ));
        // 第二个名字有两份旧实例，末尾那份仍在本次额度内。第三个名字和回调补的实例都保留。
        s.allies[0].actions = vec![action(
            "clean",
            vec![
                first,
                next.clone(),
                spare,
                next,
                Effect::Dispel {
                    target: Target::AllEnemies,
                    count: Some(2),
                    kind: StatusKind::Debuff,
                },
            ],
        )];
        let r = simulate(&s, 1).unwrap();
        let kept: Vec<_> = state(&r, UnitId(1))
            .modifiers
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(kept, ["cw/status/spare", id]);
        close(state(&r, UnitId(0)).energy, if replace { 1. } else { 3. });
    }
}

#[test]
fn dispel_skips_a_replaced_candidate_and_counts_only_its_own_removals() {
    let mut s = scene();
    let first = timed_status(
        &mut s,
        "first",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    let last = timed_status(
        &mut s,
        "last",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/last")
        .unwrap()
        .stack_mode = StackMode::ReplaceGroup(7);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::ModifierRemoved,
        vec![
            Effect::Energy {
                amount: 1.,
                target: Target::EventSource,
            },
            Effect::Energy {
                amount: 2.,
                target: Target::EventTarget,
            },
            Effect::Conditional {
                condition: Condition::RemovedModifierGroup { group: 7 },
                then_effects: vec![
                    Effect::RemoveModifier {
                        id: "cw/status/first".into(),
                        from_any_source: true,
                        target: Target::EventTarget,
                    },
                    first.clone(),
                ],
                else_effects: vec![],
            },
        ],
    ));
    s.allies[0].actions = vec![action(
        "clean",
        vec![first, last, matching(Target::AllEnemies)],
    )];
    let r = simulate(&s, 1).unwrap();
    close(removed(&r, UnitId(0)), 1.);
    close(state(&r, UnitId(0)).energy, 2.);
    let enemy = state(&r, UnitId(1));
    close(enemy.energy, 4.);
    assert_eq!(enemy.modifiers.len(), 1);
    assert_eq!(enemy.modifiers[0].id, "cw/status/first");
}

#[test]
fn dispel_break_filter_preserves_the_broken_gauge_and_ordinary_debuff() {
    let mut s = scene();
    let enemy = UnitId(1);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics
        .natural_weaknesses
        .insert(enemy, vec![Element::Fire]);
    s.mechanics.toughness.insert(enemy, 10.);
    s.mechanics.max_toughness.insert(enemy, 20.);
    let ordinary = timed_status(
        &mut s,
        "slow",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.allies[0].actions = vec![action(
        "break",
        vec![
            Effect::ElementalToughness {
                amount: 10.,
                element: Element::Fire,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage: BreakDamage {
                    level_multiplier: 100.,
                    stance_unit: 10.,
                    break_effect: 0.,
                },
                target: Target::AllEnemies,
            },
            ordinary,
            Effect::DispelMatching {
                kind: StatusKind::Debuff,
                target: Target::AllEnemies,
                any_of: vec![DispelFilter::WeaknessBreak],
                limit: None,
                include_defeated: false,
                count_key: Some("removed".into()),
            },
        ],
    )];
    let r = simulate(&s, 1).unwrap();
    close(removed(&r, UnitId(0)), 1.);
    let target = state(&r, enemy);
    assert!(target.toughness_broken);
    assert_eq!(target.modifiers.len(), 1);
    assert_eq!(target.modifiers[0].id, "cw/status/slow");
}

#[test]
fn dispel_can_use_the_defeated_holders_binding_in_a_death_callback() {
    for include_defeated in [false, true] {
        let mut s = scene();
        let mark = timed_status(
            &mut s,
            "mark",
            StatusKind::Debuff,
            2,
            &[],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::Death,
            vec![Effect::DispelMatching {
                kind: StatusKind::Debuff,
                target: Target::SelfUnit,
                any_of: vec![],
                limit: None,
                include_defeated,
                count_key: Some("removed".into()),
            }],
        ));
        s.allies[0].actions = vec![action(
            "strike",
            vec![mark, damage(1500., Target::AllEnemies)],
        )];
        let r = simulate(&s, 1).unwrap();
        close(
            removed(&r, UnitId(1)),
            if include_defeated { 1. } else { 0. },
        );
    }
}

#[test]
fn dispel_rejects_fractional_limits_and_unbound_defeated_groups() {
    for (include_defeated, value, reason) in [
        (false, 1.5, "dispel count must be an integer in 0..10000"),
        (
            true,
            1.,
            "unsupported dispel including defeated units target AllEnemies",
        ),
    ] {
        let mut s = scene();
        s.allies[0].actions = vec![action(
            "invalid",
            vec![Effect::DispelMatching {
                kind: StatusKind::Debuff,
                target: Target::AllEnemies,
                any_of: vec![],
                limit: Some(Expression::Constant { value }),
                include_defeated,
                count_key: None,
            }],
        )];
        let error = simulate(&s, 1).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn latest_uses_instance_age_after_replacement_or_stack_gain() {
    for (mode, kept) in [
        (StackMode::ReplaceBySource, "cw/status/b"),
        (StackMode::AddBySource, "cw/status/a"),
    ] {
        let mut s = scene();
        let target = Target::AllEnemies;
        let kind = StatusKind::Debuff;
        let a = timed_status(&mut s, "a", kind, 3, &[], None, target).unwrap();
        let b = timed_status(&mut s, "b", kind, 3, &[], None, target).unwrap();
        let def = s
            .mechanics
            .modifier_definitions
            .get_mut("cw/status/a")
            .unwrap();
        def.stack_mode = mode;
        def.max_stacks = 2;
        s.allies[0].actions = vec![action(
            "clean",
            vec![a.clone(), b, a, Effect::DispelLatest { kind, target }],
        )];
        let result = simulate(&s, 1).unwrap();
        let marks = &state(&result, UnitId(1)).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].id, kept);
    }
}

#[test]
fn ordinary_status_effects_skip_pending_deaths_in_either_position() {
    for hp in [[5., 1000.], [1000., 5.], [5., 5.]] {
        let mut s = scene();
        s.waves[0].push(unit(UnitId(2), 1.));
        for (enemy, health) in s.waves[0].iter_mut().zip(hp) {
            enemy.initial_hp = health;
        }
        let target = Target::AllEnemies;
        let mark = timed_status(&mut s, "mark", StatusKind::Debuff, 2, &[], None, target).unwrap();
        let reapply = Effect::ApplyModifier {
            id: "cw/status/mark".into(),
            target,
            stacks: Expression::Constant { value: 1. },
            options: Box::new(ModifierOptions {
                on_success: vec![count(1.)],
                on_failure: vec![count(10.)],
                ..Default::default()
            }),
        };
        s.allies[0].actions = vec![action(
            "clean",
            vec![
                mark,
                Effect::DeferDeathSettlement {
                    effects: vec![damage(10., target), matching(target), reapply],
                },
            ],
        )];
        let r = simulate(&s, 1).unwrap();
        let alive = hp.into_iter().filter(|&x| x > 10.).count() as f64;
        close(removed(&r, UnitId(0)), alive);
        close(state(&r, UnitId(0)).energy, alive);
    }
}

#[test]
fn dispel_rechecks_the_next_target_after_removal_listeners() {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.waves[0][1].initial_hp = 5.;
    let target = Target::AllEnemies;
    let mark = timed_status(&mut s, "mark", StatusKind::Debuff, 2, &[], None, target).unwrap();
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(UnitId(1).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::ModifierRemoved,
            vec![damage(10., Target::EnemyLowestHp)],
        )
    });
    s.allies[0].actions = vec![action("clean", vec![mark, matching(target)])];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 0.);
    close(removed(&r, UnitId(0)), 1.);
}

#[test]
fn dispel_checks_holder_and_instance_source_before_the_limit() {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(2), 1.));
    s.waves[0][1].initial_hp = 200.;
    let target = Target::AllEnemies;
    let mark = timed_status(&mut s, "mark", StatusKind::Control, 2, &[], None, target).unwrap();
    s.mechanics
        .status_rules
        .get_mut("cw/status/mark")
        .unwrap()
        .dispellable = false;
    let guard = timed_status(
        &mut s,
        "guard",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    // 两名持有者都给自己补一份同名状态。同阵营实例的安装序号更大。
    let local = Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects: vec![Effect::ApplyModifier {
            id: "cw/status/mark".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::ContextTarget,
            options: Box::new(ModifierOptions {
                source: Some(Target::ContextTarget),
                ..Default::default()
            }),
        }],
    };
    for (include_protected, source_side, kept_source) in [
        (false, Some(TargetSide::Opposing), None),
        (true, Some(TargetSide::Opposing), Some(UnitId(1))),
        (true, Some(TargetSide::Friendly), Some(UnitId(0))),
        (true, None, Some(UnitId(0))),
    ] {
        let clean = Effect::DispelWith {
            category: DispelCategory::Status(StatusKind::Debuff),
            any_of: vec![DispelFilter::Control],
            target,
            limit: Some(Expression::Constant { value: 1. }),
            count_key: Some("removed".into()),
            options: Box::new(DispelOptions {
                include_protected,
                source_side,
                unless_holder_has: vec!["cw/status/guard".into()],
                ..Default::default()
            }),
        };
        s.allies[0].actions = vec![action(
            "clean",
            vec![mark.clone(), local.clone(), guard.clone(), clean],
        )];
        let r = simulate(&s, 1).unwrap();
        let marks = &state(&r, UnitId(1)).modifiers;
        if let Some(source) = kept_source {
            assert_eq!(marks.len(), 1);
            assert_eq!(marks[0].source, source.into());
            close(removed(&r, UnitId(0)), 1.);
        } else {
            assert_eq!(marks.len(), 2);
            close(removed(&r, UnitId(0)), 0.);
        }
        assert_eq!(state(&r, UnitId(2)).modifiers.len(), 3);
    }
}

#[test]
fn silent_dispel_keeps_removal_events_and_writes_the_count_after_callbacks() {
    let mut s = scene();
    let actor = UnitId(0);
    let key = ValueKey::from("removed");
    s.mechanics
        .dynamic_values
        .insert(actor, [(key.clone(), 7.)].into());
    let credit = Effect::DynamicEnergy {
        amount: Expression::Variable { key: key.clone() },
        target: Target::SelfUnit,
    };
    s.mechanics.register_trigger(Trigger::new(
        actor,
        BattleEvent::ModifierRemoved,
        vec![credit.clone()],
    ));
    let plain = war_buff(&mut s, "plain", &[]);
    let allowed = war_buff(&mut s, "allowed", &[]);
    let protected = war_buff(&mut s, "protected", &[]);
    s.mechanics.other_status_dispellable =
        [("allowed".into(), true), ("protected".into(), false)].into();
    for (include_protected, silent, mute_all_visual_effects, expected, retained) in [
        (false, Some(true), None, 1., &["plain", "protected"][..]),
        (true, None, Some(true), 2., &["plain"][..]),
        (true, Some(true), Some(true), 2., &["plain"][..]),
    ] {
        let clean = Effect::DispelWith {
            category: DispelCategory::Other,
            any_of: vec![],
            target: Target::SelfUnit,
            limit: None,
            count_key: Some(key.clone()),
            options: Box::new(DispelOptions {
                include_protected,
                silent,
                mute_all_visual_effects,
                ..Default::default()
            }),
        };
        s.allies[0].actions = vec![action(
            "clean",
            vec![
                plain.clone(),
                allowed.clone(),
                protected.clone(),
                clean,
                credit.clone(),
            ],
        )];
        let r = simulate(&s, 1).unwrap();
        // 各移除监听读旧值 7，最后一项效果读本次总数。
        close(removed(&r, actor), expected);
        close(state(&r, actor).energy, 7. * expected + expected);
        let kept: Vec<_> = state(&r, actor)
            .modifiers
            .iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(kept, retained);
    }
}

#[test]
fn dispel_rejects_undefined_and_conflicting_other_statuses() {
    let mut s = scene();
    s.mechanics
        .other_status_dispellable
        .insert("cw/status/mark".into(), true);
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("unknown other status cw/status/mark"));
    timed_status(
        &mut s,
        "mark",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("conflicting dispel categories for cw/status/mark"));
}
