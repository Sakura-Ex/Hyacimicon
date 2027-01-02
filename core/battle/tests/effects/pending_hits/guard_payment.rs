//! 付款回调可替换尚未扣血的生命。费用和已经结算的其他命中各自保留。
use super::*;

mod participants;
mod reentry;

const ENEMY: UnitId = UnitId(2);

fn revival() -> Revival {
    Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    }
}

fn lethal(target: Target) -> Effect {
    Effect::TrueDamage {
        amount: Expression::Constant { value: 1000. },
        target,
    }
}

fn install_guard(s: &mut Scenario, after_payment: Vec<Effect>) {
    s.mechanics.ally_positions = (0..s.allies.len())
        .map(|slot| BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        })
        .collect();
    s.mechanics
        .dynamic_values
        .insert(HERO, [("meter".into(), 10.), ("used".into(), 0.)].into());
    s.mechanics.front_lethal_guards.insert(
        HERO,
        FrontLethalGuard {
            resource: "meter".into(),
            used: "used".into(),
            cost: 4.,
            after_payment,
        },
    );
}

fn guarded(heroes: Vec<Unit>, effects: Vec<Effect>, after_payment: Vec<Effect>) -> Scenario {
    let attacker = UnitId(heroes.len());
    let mut enemy = unit(attacker, 200.);
    enemy.actions = vec![action("strike", effects)];
    let mut s = scenario(heroes, vec![vec![enemy]]);
    s.max_actions = 1;
    install_guard(&mut s, after_payment);
    s.mechanics.register_trigger(Trigger::new(
        attacker,
        BattleEvent::AttackCompleted,
        vec![
            record("hits", EventValue::HitIndex),
            record("targets", EventValue::TargetCount),
            record("damage", EventValue::AttackDamage),
        ],
    ));
    for (event, amount) in [(BattleEvent::Hit, 1.), (BattleEvent::DamageResolved, 10.)] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(attacker.into()),
            ..Trigger::new(attacker, event, vec![reward(amount)])
        });
    }
    s
}

fn assert_payment(result: &BattleResult) {
    let values = &state(result, HERO).dynamic_values;
    assert_eq!((values[&"used".into()], values[&"meter".into()]), (1., 6.));
}

fn assert_completed(result: &BattleResult, attacker: UnitId, hits: f64, targets: f64, total: f64) {
    let values = &state(result, attacker).dynamic_values;
    assert_eq!(
        (
            values[&"hits".into()],
            values[&"targets".into()],
            values[&"damage".into()]
        ),
        (hits, targets, total)
    );
}

#[test]
fn each_front_guard_callback_can_cancel_a_pending_hit_after_payment() {
    for key in [Some("used"), Some("meter"), None] {
        for hit in [
            damage(1000., Target::AllEnemies),
            Effect::FixedDamage {
                target: Target::AllEnemies,
            },
            Effect::MaxHpTrueDamage {
                ratio: 1.,
                target: Target::AllEnemies,
            },
        ] {
            let mut hero = unit(HERO, 1.);
            hero.revival = Some(revival());
            let mut after = vec![reward(2.)];
            if key.is_none() {
                after.insert(0, lethal(Target::SelfUnit));
            }
            let mut s = guarded(vec![hero], vec![hit], after);
            if let Some(field) = key {
                s.mechanics
                    .register_trigger(Trigger::on_dynamic_value_change(
                        HERO,
                        field,
                        vec![lethal(Target::SelfUnit)],
                    ));
            }
            s.mechanics
                .register_trigger(Trigger::new(HERO, BattleEvent::Revive, vec![reward(7.)]));
            s.mechanics.register_trigger(Trigger::new(
                HERO,
                BattleEvent::AfterBeingAttacked,
                vec![reward(20.)],
            ));
            let r = simulate(&s, 42).unwrap();
            assert_payment(&r);
            let saved = state(&r, HERO);
            assert_eq!((saved.revivals_left, saved.hp, saved.energy), (0, 500., 9.));
            assert_eq!(state(&r, UnitId(1)).energy, 0.);
            assert_completed(&r, UnitId(1), 0., 0., 0.);
        }
    }
}

