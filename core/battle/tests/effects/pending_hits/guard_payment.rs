//! 付款回调可替换尚未扣血的生命。费用和已经结算的其他命中各自保留。
use super::*;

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
