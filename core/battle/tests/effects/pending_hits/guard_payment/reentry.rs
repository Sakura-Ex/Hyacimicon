//! 付款中的命中沿用当前攻击。逐项检查预览、已扣伤害和命中结束任务。
use super::*;

#[test]
fn payment_hit_reads_the_guards_share_before_the_original_hit() {
    let mut s = payer_attack(
        vec![damage(100., Target::AllEnemies)],
        vec![Effect::WithDamageTag {
            tag: 7,
            effects: vec![damage(10., Target::EnemyLowestHp)],
        }],
    );
    s.allies[0].initial_hp = 50.;
    let mut guard = unit(PART, 1.);
    guard.initial_hp = 700.;
    s.waves[0].push(guard);
    // 第一名敌人的一半由第二名承接。第二名的一半由攻击者承接并触发付款。
    for (id, caster, target) in [
        ("to_second", PART, Target::AllAllies),
        ("to_payer", HERO, Target::EnemyLowestHp),
    ] {
        let share = timed_status(&mut s, id, StatusKind::Buff, 2, &[], None, target).unwrap();
        s.mechanics
            .damage_shares
            .insert(format!("cw/status/{id}"), 0.5);
        s.mechanics
            .register_trigger(Trigger::new(caster, BattleEvent::BattleStart, vec![share]));
    }
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::Hit,
        vec![Effect::Conditional {
            condition: Condition::DamageTag { tag: 7 },
            then_effects: vec![
                record("inner", EventValue::TargetAttackDamage),
                record("inner_id", EventValue::AttackId),
                record("inner_hit", EventValue::HitIndex),
                record("inner_targets", EventValue::TargetCount),
            ],
            else_effects: vec![],
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(PART.into()),
        ..Trigger::new(
            PART,
            BattleEvent::UnitAttacked,
            vec![record("group", EventValue::TargetAttackDamage)],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    assert_completed(&r, HERO, 3., 2., 155.);
    let values = &state(&r, HERO).dynamic_values;
    assert_eq!(values[&"inner_id".into()], values[&"completed".into()]);
    assert_eq!(
        (values[&"inner_hit".into()], values[&"inner_targets".into()]),
        (2., 2.)
    );
    assert_eq!(state(&r, PART).hp, 595.);
    assert_eq!(state(&r, PART).dynamic_values[&"group".into()], 105.);
    // 同组内先承接 50，付款中直接受击 5，最后才是本人的 50。
    assert_eq!(values[&"inner".into()], 55.);
}

#[test]
fn payment_and_sequential_hits_dispatch_each_first_hit_response_once() {
    for during_payment in [false, true] {
        let mut outer = vec![damage(100., Target::AllEnemies)];
        let mut inner = vec![];
        let second = damage(10., Target::AllEnemies);
        if during_payment {
            inner.push(second);
        } else {
            outer.push(second);
        }
        let mut s = payer_attack(outer, inner);
        s.allies[0].initial_hp = if during_payment { 50. } else { 1000. };
        share_enemy_damage(&mut s, HERO);
        for (event, subject, amount) in [
            (BattleEvent::BeforeGroupHit, HERO, 1.),
            (BattleEvent::BeforeFirstHit, HERO, 10.),
            (BattleEvent::BeforeBeingAttacked, OWNER, 20.),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(subject.into()),
                ..Trigger::new(subject, event, vec![reward(amount)])
            });
        }
        let r = simulate(&s, 42).unwrap();
        if during_payment {
            assert_payment(&r);
        }
        assert_completed(&r, HERO, 2., 1., 55.);
        assert_eq!(state(&r, OWNER).hp, 945.);
        // 同一组、同一目标、两次有效命中。受击者另有组末的 1 点。
        assert_eq!(
            (state(&r, HERO).energy, state(&r, OWNER).energy),
            (11., 21.),
            "during_payment={during_payment}"
        );
    }
}

#[test]
fn payment_finish_renews_the_group_but_keeps_attack_first_responses() {
    for next in [
        None,
        Some(damage(20., Target::AllEnemies)),
        Some(Effect::MaxHpTrueDamage {
            target: Target::AllEnemies,
            ratio: 0.02,
        }),
    ] {
        let expected = match &next {
            None => (2., 55., 50., 945.),
            Some(Effect::MaxHpTrueDamage { .. }) => (3., 55., 50., 925.),
            Some(_) => (3., 65., 60., 935.),
        };
        let mut payment = vec![damage(10., Target::AllEnemies), Effect::AttackFinish];
        payment.extend(next);
        let mut s = payer_attack(
            vec![damage(100., Target::AllEnemies), Effect::AttackFinish],
            payment,
        );
        s.allies[0].initial_hp = 50.;
        share_enemy_damage(&mut s, HERO);
        for (event, subject, amount) in [
            (BattleEvent::BeforeGroupHit, HERO, 1.),
            (BattleEvent::BeforeFirstHit, HERO, 10.),
            (BattleEvent::BeforeBeingAttacked, OWNER, 10.),
        ] {
            s.mechanics.register_trigger(Trigger {
                subject: Some(subject.into()),
                ..Trigger::new(subject, event, vec![reward(amount)])
            });
        }
        let r = simulate(&s, 42).unwrap();
        assert_payment(&r);
        assert_completed(&r, HERO, expected.0, 1., expected.1);
        let enemy = state(&r, OWNER);
        // 分摊付款期间已结算的 5 点属于首组。外层原命中归入下一组，真伤单独扣血。
        assert_eq!(
            (enemy.dynamic_values[&"received".into()], enemy.hp),
            (expected.2, expected.3)
        );
        assert_eq!((state(&r, HERO).energy, enemy.energy), (12., 12.));
    }
}

#[test]
fn a_payment_marker_closes_only_the_hits_already_committed() {
    let mut s = payer_attack(
        vec![damage(100., Target::AllEnemies)],
        vec![damage(10., Target::AllEnemies), Effect::AttackFinish],
    );
    s.allies[0].initial_hp = 50.;
    share_enemy_damage(&mut s, HERO);
    s.mechanics.register_trigger(Trigger {
        subject: Some(HERO.into()),
        ..Trigger::new(HERO, BattleEvent::AfterAttack, vec![reward(1.)])
    });
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    assert_completed(&r, HERO, 2., 1., 55.);
    // 付款中手动结束 5 点的内层组，返回后才实扣原命中的 50 点。
    let enemy = state(&r, OWNER);
    assert_eq!((state(&r, HERO).energy, enemy.energy), (2., 2.));
    assert_eq!(enemy.dynamic_values[&"received".into()], 50.);
}

#[test]
fn payment_finish_captures_the_new_groups_shield_before_absorption() {
    let mut s = payer_attack(
        vec![damage(100., Target::AllEnemies), Effect::AttackFinish],
        vec![damage(10., Target::AllEnemies), Effect::AttackFinish],
    );
    s.allies[0].initial_hp = 50.;
    share_enemy_damage(&mut s, HERO);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(HERO.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::AfterAttack,
            vec![Effect::TeamShield {
                key: 7,
                amount: Expression::Constant { value: 10. },
            }],
        )
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::UnitAttacked,
            vec![Effect::Conditional {
                condition: Condition::AttackedWithShield { key: 7 },
                then_effects: vec![reward(20.)],
                else_effects: vec![],
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    assert_completed(&r, HERO, 2., 1., 55.);
    // 第一组首次受击时没有护盾。下一组先记录盾层，再以外层命中击碎它。
    let enemy = state(&r, OWNER);
    assert_eq!((enemy.energy, enemy.hp), (22., 955.));
    assert_eq!(enemy.dynamic_values[&"received".into()], 50.);
}

#[test]
fn resumed_group_checks_the_next_original_before_charging_its_share() {
    for (hp, hits, total, shares) in [(100., 4., 110., 4.), (6., 3., 60., 3.)] {
        let mut hero = unit(HERO, 200.);
        hero.initial_hp = 50.;
        hero.actions = vec![action(
            "strike",
            vec![damage(100., Target::AllEnemies), Effect::AttackFinish],
        )];
        let mut second = unit(PART, 1.);
        second.initial_hp = hp;
        let mut s = scenario(vec![hero], vec![vec![unit(OWNER, 1.), second]]);
        s.max_actions = 1;
        install_guard(
            &mut s,
            vec![
                damage(10., Target::AllEnemies),
                Effect::AttackFinish,
                Effect::TeamShield {
                    key: 7,
                    amount: Expression::Constant { value: 100. },
                },
            ],
        );
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            BattleEvent::AttackCompleted,
            vec![
                record("hits", EventValue::HitIndex),
                record("targets", EventValue::TargetCount),
                record("damage", EventValue::AttackDamage),
            ],
        ));
        share_enemy_damage(&mut s, HERO);
        // 首次分摊触发付款，内层攻击对两名敌人各扣 5。切组后首次响应再各扣 1。
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            BattleEvent::BeforeGroupHit,
            vec![Effect::TrueDamage {
                target: Target::EventTarget,
                amount: Expression::Variable { key: "used".into() },
            }],
        ));
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::SharedDamage,
                },
                then_effects: vec![reward(1.)],
                else_effects: vec![],
            }],
        ));
        let r = simulate(&s, 42).unwrap();
        assert_payment(&r);
        assert_completed(&r, HERO, hits, 2., total);
        // 后一目标在新组的首次响应中退场时，随原命中丢弃尚未扣除的分摊。
        assert_eq!(state(&r, HERO).energy, shares, "second hp={hp}");
        assert_eq!(state(&r, OWNER).hp, 944.);
        assert_eq!(state(&r, PART).hp, (hp - 56.).max(0.));
    }
}

