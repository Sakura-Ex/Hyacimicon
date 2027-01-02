//! 生命上限在整笔写入后生效，首个回调和后续效果读取同一份面板。
use super::*;

fn with_performer() -> Scenario {
    let mut s = setup();
    s.allies[0].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("show", vec![])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        performers: vec![AhaPerformer {
            owner: UnitId(0),
            action: "show".into(),
            promoted_action: None,
            number: 1,
        }],
        base_damage: 100.,
        speed: 1.,
        ..Default::default()
    });
    s
}

#[test]
fn elation_balance_settles_before_the_first_result_with_or_without_listeners() {
    let personal = Resource::Target {
        target: Target::SelfUnit,
        kind: UnitResource::Banger,
    };
    for resource in [Resource::Punchlines, personal] {
        for listen in [false, true] {
            let mut s = with_performer();
            let speed = apply(
                &mut s,
                "pace",
                Property::conversion(Speed),
                resource.clone().read(ResourceField::Amount),
            );
            let threshold = speed_threshold(&mut s, Target::SelfUnit);
            if listen {
                s.mechanics.register_trigger(Trigger::new(
                    UnitId(0),
                    BattleEvent::PunchlinesGained,
                    vec![],
                ));
            }
            let change = |value, key| Effect::ChangeResource {
                resource: resource.clone(),
                operation: ResourceOperation::Set,
                amount: num(value),
                on_result: vec![save(key, E::MaxHp), fill()],
            };
            s.allies[0].actions[0] = action(
                "measure",
                vec![speed, threshold, change(100., "high"), change(0., "low")],
            );
            let r = simulate(&s, 1).unwrap();
            let u = state(&r, UnitId(0));
            let v = &u.dynamic_values;
            assert_eq!(
                (v[&"high".into()], v[&"low".into()], u.max_hp, u.hp),
                (1500., 1000., 1000., 1000.),
                "{resource:?}, listen={listen}"
            );
        }
    }
}

#[test]
fn moment_exchange_preserves_hp_until_the_first_banger_notice() {
    use battle_core::expression::FieldValue;
    let mut s = with_performer();
    s.max_av = 40.;
    s.max_actions = 6;
    s.mechanics.aha_moment.as_mut().unwrap().speed = 300.;
    // 开场好活 20、笑点 1。兑换后总和仍为 21，不能在扣笑点和给好活之间截断生命。
    let balance = E::Add {
        left: Box::new(E::Field {
            field: FieldValue::Punchlines,
        }),
        right: Box::new(E::Field {
            field: FieldValue::Banger,
        }),
    };
    let pace = apply(
        &mut s,
        "pace",
        Property::conversion(Speed),
        times(difference(balance, num(20.)), 100.),
    );
    let threshold = speed_threshold(&mut s, Target::SelfUnit);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![pace, threshold, fill()],
    ));
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(0));
    assert_eq!((u.speed, u.max_hp, u.hp), (300., 1500., 1500.));
}

#[test]
fn banger_expiry_commits_before_turn_end() {
    let mut s = with_performer();
    s.max_actions = 10;
    s.max_av = 120.;
    let pace = apply(
        &mut s,
        "pace",
        Property::conversion(Speed),
        times(
            E::TargetBanger {
                target: Target::SelfUnit,
            },
            5.,
        ),
    );
    let threshold = speed_threshold(&mut s, Target::SelfUnit);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![pace, threshold],
    ));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::TurnEnd,
        vec![save("end", E::MaxHp)],
    ));
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, UnitId(0));
    assert_eq!(
        (u.speed, u.max_hp, u.dynamic_values[&"end".into()]),
        (100., 1000., 1000.)
    );
}

#[test]
fn part_defeat_survives_the_team_shield_limit_change() {
    use battle_core::expression::TargetHealthField;
    let mut s = setup();
    let (owner, part) = (UnitId(1), UnitId(2));
    s.waves[0].push(unit(part, 1.));
    let pace = apply(
        &mut s,
        "pace",
        Property::conversion(Speed),
        E::TargetHealth {
            target: Target::SelfUnit,
            field: TargetHealthField::Shield,
        },
    );
    let limit = speed_threshold(&mut s, Target::SelfUnit);
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::WaveStart,
        vec![
            Effect::ShareHp {
                target: Target::AllAllies,
            },
            pace,
            limit,
        ],
    ));
    s.mechanics.register_trigger(Trigger::new(
        part,
        BattleEvent::WaveStart,
        vec![
            Effect::TeamShield {
                key: 1,
                amount: num(200.),
            },
            Effect::ForceDefeatSelf,
        ],
    ));
    for revives in [false, true] {
        s.waves[0][1].revival = revives.then_some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let r = simulate(&s, 1).unwrap();
        let member = state(&r, part);
        assert_eq!(state(&r, owner).hp, 1000.);
        assert_eq!(member.hp, if revives { 1000. } else { 0. });
        assert_eq!(member.revivals_left, 0);
    }
}

