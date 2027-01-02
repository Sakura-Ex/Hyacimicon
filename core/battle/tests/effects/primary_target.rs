use crate::common::{action, close, damage, idle, restrict_turn, scenario, state, unit};
use battle_core::{
    decision::{DecisionPoint, Operation},
    elements::{DamageElement, Element, ElementProfile},
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};

const LOCK: &str = "primary_target";

fn scene(enemies: usize) -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![(1..=enemies).map(|i| unit(UnitId(i), 1.)).collect()],
    );
    s.max_actions = 1;
    s
}

fn restrict(s: &mut Scenario, enemy: UnitId) {
    let lock = restrict_turn(s, LOCK, Permission::PrimaryTarget, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(enemy, BattleEvent::BattleStart, vec![lock]));
}

fn choice(session: &mut BattleSession<'_>, point: DecisionPoint) -> (u64, Operation) {
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert
            && (point != DecisionPoint::Insert || d.legal.is_empty())
        {
            session.submit(id, None).unwrap();
            continue;
        }
        assert_eq!(d.point, point);
        assert_eq!(d.legal.len(), 1, "{:?}", d.legal);
        return (id, d.legal[0].clone());
    }
    panic!("expected {point:?}");
}

fn finish(mut session: BattleSession<'_>) -> BattleResult {
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        assert_eq!(d.point, DecisionPoint::Insert);
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    session.into_result().unwrap()
}

#[test]
fn basic_skill_and_ultimate_skip_the_restricted_primary_in_manual_and_auto_play() {
    for kind in [ActionKind::Basic, ActionKind::Skill, ActionKind::Ultimate] {
        let mut s = scene(2);
        let hero = &mut s.allies[0];
        hero.actions = vec![Action {
            kind,
            ..action("strike", vec![damage(100., Target::AbilityTarget)])
        }];
        let point = if kind == ActionKind::Ultimate {
            hero.initial_energy = 100.;
            hero.actions[0].energy_cost = 100.;
            hero.actions.push(idle());
            DecisionPoint::Insert
        } else {
            DecisionPoint::NormalTurn
        };

        // 限制同一种子下原本会命中的目标，保证自动选敌确实需要改选。
        let baseline = simulate(&s, 42).unwrap();
        let (locked, open) = if state(&baseline, UnitId(1)).hp < 1000. {
            (UnitId(1), UnitId(2))
        } else {
            (UnitId(2), UnitId(1))
        };
        close(state(&baseline, locked).hp, 900.);
        close(state(&baseline, open).hp, 1000.);
        restrict(&mut s, locked);
        let auto = simulate(&s, 42).unwrap();
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice(&mut session, point);
        assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [open]);
        assert!(session.submit_targeted(id, op.clone(), locked).is_err());
        session.submit_targeted(id, op, open).unwrap();
        let manual = finish(session);
        for result in [&auto, &manual] {
            close(state(result, locked).hp, 1000.);
            close(state(result, open).hp, 900.);
        }
    }
}

#[test]
fn segment_listeners_select_independently_and_next_hits_keep_the_active_target() {
    let mut s = scene(2);
    let [hidden, chosen] = [UnitId(1), UnitId(2)];
    s.waves[0][0].initial_hp = 500.;
    restrict(&mut s, hidden);
    let pick = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    s.allies[0].actions = vec![action(
        "split",
        vec![pick.clone(), damage(25., Target::AbilityTarget)],
    )];
    // 同一执行者在响应里独立评分和重选，允许命中主动选人时被排除的敌人。
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        pick.on_end(),
        vec![
            Effect::WithScoredEnemy {
                key: "score".into(),
                manual: true,
                effects: vec![damage(3., Target::ContextTarget)],
            },
            pick,
            damage(2., Target::AbilityTarget),
        ],
    ));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = choice(&mut session, DecisionPoint::NormalTurn);
    session.submit(id, Some(op)).unwrap();
    let (id, op) = choice(&mut session, DecisionPoint::SegmentTarget);
    assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [chosen]);
    session.submit_targeted(id, op, chosen).unwrap();
    for result in [finish(session), simulate(&s, 42).unwrap()] {
        close(state(&result, hidden).hp, 495.);
        close(state(&result, chosen).hp, 975.);
    }
}