#[test]
fn revoking_one_preview_keeps_additional_damage_to_the_surviving_target() {
    for cancel in [false, true] {
        let mut s = payer_attack(vec![damage(100., Target::AllEnemies)], vec![]);
        let mut second = unit(PART, 1.);
        second.initial_hp = 500.;
        second.revival = Some(revival());
        let last = UnitId(3);
        s.waves[0].extend([second, unit(last, 1.)]);
        share_enemy_damage(&mut s, HERO);
        for id in [HERO, OWNER, PART, last] {
            s.mechanics.element_profiles.insert(
                id,
                ElementProfile {
                    damage_bonus: [(Element::Ice, 0.)].into(),
                    resistance: [(Element::Ice, 0.)].into(),
                },
            );
        }
        let mut response = vec![Effect::AdditionalDamageBy {
            attacker: Target::EventSource,
            panel: Target::EventSource,
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 1. },
            flat: Expression::Constant { value: 0. },
            element: DamageElement::Fixed {
                element: Element::Ice,
            },
            attack_type: AttackType::Pursued,
            can_crit: false,
            counts_as_hit: false,
            target: Target::AllEnemies,
        }];
        if cancel {
            response.push(lethal(Target::AllyLowestHp));
        }
        s.mechanics.register_trigger(Trigger {
            subject: Some(last.into()),
            ..Trigger::new(last, BattleEvent::BeforeBeingAttacked, response)
        });
        s.mechanics.register_trigger(Trigger {
            subject: Some(PART.into()),
            ..Trigger::new(PART, BattleEvent::UnitAttacked, vec![reward(2.)])
        });
        let r = simulate(&s, 42).unwrap();
        let hits = if cancel { 2. } else { 3. };
        assert_completed(&r, HERO, hits, hits, hits * 50. + 15.);
        // 单独承受附伤不能获得组末受击资格。
        let second = state(&r, PART);
        assert_eq!(
            (second.hp, second.energy),
            if cancel { (500., 0.) } else { (445., 2.) }
        );
        let first = state(&r, OWNER);
        assert_eq!((first.hp, first.energy), (945., 1.));
        // 第一名敌人的附伤 5 和原伤害 50 已扣血。第二名复活只取消自己的原命中。
        assert_eq!(
            first.dynamic_values[&"received".into()],
            55.,
            "cancel={cancel}"
        );
    }
}

