//! 合成连携场景。逐个目标记录双方命中，按首次致死伤害核对结算来源。
use super::*;

const OWNER: UnitId = UnitId(0);

/// 在接收者身上累计事件次数，保留零血目标的命中记录。
fn count(key: &str, target: Target) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target,
        value: Expression::Add {
            left: Expression::VariableOrDefault {
                key: key.into(),
                default: 0.,
            }
            .into(),
            right: Expression::Constant { value: 1. }.into(),
        },
    }
}

/// 主人和忆灵各出手一次。死亡时给伤害来源记一点能量，击败和击杀分别按来源与主体计数。
fn deferred(sprite: UnitId, opening: Vec<Effect>, follow: Vec<Effect>) -> Scenario {
    use BattleEvent::{Death, EnemyDefeated, Hit, Kill};

    let mut s = joint_with_sprite(
        sprite,
        vec![Effect::DeferDeathSettlement {
            effects: vec![
                Effect::AttackInstance { effects: opening },
                linked_to(sprite, follow),
            ],
        }],
    );
    for (source, key) in [(OWNER, "owner_hits"), (sprite, "sprite_hits")] {
        s.mechanics.triggers.extend([
            hook(
                OWNER,
                Hit,
                Some(source),
                vec![count(key, Target::EventTarget)],
            ),
            hook(
                source,
                Kill,
                Some(source),
                vec![count("kills", Target::SelfUnit)],
            ),
        ]);
    }
    s.mechanics.triggers.extend([
        hook(
            OWNER,
            Death,
            None,
            vec![
                energy(1., Target::EventSource),
                Effect::SetDynamicValue {
                    key: "lethal_loss".into(),
                    target: Target::EventTarget,
                    value: Expression::Event {
                        field: EventValue::HpLoss,
                    },
                },
            ],
        ),
        hook(
            OWNER,
            EnemyDefeated,
            None,
            vec![count("defeats", Target::EventSource)],
        ),
    ]);
    s
}

/// 核对死亡、敌方退场和击杀三种通知的归属。
fn assert_credit(source: &UnitResult, deaths: f64, kills: f64) {
    close(source.energy, deaths);
    for key in ["defeats", "kills"] {
        let total = source
            .dynamic_values
            .get(&key.into())
            .copied()
            .unwrap_or_default();
        close(total, kills);
    }
}

/// 主目标和邻位归零后仍占原格。右邻也可以在忆灵出手时才首次归零。
#[test]
fn blast_keeps_each_slot_until_both_attacks_finish() {
    let sprite = UnitId(5);
    let blast = |hits| Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Blast,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 10.,
            hits,
            can_crit: false,
            target: Target::ContextTarget,
        }],
    };
    let snapshot = |key: &str| Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value: Expression::TargetEnergy {
            target: Target::SelfUnit,
        },
    };
    for (right_hp, right_loss, owner_kills, sprite_kills) in [(8., 8., 3., 0.), (35., 5., 2., 1.)] {
        let mut s = deferred(
            sprite,
            vec![blast(1), blast(2)],
            vec![damage(10., Target::AbilityTarget), blast(2)],
        );
        // 2 号血量最低，4 号在扩散范围外。
        s.waves[0].extend((2..=4).map(|i| unit(UnitId(i), 1.)));
        for (enemy, hp) in s.waves[0].iter_mut().zip([6., 4., right_hp]) {
            enemy.initial_hp = hp;
        }
        s.mechanics.triggers.push(hook(
            OWNER,
            BattleEvent::AttackCompleted,
            Some(sprite),
            vec![snapshot("during")],
        ));
        s.allies[0].actions[0].effects.push(snapshot("after"));

        let r = simulate(&s, 42).unwrap();
        let owner = state(&r, OWNER);
        close(owner.dynamic_values[&"during".into()], 0.);
        close(owner.dynamic_values[&"after".into()], owner_kills);
        assert_credit(owner, owner_kills, owner_kills);
        assert_credit(state(&r, sprite), sprite_kills, sprite_kills);
        for (id, hp, loss, hits) in [
            (1, 6., 6., 2.),
            (2, 4., 4., 3.),
            (3, right_hp, right_loss, 2.),
        ] {
            let enemy = state(&r, UnitId(id));
            close(enemy.dynamic_values[&"owner_hits".into()], 3.);
            close(enemy.dynamic_values[&"sprite_hits".into()], hits);
            close(enemy.dynamic_values[&"lethal_loss".into()], loss);
            close(enemy.accumulated_hp_loss, hp);
            assert!(!enemy.alive);
        }
        close(state(&r, UnitId(4)).hp, 1000.);
    }
}