#[test]
fn capped_rescue_does_not_skip_the_next_phase() {
    let mut s = setup();
    s.mechanics.hp_occupation = Some(HpOccupation {
        owner: UnitId(0),
        minimum: 0.,
        loss_ratio: 1.,
        phase_retention: 0.,
        phase_limit: 0.9,
        excluded: Default::default(),
    });
    s.mechanics.enemy_phases.insert(
        UnitId(1),
        vec![EnemyPhase {
            max_hp: 1500.,
            ..Default::default()
        }],
    );
    s.allies[0].actions = vec![action("hit", vec![damage(1000., Target::AllEnemies)])];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BeforeIncapacitation,
        vec![Effect::RestoreEventHpPoints { amount: 100. }],
    ));
    let r = simulate(&s, 1).unwrap();
    let boss = state(&r, UnitId(1));
    assert_eq!(
        (boss.phase, boss.hp, boss.recoverable_hp_cap),
        (2, 1500., 1500.)
    );
}

fn peak(stat: battle_core::mechanics::attributes::Attribute) -> E {
    E::Field {
        field: battle_core::expression::FieldValue::AttributePeak(stat),
    }
}

fn difference(left: E, right: E) -> E {
    E::Subtract {
        left: Box::new(left),
        right: Box::new(right),
    }
}

#[test]
fn peak_chains_keep_original_hp_and_ignore_provisional_samples_in_either_order() {
    let owner = UnitId(0);
    for reverse in [false, true] {
        let mut s = setup();
        s.allies[0].stats.speed = 150.;
        s.mechanics
            .dynamic_values
            .insert(owner, [("pace".into(), 0.)].into());
        let pace = || E::Variable { key: "pace".into() };
        let mut stats = [Attack, Defense, DamageBonus, Speed];
        if reverse {
            stats.reverse();
        }
        let mut effects = stats
            .map(|stat| Effect::TrackAttributePeak { stat })
            .to_vec();
        // pace 从 0 变为 100。攻击力峰值和防御力峰值依次从 10 升至 110。
        // 试算时速度暂降到 60、增伤暂升到 90，两端的速度都是 160、增伤都是 -10。
        effects.extend([
            apply(&mut s, "meter", Property::conversion(Attack), pace()),
            apply(&mut s, "link", Property::conversion(Defense), peak(Attack)),
            apply(
                &mut s,
                "bonus",
                Property::conversion(DamageBonus),
                difference(pace(), peak(Defense)),
            ),
            apply(
                &mut s,
                "speed",
                Property::conversion(Speed),
                difference(peak(Defense), pace()),
            ),
            speed_threshold(&mut s, Target::SelfUnit),
            fill(),
            save("pace", num(100.)),
        ]);
        s.mechanics
            .register_trigger(Trigger::on_dynamic_value_change(
                owner,
                "pace",
                vec![
                    save("maximum", E::MaxHp),
                    save("bonus", peak(DamageBonus)),
                    save("link", peak(Defense)),
                ],
            ));
        s.allies[0].actions = vec![action("measure", effects)];
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, owner);
        let v = &u.dynamic_values;
        assert_eq!((u.speed, u.max_hp, u.hp), (160., 1500., 1500.));
        assert_eq!(
            (v[&"maximum".into()], v[&"bonus".into()], v[&"link".into()]),
            (1500., 0., 110.)
        );
    }
}

#[test]
fn growing_and_oscillating_peaks_fail_before_observation() {
    for amount in [peak(Attack), difference(num(100.), peak(Attack))] {
        let mut s = setup();
        let feedback = apply(&mut s, "feedback", Property::conversion(Attack), amount);
        s.allies[0].actions = vec![action(
            "feedback",
            vec![Effect::TrackAttributePeak { stat: Attack }, feedback],
        )];
        let error = simulate(&s, 1).unwrap_err();
        assert!(
            error.contains("attribute peak conversion did not converge"),
            "{error}"
        );
    }
}