#[test]
fn immediate_reentry_notifies_the_ally_once_with_or_without_group_tracking() {
    let target = Target::AllyLowestHp;
    for hit in [
        damage(1000., target),
        Effect::MaxHpTrueDamage { ratio: 1., target },
    ] {
        for track_group in [false, true] {
            let mut payer = unit(HERO, 200.);
            payer.actions = vec![action("strike", vec![hit.clone()])];
            let mut ally = unit(OWNER, 1.);
            ally.initial_hp = 900.;
            let mut s = scenario(vec![payer, ally], vec![vec![unit(PART, 1.)]]);
            s.max_actions = 1;
            install_guard(&mut s, vec![damage(5., target)]);
            s.mechanics.register_trigger(Trigger::new(
                OWNER,
                BattleEvent::BeforeBeingAttacked,
                vec![reward(1.)],
            ));
            if track_group {
                s.mechanics.register_trigger(Trigger::new(
                    OWNER,
                    BattleEvent::BattleStart,
                    vec![Effect::TeamShield {
                        key: 7,
                        amount: Expression::Constant { value: 10. },
                    }],
                ));
                // 同阵营受击只派发本人的响应。
                for (event, amount) in [
                    (BattleEvent::AfterBeingAttacked, 10.),
                    (BattleEvent::UnitAttacked, 20.),
                ] {
                    s.mechanics
                        .register_trigger(Trigger::new(OWNER, event, vec![reward(amount)]));
                }
            }
            let r = simulate(&s, 42).unwrap();
            assert_payment(&r);
            let ally = state(&r, OWNER);
            assert_eq!(ally.hp, 1.);
            assert_eq!(
                ally.energy,
                if track_group { 11. } else { 1. },
                "{hit:?}, {track_group}"
            );
        }
    }
}