/// 主人出手后搭档失去行动权限，已登记的死亡仍须结算一次。
#[test]
fn blocked_partner_skips_its_hits_and_settles_the_opening_kill() {
    let sprite = UnitId(2);
    let hit = damage(10., Target::AbilityTarget);
    let mut s = deferred(sprite, vec![hit.clone()], vec![hit]);
    s.waves[0][0].initial_hp = 5.;
    let lock = restrict_turn(&mut s, "lock", Permission::Action, Target::SelfUnit, None);
    s.mechanics.triggers.push(hook(
        sprite,
        BattleEvent::AttackCompleted,
        Some(OWNER),
        vec![lock],
    ));

    let r = simulate(&s, 42).unwrap();
    let enemy = state(&r, UnitId(1));
    assert!(!enemy.alive);
    close(enemy.dynamic_values[&"owner_hits".into()], 1.);
    assert!(!enemy.dynamic_values.contains_key(&"sprite_hits".into()));
    assert_credit(state(&r, OWNER), 1., 1.);
}

/// 收尾时复活一次，连携后段全部落在原来的生命上。
#[test]
fn linked_hits_leave_the_revived_life_intact() {
    let sprite = UnitId(2);
    let hit = damage(10., Target::AbilityTarget);
    let mut s = deferred(sprite, vec![hit.clone()], vec![hit; 2]);
    let enemy = &mut s.waves[0][0];
    enemy.initial_hp = 5.;
    enemy.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });

    let r = simulate(&s, 42).unwrap();
    let enemy = state(&r, UnitId(1));
    close(enemy.dynamic_values[&"sprite_hits".into()], 2.);
    close(enemy.accumulated_hp_loss, 5.);
    close(enemy.hp, 500.);
    assert_eq!(enemy.revivals_left, 0);
    assert_credit(state(&r, OWNER), 1., 0.);
    assert_credit(state(&r, sprite), 0., 0.);
}

/// 已经锁定的扩散保留原阵位，新的选敌只在存活者之间进行。
#[test]
fn new_selection_ignores_the_retained_zero_hp_target() {
    let sprite = UnitId(3);
    let mut s = deferred(
        sprite,
        vec![damage(10., Target::AbilityTarget)],
        vec![
            damage(6., Target::EnemyLowestHp),
            damage(8., Target::AbilityTarget),
        ],
    );
    s.waves[0][0].initial_hp = 5.;
    s.waves[0].push(unit(UnitId(2), 1.));
    let result = simulate(&s, 42).unwrap();
    close(
        state(&result, UnitId(1)).dynamic_values[&"sprite_hits".into()],
        1.,
    );
    close(state(&result, UnitId(2)).hp, 994.);
    assert_credit(state(&result, OWNER), 1., 1.);
}

/// 选取生命刚归零的场上单位，用空集分支区分重新选人和原目标追击。
fn select_zero_hp(area: TargetArea, effects: Vec<Effect>, empty_effects: Vec<Effect>) -> Effect {
    Effect::WithFilteredTargets {
        selection: TargetSelection {
            area,
            order: TargetOrder::Random,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Opposing)
        },
        condition: Condition::Compare {
            left: Expression::TargetHealth {
                target: Target::ContextTarget,
                field: TargetHealthField::Hp,
            },
            comparison: Comparison::Equal,
            right: Expression::Constant { value: 0. },
        },
        effects,
        empty_effects,
    }
}

#[test]
fn pending_death_selection_is_explicit_and_ends_with_settlement() {
    let sprite = UnitId(3);
    let area = TargetArea::AllIncludingPendingDeath {
        include_unselectable: false,
    };
    let hit = damage(6., Target::ContextTarget);
    let mut s = deferred(
        sprite,
        vec![damage(10., Target::AbilityTarget)],
        vec![
            select_zero_hp(
                TargetArea::All,
                vec![hit.clone()],
                vec![count("empty", Target::SelfUnit)],
            ),
            select_zero_hp(area, vec![hit], vec![]),
        ],
    );
    s.waves[0][0].initial_hp = 5.;
    s.waves[0].push(unit(UnitId(2), 1.));
    s.allies[0].actions[0].effects.push(select_zero_hp(
        area,
        vec![],
        vec![count("settled", Target::SelfUnit)],
    ));

    let r = simulate(&s, 42).unwrap();
    let victim = state(&r, UnitId(1));
    close(victim.dynamic_values[&"sprite_hits".into()], 1.);
    close(victim.accumulated_hp_loss, 5.);
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, sprite).dynamic_values[&"empty".into()], 1.);
    close(state(&r, OWNER).dynamic_values[&"settled".into()], 1.);
    assert_credit(state(&r, OWNER), 1., 1.);
    assert_credit(state(&r, sprite), 0., 0.);
}