#[test]
fn lifecycle_responses_do_not_inherit_the_active_choosers_restrictions() {
    use battle_core::modifiers::Property;
    let [first, second] = [UnitId(1), UnitId(2)];
    let mut s = scene(2);
    s.waves[0][0].initial_hp = 500.;
    let local = vec![
        Effect::WithScoredEnemy {
            key: "score".into(),
            manual: true,
            effects: vec![Effect::Energy {
                target: Target::ContextTarget,
                amount: 1.,
            }],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        Effect::Energy {
            target: Target::AbilityTarget,
            amount: 2.,
        },
    ];
    s.mechanics.ability_lifecycles.insert(
        "relay".into(),
        AbilityLifecycle {
            on_add: local.clone(),
            on_remove: local.clone(),
        },
    );
    s.allies[0].actions = vec![action(
        "use",
        vec![
            Effect::AddAbility {
                id: "relay".into(),
                target: Target::SelfUnit,
                variables: vec![],
            },
            Effect::WithAttachedAbility {
                id: "relay".into(),
                effects: local,
            },
            Effect::RemoveAbility {
                id: "relay".into(),
                target: Target::SelfUnit,
            },
            damage(25., Target::AbilityTarget),
        ],
    )];
    for rule in [
        Property::Restrict(Permission::PrimaryTarget),
        Property::ForcedTaunt,
        Property::Restrict(Permission::Target),
    ] {
        let mut s = s.clone();
        let taunt = rule == Property::ForcedTaunt;
        let (owner, target) = if taunt {
            (second, Target::EnemyAuraRecipients)
        } else {
            (first, Target::SelfUnit)
        };
        let status = crate::common::timed_status(
            &mut s,
            "rule",
            StatusKind::Debuff,
            2,
            &[rule],
            None,
            target,
        )
        .unwrap();
        s.mechanics
            .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, vec![status]));

        let r = simulate(&s, 42).unwrap();
        // 主动调用遵守禁选和嘲讽。初始化与撤销独立选敌，仍受通用禁选约束。
        let passive = if rule == Property::Restrict(Permission::Target) {
            0.
        } else {
            6.
        };
        close(state(&r, first).energy, passive);
        close(state(&r, second).energy, 9. - passive);
        close(state(&r, second).hp, 975.);
    }
}

#[test]
fn segment_defaults_use_the_same_eligible_enemies_as_manual_selection() {
    for selector in [
        Some(Target::EnemyLowestHp),
        Some(Target::EnemyRandomUniform),
        Some(Target::EnemyRandomTaunt),
        None,
    ] {
        let mut s = scene(2);
        let [locked, open] = [UnitId(1), UnitId(2)];
        s.waves[0][0].initial_hp = 500.;
        restrict(&mut s, locked);
        let hero = &mut s.allies[0];
        let point = if let Some(target) = selector {
            hero.actions = vec![action(
                "split",
                vec![
                    Effect::SelectNextEnemy { target },
                    damage(10., Target::AbilityTarget),
                ],
            )];
            DecisionPoint::NormalTurn
        } else {
            hero.initial_energy = 100.;
            hero.actions = vec![
                Action {
                    kind: ActionKind::Ultimate,
                    energy_cost: 100.,
                    ..action(
                        "finish",
                        vec![Effect::WithScoredEnemy {
                            key: "score".into(),
                            manual: true,
                            effects: vec![damage(10., Target::ContextTarget)],
                        }],
                    )
                },
                idle(),
            ];
            DecisionPoint::Insert
        };

        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice(&mut session, point);
        session.submit(id, Some(op)).unwrap();
        let (id, op) = choice(&mut session, DecisionPoint::SegmentTarget);
        assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [open]);
        assert!(session.submit_targeted(id, op.clone(), locked).is_err());
        session.submit(id, Some(op)).unwrap();
        for result in [finish(session), simulate(&s, 42).unwrap()] {
            close(state(&result, locked).hp, 500.);
            close(state(&result, open).hp, 990.);
        }
    }
}

#[test]
fn an_empty_segment_can_clear_the_restriction_before_the_next_center_is_chosen() {
    let enemy = UnitId(1);
    for hit in [
        damage(25., Target::AbilityTarget),
        TargetPattern::Single.with_effects(
            TargetSide::Opposing,
            vec![damage(25., Target::ContextTarget)],
        ),
        TargetPattern::Blast.with_effects(
            TargetSide::Opposing,
            vec![damage(25., Target::ContextTarget)],
        ),
        TargetPattern::All.with_effects(
            TargetSide::Opposing,
            vec![damage(25., Target::ContextTarget)],
        ),
    ] {
        let mut s = scene(1);
        restrict(&mut s, enemy);
        let select = Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        };
        for (point, amount) in [(select.on_start(), 1.), (select.on_end(), 10.)] {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                point,
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount,
                }],
            ));
        }
        let clear = Effect::RemoveModifier {
            id: format!("cw/status/{LOCK}"),
            target: Target::AllEnemies,
            from_any_source: true,
        };
        s.allies[0].actions = vec![
            action(
                "needs_opening",
                vec![
                    damage(1., Target::AbilityTarget),
                    select.clone(),
                    clear.clone(),
                    select.clone(),
                    hit.clone(),
                ],
            ),
            Action {
                kind: ActionKind::Skill,
                ..action("reselect", vec![select.clone(), clear, select, hit])
            },
        ];
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice(&mut session, DecisionPoint::NormalTurn);
        assert_eq!(op.action, 1);
        session.submit(id, Some(op)).unwrap();
        let (id, op) = choice(&mut session, DecisionPoint::SegmentTarget);
        assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [enemy]);
        session.submit_targeted(id, op, enemy).unwrap();
        for result in [finish(session), simulate(&s, 42).unwrap()] {
            close(state(&result, enemy).hp, 975.);
            // 首段没有候选，只有解禁后的选人点进入起止回调。
            close(state(&result, UnitId(0)).energy, 11.);
        }
    }
}