#[test]
fn payment_selection_is_local_even_when_the_protected_unit_revives() {
    for revive in [false, true] {
        for field in [None, Some("used"), Some("meter")] {
            let mut hero = unit(HERO, 1.);
            hero.revival = revive.then(revival);
            let mut response = vec![
                Effect::SelectNextEnemy {
                    target: Target::EnemyLowestHp,
                },
                Effect::Energy {
                    target: Target::AbilityTarget,
                    amount: 4.,
                },
            ];
            if revive {
                response.push(Effect::ForceDefeatSelf);
            }
            let mut s = guarded(
                vec![hero],
                vec![
                    damage(1000., Target::AbilityTarget),
                    damage(5., Target::AbilityTarget),
                ],
                vec![],
            );
            if let Some(key) = field {
                s.mechanics
                    .register_trigger(Trigger::on_dynamic_value_change(HERO, key, response));
            } else {
                s.mechanics
                    .front_lethal_guards
                    .get_mut(&HERO)
                    .unwrap()
                    .after_payment = response;
            }

            let r = simulate(&s, 42).unwrap();
            assert_payment(&r);
            let attacker = state(&r, OWNER);
            // 付款者选中的敌人获得 4 点。攻击者每次命中另获 11 点。
            let (hp, hits, total, energy) = if revive {
                (495., 1., 5., 15.)
            } else {
                (0., 2., 1005., 26.)
            };
            assert_eq!((state(&r, HERO).hp, attacker.hp), (hp, 1000.), "{field:?}");
            assert_eq!(attacker.energy, energy);
            assert_completed(&r, OWNER, hits, 1., total);
        }
    }
}

#[test]
fn a_cancelled_hit_cannot_send_loss_or_shield_events_to_a_new_life() {
    for hit in [
        damage(1100., Target::AllEnemies),
        Effect::TrueDamage {
            amount: Expression::Constant { value: 1100. },
            target: Target::AllEnemies,
        },
    ] {
        let mut hero = unit(HERO, 1.);
        hero.revival = Some(revival());
        let mut s = guarded(vec![hero], vec![hit], vec![Effect::ForceDefeatSelf]);
        s.mechanics.opening_ally_shield_percent = vec![10];
        for event in [
            BattleEvent::HpLost,
            BattleEvent::ShieldBroken,
            BattleEvent::AfterBeingAttacked,
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(HERO.into()),
                ..Trigger::new(HERO, event, vec![reward(1.)])
            });
        }
        let r = simulate(&s, 1).unwrap();
        assert_payment(&r);
        let saved = state(&r, HERO);
        assert_eq!((saved.hp, saved.shield, saved.energy), (500., 0., 0.));
        assert_eq!(state(&r, UnitId(1)).energy, 0.);
    }
}

fn payer_attack(effects: Vec<Effect>, after_payment: Vec<Effect>) -> Scenario {
    let mut hero = unit(HERO, 200.);
    hero.revival = Some(revival());
    hero.actions = vec![action("strike", effects)];
    let mut s = scenario(vec![hero], vec![vec![unit(OWNER, 1.)]]);
    s.max_actions = 1;
    install_guard(&mut s, after_payment);
    for (event, effects) in [
        (
            BattleEvent::Hit,
            vec![
                record("hit_attack", EventValue::AttackId),
                record("last_hit", EventValue::HitIndex),
                record("last_targets", EventValue::TargetCount),
            ],
        ),
        (
            BattleEvent::AttackCompleted,
            vec![
                record("completed", EventValue::AttackId),
                record("hits", EventValue::HitIndex),
                record("targets", EventValue::TargetCount),
                record("damage", EventValue::AttackDamage),
            ],
        ),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(HERO.into()),
            ..Trigger::new(HERO, event, effects)
        });
    }
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::AfterBeingAttacked,
        vec![reward(1.)],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::UnitAttacked,
            vec![record("received", EventValue::TargetAttackDamage)],
        )
    });
    s
}