#[test]
fn after_attack_can_inspect_pending_recipients_without_inheriting_damage_permission() {
    let sprite = UnitId(3);
    let mut s = deferred(
        sprite,
        vec![damage(10., Target::AbilityTarget)],
        vec![damage(4., Target::EnemyLowestHp)],
    );
    s.waves[0][0].initial_hp = 5.;
    s.waves[0].push(unit(UnitId(2), 1.));
    let mut listener = hook(
        OWNER,
        BattleEvent::AfterAttack,
        Some(OWNER),
        vec![
            select_zero_hp(
                TargetArea::AttackTargets,
                vec![],
                vec![count("empty", Target::SelfUnit)],
            ),
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::AttackTargetsIncludingPendingDeath,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![
                    count("seen", Target::SelfUnit),
                    Effect::SetDynamicValue {
                        key: "observed_loss".into(),
                        target: Target::SelfUnit,
                        value: Expression::TargetHealth {
                            target: Target::ContextTarget,
                            field: TargetHealthField::AccumulatedHpLoss,
                        },
                    },
                    damage(8., Target::ContextTarget),
                ],
            },
        ],
    );
    listener.uses = 1;
    s.mechanics.triggers.push(listener);

    let r = simulate(&s, 42).unwrap();
    let owner = state(&r, OWNER);
    close(owner.dynamic_values[&"empty".into()], 1.);
    close(owner.dynamic_values[&"seen".into()], 1.);
    close(owner.dynamic_values[&"observed_loss".into()], 5.);
    close(
        state(&r, UnitId(1)).dynamic_values[&"owner_hits".into()],
        1.,
    );
    close(state(&r, UnitId(2)).hp, 996.);
    assert_credit(owner, 1., 1.);
}

#[test]
fn pending_death_and_target_restrictions_are_independent() {
    let sprite = UnitId(4);
    let tally = |key: &str, area| Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![count(key, Target::SelfUnit)],
    };
    let mut s = deferred(
        sprite,
        vec![damage(10., Target::AbilityTarget)],
        vec![
            tally("living", TargetArea::All),
            tally("all_living", TargetArea::AllIncludingUnselectable),
            tally(
                "visible",
                TargetArea::AllIncludingPendingDeath {
                    include_unselectable: false,
                },
            ),
            tally(
                "all_present",
                TargetArea::AllIncludingPendingDeath {
                    include_unselectable: true,
                },
            ),
        ],
    );
    s.waves[0][0].initial_hp = 5.;
    s.waves[0].extend([unit(UnitId(2), 1.), unit(UnitId(3), 1.)]);
    let lock = restrict_turn(&mut s, "lock", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .triggers
        .push(hook(UnitId(2), BattleEvent::BattleStart, None, vec![lock]));

    let r = simulate(&s, 42).unwrap();
    let counts = &state(&r, sprite).dynamic_values;
    // 一人等待结算，一人被禁选，另一人可正常选中。
    for (key, n) in [
        ("living", 1.),
        ("all_living", 2.),
        ("visible", 2.),
        ("all_present", 3.),
    ] {
        close(counts[&key.into()], n);
    }
    assert_credit(state(&r, OWNER), 1., 1.);
}

#[test]
fn pending_death_attack_list_requires_an_opposing_after_attack_selection() {
    for (side, reason) in [
        (TargetSide::Friendly, "invalid target selection"),
        (
            TargetSide::Opposing,
            "attack_targets requires a direct after_attack",
        ),
    ] {
        let s = joint(vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AttackTargetsIncludingPendingDeath,
                ..TargetSelection::new(side)
            },
            effects: vec![count("seen", Target::SelfUnit)],
        }]);
        let error = simulate(&s, 42).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn pending_death_filters_read_the_victims_existing_mark_by_source() {
    let sprite = UnitId(3);
    let mut s = deferred(
        sprite,
        vec![damage(10., Target::AbilityTarget)],
        vec![damage(4., Target::EnemyLowestHp)],
    );
    s.waves[0][0].initial_hp = 5.;
    s.waves[0].push(unit(UnitId(2), 1.));
    let mark = crate::common::timed_status(
        &mut s,
        "watch",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AbilityTarget,
    )
    .unwrap();
    s.allies[0].actions[0].effects.insert(0, mark);
    let target = Target::ContextTarget;
    let filter = Effect::WithFilteredTargets {
        selection: TargetSelection {
            area: TargetArea::AttackTargetsIncludingPendingDeath,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        condition: Condition::HasModifierFrom {
            target,
            id: "cw/status/watch".into(),
            source: Target::SelfUnit,
        },
        effects: vec![
            Effect::Conditional {
                condition: Condition::HasStatusKind {
                    target,
                    kind: StatusKind::Debuff,
                },
                then_effects: vec![count("observed", Target::SelfUnit)],
                else_effects: vec![],
            },
            damage(8., target),
        ],
        empty_effects: vec![],
    };
    let mut listener = hook(OWNER, BattleEvent::AfterAttack, Some(OWNER), vec![filter]);
    listener.uses = 1;
    s.mechanics.triggers.push(listener);
    let r = simulate(&s, 42).unwrap();
    let owner = state(&r, OWNER);
    assert_eq!(owner.dynamic_values.get(&"observed".into()), Some(&1.));
    close(
        state(&r, UnitId(1)).dynamic_values[&"owner_hits".into()],
        1.,
    );
    assert_credit(owner, 1., 1.);
}