#[test]
fn a_payment_hit_keeps_the_enemy_shields_from_before_the_outer_response() {
    let mut s = payer_attack(
        vec![damage(100., Target::AllEnemies)],
        vec![damage(10., Target::AllEnemies)],
    );
    s.allies[0].initial_hp = 50.;
    share_enemy_damage(&mut s, HERO);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::TeamShield {
            key: 7,
            amount: Expression::Constant { value: 10. },
        }],
    ));
    // 首次受击响应耗尽原盾。付款期间的内层攻击仍属于本组。
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BeforeBeingAttacked,
        vec![Effect::TrueDamage {
            target: Target::SelfUnit,
            amount: Expression::Constant { value: 10. },
        }],
    ));
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::UnitAttacked,
        vec![Effect::Conditional {
            condition: Condition::AttackedWithShield { key: 7 },
            then_effects: vec![reward(10.)],
            else_effects: vec![reward(20.)],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    assert_completed(&r, HERO, 2., 1., 55.);
    assert_eq!((state(&r, OWNER).hp, state(&r, OWNER).energy), (945., 11.));
}

fn interrupted_group(response: Vec<Effect>) -> Scenario {
    let mut s = payer_attack(vec![damage(100., Target::AllEnemies)], response);
    s.allies[0].initial_hp = 50.;
    let mut second = unit(PART, 1.);
    second.initial_hp = 700.;
    s.waves[0].push(second);
    share_enemy_damage(&mut s, HERO);
    s
}

#[cfg(feature = "diagnostics")]
#[test]
fn payment_replay_places_each_first_hit_at_its_own_selection() {
    use battle_core::engine::{BattleSession, BattleStep};
    let mut s = interrupted_group(vec![
        reward(2.),
        Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 10.,
            hits: 1,
            can_crit: true,
            target: Target::EnemyLowestHp,
        },
        Effect::ForceDefeatSelf,
    ]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        lucky_hit_rate: 1.,
        ..Default::default()
    });
    for (mut session, interval) in [
        (BattleSession::new_player(&s, 42).unwrap(), true),
        (BattleSession::with_interval_events(&s, 42).unwrap(), true),
        (BattleSession::with_trace(&s, 42, true).unwrap(), false),
    ] {
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            let (id, op) = (d.id, d.legal.first().cloned());
            session.submit(id, op).unwrap();
        }
        if !interval {
            let result = session.into_result().unwrap();
            assert_payment(&result);
            assert!(result.events.iter().any(|e| e.kind == "lucky_hit"));
            assert!(result.events.iter().all(|e| e.kind != "hit_target"));
            continue;
        }
        let events = session.interval_events().unwrap();
        assert!(events
            .iter()
            .enumerate()
            .all(|(i, e)| e.index as usize == i));
        let order: Vec<_> = events
            .iter()
            .filter(|e| {
                matches!(e.kind.as_str(), "hit_target" | "lucky_hit" | "damage")
                    || (e.kind == "energy" && e.amount == Some(2.))
            })
            .map(|e| (e.kind.as_str(), e.target.clone().unwrap()))
            .collect();
        // OWNER 的命中保留外层选定位置。PART 的首次命中在付款中，早于内层幸运判定和分摊。
        assert_eq!(
            order,
            [
                ("hit_target", OWNER.into()),
                ("energy", HERO.into()),
                ("hit_target", PART.into()),
                ("lucky_hit", PART.into()),
                ("damage", HERO.into()),
                ("damage", PART.into()),
                ("damage", OWNER.into()),
                ("damage", PART.into()),
            ]
        );
    }
}