#[test]
fn cancelling_the_payers_hit_preserves_damage_dealt_during_payment() {
    for outer in [
        damage(1000., Target::SelfUnit),
        Effect::FixedDamage {
            target: Target::SelfUnit,
        },
    ] {
        let s = payer_attack(
            vec![outer],
            vec![damage(50., Target::AllEnemies), Effect::ForceDefeatSelf],
        );
        let r = simulate(&s, 42).unwrap();
        assert_payment(&r);
        assert_eq!((state(&r, HERO).hp, state(&r, OWNER).hp), (500., 950.));
        let values = &state(&r, HERO).dynamic_values;
        assert_eq!(values[&"hit_attack".into()], values[&"completed".into()]);
        assert_eq!(
            (values[&"last_hit".into()], values[&"last_targets".into()]),
            (1., 1.)
        );
        assert_completed(&r, HERO, 1., 1., 50.);
        let target = state(&r, OWNER);
        assert_eq!(target.energy, 1.);
        assert_eq!(target.dynamic_values[&"received".into()], 50.);
    }
}

#[test]
fn repeated_payment_hits_keep_their_group_totals_and_first_target() {
    let mut s = payer_attack(
        vec![
            damage(10., Target::AbilityTarget),
            damage(1000., Target::SelfUnit),
            damage(5., Target::AbilityTarget),
        ],
        vec![
            damage(15., Target::AllEnemies),
            Effect::MaxHpTrueDamage {
                ratio: 0.01,
                target: Target::AllEnemies,
            },
            Effect::RemoveModifier {
                id: "during_payment".into(),
                target: Target::AllEnemies,
                from_any_source: true,
            },
            Effect::ForceDefeatSelf,
        ],
    );
    war_buff(&mut s, "during_payment", &[]);
    s.mechanics
        .front_lethal_guards
        .get_mut(&HERO)
        .unwrap()
        .after_payment
        .insert(
            0,
            Effect::AddModifier {
                id: "during_payment".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllEnemies,
            },
        );
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::AfterAttack,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::FrontAttackHitModifier {
                        id: "during_payment".into(),
                    },
                    Condition::GroupHitOwnedModifier {
                        id: "during_payment".into(),
                        follow_up: false,
                    },
                ],
            },
            then_effects: vec![reward(2.)],
            else_effects: vec![],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    // 付款中完成的两击保留。复活取消原自伤和后续 5 点伤害。
    assert_completed(&r, HERO, 3., 1., 25.);
    let hero = state(&r, HERO);
    assert_eq!((hero.hp, hero.energy), (500., 2.));
    let enemy = state(&r, OWNER);
    assert_eq!((enemy.hp, enemy.energy), (965., 1.));
    assert_eq!(enemy.dynamic_values[&"received".into()], 25.);
}

fn share_enemy_damage(s: &mut Scenario, guard: UnitId) {
    let share = timed_status(
        s,
        "share",
        StatusKind::Debuff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/share".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![share]));
}

#[test]
fn a_paid_share_uses_the_confirmed_hit_count_after_nested_damage() {
    for (revive, hp, hits, targets) in [(false, 1., 3., 2.), (true, 500., 2., 1.)] {
        let mut response = vec![damage(10., Target::AllEnemies)];
        if revive {
            response.push(Effect::ForceDefeatSelf);
        }
        let mut s = payer_attack(
            vec![
                damage(10., Target::AllEnemies),
                damage(100., Target::SelfUnit),
            ],
            response,
        );
        s.allies[0].initial_hp = 50.;
        share_enemy_damage(&mut s, OWNER);
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::SharedDamage,
                },
                then_effects: vec![
                    record("share_hit", EventValue::HitIndex),
                    record("share_targets", EventValue::TargetCount),
                    record("share_total", EventValue::TargetAttackDamage),
                ],
                else_effects: vec![],
            }],
        ));
        let r = simulate(&s, 42).unwrap();
        assert_payment(&r);
        assert_completed(&r, HERO, hits, targets, 70.);
        let hero = state(&r, HERO);
        assert_eq!(hero.hp, hp);
        let values = &hero.dynamic_values;
        assert_eq!(
            (values[&"last_hit".into()], values[&"last_targets".into()]),
            (hits, targets)
        );
        assert_eq!(
            (values[&"share_hit".into()], values[&"share_targets".into()]),
            (hits, targets)
        );
        // 第一击造成 10 点，敌人再承接 50 点，最后在付款回调中受到 10 点。
        assert_eq!(values[&"share_total".into()], 60.);
        let enemy = state(&r, OWNER);
        assert_eq!((enemy.hp, enemy.energy), (930., 1.));
        assert_eq!(enemy.dynamic_values[&"received".into()], 70.);
    }
}