#[test]
fn restricted_neighbor_takes_splash_and_can_be_selected_after_removal() {
    let mut s = scene(3);
    let [left, middle, right] = [UnitId(1), UnitId(2), UnitId(3)];
    restrict(&mut s, middle);
    s.max_actions = 2;
    s.allies[0].actions = vec![Action {
        kind: ActionKind::Skill,
        ..action(
            "blast",
            vec![
                damage(100., Target::AbilityTarget),
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::Splash,
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![damage(30., Target::ContextTarget)],
                },
                Effect::RemoveModifier {
                    id: format!("cw/status/{LOCK}"),
                    target: Target::AllEnemies,
                    from_any_source: true,
                },
            ],
        )
    }];
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = choice(&mut session, DecisionPoint::NormalTurn);
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [left, right]
    );
    session.submit_targeted(id, op, left).unwrap();

    let (id, op) = choice(&mut session, DecisionPoint::NormalTurn);
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [left, middle, right]
    );
    session.submit_targeted(id, op, middle).unwrap();
    let result = finish(session);
    // 第一击从左侧扩散到中间，第二击从中间扩散到两侧。
    close(state(&result, left).hp, 870.);
    close(state(&result, middle).hp, 870.);
    close(state(&result, right).hp, 970.);
}

#[test]
fn area_and_random_hits_remain_available_when_the_only_enemy_cannot_be_primary() {
    for target in [
        Target::AllEnemies,
        Target::EnemyRandomUniform,
        Target::EnemyRandomTaunt,
    ] {
        let mut s = scene(1);
        restrict(&mut s, UnitId(1));
        s.allies[0].actions = vec![
            action("direct", vec![damage(100., Target::AbilityTarget)]),
            Action {
                kind: ActionKind::Skill,
                ..action("indirect", vec![damage(25., target)])
            },
        ];
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice(&mut session, DecisionPoint::NormalTurn);
        assert_eq!(op.action, 1, "{target:?}");
        session.submit(id, Some(op)).unwrap();
        let result = finish(session);
        close(state(&result, UnitId(1)).hp, 975.);
    }
}

#[test]
fn area_damage_keeps_selected_enemies_until_the_next_segment() -> Result<(), String> {
    use BattleEvent::{AttackStart, BeforeAttackHit, DamageResolved, Hit};
    let actor = UnitId(0);
    let target = Target::AllEnemies;
    for (event, permission, expected_hits) in [
        (DamageResolved, None, 4),
        (DamageResolved, Some(Permission::PrimaryTarget), 4),
        (DamageResolved, Some(Permission::Target), 2),
        (Hit, Some(Permission::Target), 2),
        (BeforeAttackHit, Some(Permission::Target), 0),
        (AttackStart, Some(Permission::Target), 0),
    ] {
        for effect in [
            Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 25.,
                hits: 2,
                can_crit: false,
                target,
            },
            Effect::DynamicDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 25. },
                hits: 2,
                can_crit: false,
                target,
            },
            Effect::DynamicElementalDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 25. },
                hits: 2,
                can_crit: false,
                target,
                element: DamageElement::Fixed {
                    element: Element::Fire,
                },
                attack_type: AttackType::Direct,
            },
        ] {
            let mut s = scene(2);
            for id in [actor, UnitId(1), UnitId(2)] {
                s.mechanics.element_profiles.insert(
                    id,
                    ElementProfile {
                        damage_bonus: [(Element::Fire, 0.)].into(),
                        resistance: [(Element::Fire, 0.)].into(),
                    },
                );
            }
            s.allies[0].actions = vec![action("area", vec![effect])];
            if let Some(permission) = permission {
                let lock = restrict_turn(&mut s, LOCK, permission, target, None);
                s.mechanics.register_trigger(Trigger {
                    uses: 1,
                    ..Trigger::new(actor, event, vec![lock])
                });
            }
            s.mechanics.register_trigger(Trigger::new(
                actor,
                Hit,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            ));
            let result = simulate(&s, 42)?;
            let hp = 1000. - 25. * f64::from(expected_hits / 2);
            assert_eq!(
                (
                    state(&result, UnitId(1)).hp,
                    state(&result, UnitId(2)).hp,
                    state(&result, actor).energy
                ),
                (hp, hp, f64::from(expected_hits)),
                "{event:?} {permission:?} {:?}",
                s.allies[0].actions[0].effects
            );
        }
    }
    Ok(())
}