#[test]
fn group_visits_the_first_confirmed_target_before_the_first_preview() {
    use battle_core::expression::TargetContextField;
    let mut s = interrupted_group(vec![
        damage(10., Target::EnemyLowestHp),
        Effect::ForceDefeatSelf,
    ]);
    // 外层先预览 OWNER、PART。第一份分摊触发付款，PART 在付款中先实际受击。
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::AfterAttack,
        vec![Effect::ForEachAttackTarget {
            effects: vec![Effect::SetDynamicValue {
                key: "order".into(),
                value: Expression::TargetContext {
                    field: TargetContextField::TargetIndex,
                },
                target: Target::ContextTarget,
            }],
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_payment(&r);
    assert_completed(&r, HERO, 3., 2., 105.);
    assert_eq!(
        (state(&r, HERO).hp, state(&r, OWNER).hp, state(&r, PART).hp),
        (500., 950., 645.)
    );
    assert_eq!(state(&r, PART).dynamic_values[&"order".into()], 1.);
    assert_eq!(state(&r, OWNER).dynamic_values[&"order".into()], 2.);
}

#[test]
fn payment_hits_finish_locally_but_root_tasks_recheck_the_payer_at_outer_settlement() {
    let target = Target::AllyLowestHp;
    // 同一个目标分别走立即扣血、仅有分摊标记、实际分摊和真伤路径。
    for (outer, guard) in [
        (damage(1000., target), None),
        (damage(1000., target), Some(OWNER)),
        (damage(1000., target), Some(HERO)),
        (Effect::FixedDamage { target }, None),
        (Effect::MaxHpTrueDamage { target, ratio: 1. }, None),
        (lethal(target), None),
    ] {
        for revive in [false, true] {
            let mut payer = unit(HERO, 200.);
            payer.revival = Some(revival());
            payer.actions = vec![action("strike", vec![outer.clone()])];
            let mut ally = unit(OWNER, 1.);
            ally.initial_hp = 450.;
            let mut s = scenario(vec![payer, ally], vec![vec![unit(PART, 1.)]]);
            s.max_actions = 1;
            let mut response = vec![damage(10., Target::AllEnemies)];
            if revive {
                response.push(Effect::ForceDefeatSelf);
            }
            install_guard(&mut s, response);
            if let Some(guard) = guard {
                let share = timed_status(
                    &mut s,
                    "share",
                    StatusKind::Buff,
                    2,
                    &[],
                    None,
                    Target::AllAllies,
                )
                .unwrap();
                s.mechanics
                    .damage_shares
                    .insert("cw/status/share".into(), 0.5);
                s.mechanics.register_trigger(Trigger::new(
                    guard,
                    BattleEvent::BattleStart,
                    vec![share],
                ));
            }
            // 付款者先打中敌人。受保护者旁观这次命中，登记两项任务。
            let later = |root, amount| Effect::AtHitEnd {
                root,
                effects: vec![reward(amount)],
            };
            s.mechanics.register_trigger(Trigger {
                subject: Some(HERO.into()),
                uses: 1,
                ..Trigger::new(
                    OWNER,
                    BattleEvent::Hit,
                    vec![later(false, 1.), later(true, 10.)],
                )
            });
            let r = simulate(&s, 42).unwrap();
            assert_payment(&r);
            let payer = state(&r, HERO);
            let ally = state(&r, OWNER);
            assert_eq!(payer.revivals_left, u8::from(!revive));
            assert_eq!(
                payer.hp,
                if revive || guard == Some(HERO) {
                    500.
                } else {
                    1000.
                }
            );
            assert_eq!((ally.hp, state(&r, PART).hp), (1., 990.));
            assert_eq!(
                ally.energy,
                if revive { 1. } else { 11. },
                "{outer:?}, {guard:?}"
            );
        }
    }
}