#[test]
fn cancelling_a_share_keeps_the_nested_hit_and_later_originals() {
    let mut s = payer_attack(
        vec![damage(100., Target::AllEnemies)],
        vec![damage(10., Target::EnemyLowestHp), Effect::ForceDefeatSelf],
    );
    s.allies[0].initial_hp = 50.;
    s.waves[0].push(unit(PART, 1.));
    s.waves[0][0].initial_hp = 800.;
    share_enemy_damage(&mut s, HERO);
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    assert_eq!(
        (state(&r, HERO).hp, state(&r, OWNER).hp, state(&r, PART).hp),
        (500., 745., 950.)
    );
    assert_completed(&r, HERO, 3., 2., 105.);
    let values = &state(&r, HERO).dynamic_values;
    assert_eq!(
        (values[&"last_hit".into()], values[&"last_targets".into()]),
        (3., 2.)
    );
    assert_eq!(state(&r, OWNER).dynamic_values[&"received".into()], 55.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn payment_reentry_on_the_same_target_keeps_the_nested_hits_trace_position() {
    use battle_core::engine::{BattleSession, BattleStep};
    for (replace_life, hits, hp) in [(false, 2., 1.), (true, 1., 500.)] {
        let mut response = vec![
            reward(2.),
            Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 5.,
                hits: 1,
                can_crit: true,
                target: Target::SelfUnit,
            },
        ];
        if replace_life {
            response.push(Effect::ForceDefeatSelf);
        }
        let mut s = payer_attack(vec![damage(1000., Target::SelfUnit)], response);
        s.mechanics.currency_wars.push(CurrencyWarsPanel {
            lucky_hit_rate: 1.,
            ..Default::default()
        });
        let mut session = BattleSession::new_player(&s, 42).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected attack")
        };
        let (id, op) = (d.id, d.legal[0].clone());
        session.submit(id, Some(op)).unwrap();
        let BattleStep::Finished(result) = session.advance().unwrap() else {
            panic!("expected one action")
        };
        assert_payment(result);
        assert_completed(result, HERO, hits, 1., 0.);
        assert_eq!(state(result, HERO).hp, hp);

        // 付款后的回能标出重入位置。外层命中无论是否保留，都由内层首击报告目标。
        let events = session.interval_events().unwrap();
        let order: Vec<_> = events
            .iter()
            .filter(|e| {
                matches!(e.kind.as_str(), "hit_target" | "lucky_hit")
                    || (e.kind == "energy" && e.amount == Some(2.))
            })
            .map(|e| (e.kind.as_str(), e.target.clone()))
            .collect();
        assert_eq!(
            order,
            [
                ("energy", Some(HERO.into())),
                ("hit_target", Some(HERO.into())),
                ("lucky_hit", Some(HERO.into())),
            ]
        );
        assert!(events
            .iter()
            .enumerate()
            .all(|(i, e)| e.index as usize == i));
    }
}

#[test]
fn cancelling_a_later_hit_keeps_the_first_hit_on_the_same_target() {
    let mut hero = unit(HERO, 1.);
    hero.revival = Some(revival());
    let s = guarded(
        vec![hero],
        vec![
            damage(50., Target::AllEnemies),
            damage(1000., Target::AllEnemies),
        ],
        vec![lethal(Target::SelfUnit)],
    );
    let r = simulate(&s, 3).unwrap();
    assert_payment(&r);
    assert_eq!(state(&r, HERO).hp, 500.);
    assert_eq!(state(&r, UnitId(1)).energy, 11.);
    assert_completed(&r, UnitId(1), 1., 1., 50.);
}

fn shared(guard_hp: f64, other_hp: f64, nested: Target) -> Scenario {
    let mut guard = unit(HERO, 1.);
    let mut ally = unit(UnitId(1), 2.);
    guard.initial_hp = guard_hp;
    ally.initial_hp = other_hp;
    guard.revival = Some(revival());
    ally.revival = Some(revival());
    let mut s = guarded(
        vec![guard, ally],
        vec![damage(100., Target::AllEnemies)],
        vec![lethal(nested)],
    );
    let share = timed_status(
        &mut s,
        "share",
        StatusKind::Buff,
        3,
        &[],
        None,
        Target::AllAllies,
    )
    .unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/share".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(HERO, BattleEvent::BattleStart, vec![share]));
    s
}

#[test]
fn a_revival_cancels_later_shares_but_not_an_independent_recipient() {
    // 原命中和为队友承接的份额都属于守护者的旧生命。
    let s = shared(100., 1000., Target::SelfUnit);
    let r = simulate(&s, 1).unwrap();
    assert_payment(&r);
    assert_eq!((state(&r, HERO).hp, state(&r, UnitId(1)).hp), (500., 950.));
    assert_completed(&r, ENEMY, 1., 1., 50.);
    assert_eq!(state(&r, ENEMY).energy, 11.);
}

#[test]
fn a_cancelled_share_preserves_the_earlier_debit_and_the_original_target() {
    // 先扣守护者本人的 100 点，第二次承伤才触发保命。
    let s = shared(110., 1000., Target::SelfUnit);
    let r = simulate(&s, 1).unwrap();
    assert_payment(&r);
    assert_eq!((state(&r, HERO).hp, state(&r, UnitId(1)).hp), (500., 950.));
    assert_completed(&r, ENEMY, 2., 2., 150.);
}

#[test]
fn a_revived_original_loses_all_its_unpaid_shares() {
    let s = shared(100., 100., Target::AllAllies);
    let r = simulate(&s, 1).unwrap();
    assert_payment(&r);
    assert_eq!((state(&r, HERO).hp, state(&r, UnitId(1)).hp), (500., 500.));
    assert_completed(&r, ENEMY, 0., 0., 0.);
    assert_eq!(state(&r, ENEMY).energy, 0.);
}

#[test]
fn cancelling_the_original_keeps_a_share_that_already_debited_hp() {
    // 守护者先承受 100 点，再为队友承受 50 点。原目标付费期间复活。
    let s = shared(1000., 50., Target::AllAllies);
    let r = simulate(&s, 1).unwrap();
    assert_payment(&r);
    assert_eq!((state(&r, HERO).hp, state(&r, UnitId(1)).hp), (500., 500.));
    assert_completed(&r, ENEMY, 1., 1., 150.);
}

#[test]
fn replacing_only_the_payer_does_not_revoke_another_targets_protection() {
    let s = shared(1000., 50., Target::SelfUnit);
    let r = simulate(&s, 1).unwrap();
    assert_payment(&r);
    assert_eq!((state(&r, HERO).hp, state(&r, UnitId(1)).hp), (500., 1.));
    assert_completed(&r, ENEMY, 2., 2., 200.);
}

#[test]
fn a_share_checks_the_original_parts_hp_pool_again_after_payment() {
    let bind = Effect::ShareHp {
        target: Target::AllAllies,
    };
    for (prebound, callback, hero_hp, pool_hp, hits) in [
        (false, bind.clone(), 50., 1000., 0.),
        (true, bind, 1., 950., 1.),
        (true, Effect::ForceDefeatSelf, 50., 500., 0.),
    ] {
        let mut s = scene(
            prebound,
            vec![strike_part(vec![damage(100., Target::ContextTarget)])],
        );
        s.allies[0].initial_hp = 50.;
        install_guard(&mut s, vec![]);
        // 用己方承接敌人份额，让付款回调恰好发生在部位原命中结算之前。
        let mark = timed_status(
            &mut s,
            "share",
            StatusKind::Debuff,
            3,
            &[],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics
            .damage_shares
            .insert("cw/status/share".into(), 0.5);
        s.mechanics
            .register_trigger(Trigger::new(HERO, BattleEvent::BattleStart, vec![mark]));
        s.mechanics.register_trigger(Trigger {
            subject: Some(HERO.into()),
            action: Some("used".into()),
            ..Trigger::new(OWNER, BattleEvent::DynamicValueChanged, vec![callback])
        });
        let r = simulate(&s, 1).unwrap();
        assert_payment(&r);
        assert_eq!(
            (state(&r, HERO).hp, state(&r, OWNER).hp),
            (hero_hp, pool_hp)
        );
        assert_attack(&r, hits, hits);
    }
}
