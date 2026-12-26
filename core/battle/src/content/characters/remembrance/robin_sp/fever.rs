//! 汇总攻击、治疗与护盾事件产生的气氛，控制乐手登台、倒计时扣减与退场。
use super::*;

fn timer(active: bool) -> Effect {
    Effect::SetTimer {
        key: TIMER.into(),
        speed: 140.,
        remaining_av: n(if active { 10000. / 140. } else { 0. }),
    }
}

fn increase(b: &CharacterBuild, amount: f64) -> Effect {
    MOOD.set(min(
        n(if b.eidolons >= 2 { 70. } else { 50. }),
        add(MOOD.read(), n(amount)),
    ))
}

fn energy(amount: f64) -> Effect {
    Effect::Energy {
        target: SelfUnit,
        amount,
    }
}

fn recharge(b: &CharacterBuild, t: &Tuning) -> Vec<Effect> {
    let mut give = vec![grant(CHARGED, SelfUnit), energy(3.)];
    if t.back {
        return vec![when(not(has(CHARGED, SelfUnit)), give)];
    }
    if !b.traces.b2 {
        return vec![];
    }
    give.push(RHYTHM.set(add(RHYTHM.read(), n(-1.))));
    vec![when(
        all(vec![not(has(CHARGED, SelfUnit)), at_least(RHYTHM, 1.)]),
        give,
    )]
}

/// 每次气氛变化或乐手入场后检查档位。一次跨过两档时直接登台，避免重复创建忆灵。
fn update(b: &CharacterBuild, t: &Tuning) -> Effect {
    let mut begin = vec![MEMBERS.set(n(3.)), aura::expose()];
    if b.eidolons >= 4 {
        begin.extend(recharge(b, t));
        begin.push(increase(b, 12.));
    }
    begin.extend(aura::begin(b, t));
    begin.push(timer(true));
    if b.eidolons >= 6 {
        begin.push(when(
            not(at_least(ENTERED, 1.)),
            vec![ENTERED.set(n(1.)), energy(140.)],
        ));
    }
    when(
        all(vec![
            at_least(MEMBERS, 1.),
            not(at_least(MEMBERS, 3.)),
            at_least(MOOD, 6.),
        ]),
        vec![branch(
            at_least(MOOD, 12.),
            begin,
            vec![when(
                not(at_least(MEMBERS, 2.)),
                vec![MEMBERS.set(n(2.)), aura::expose()],
            )],
        )],
    )
}

fn gain(b: &CharacterBuild, t: &Tuning, source: Target, value: f64) -> Vec<Effect> {
    let mut effects = recharge(b, t);
    if b.eidolons >= 2 {
        effects.push(when(
            all(vec![has(USING, source), not(has(ENCORE, source))]),
            vec![grant(ENCORE, source), increase(b, 2.)],
        ));
    }
    effects.push(increase(b, value));
    if !t.wars && b.traces.b1 {
        let tune = aura::chord(source, false);
        effects.push(if source == EventSource {
            when(Condition::EventSourceInTeam, vec![tune])
        } else {
            tune
        });
    }
    effects
}

pub(super) fn skill_gain(b: &CharacterBuild, t: &Tuning) -> Vec<Effect> {
    let mut effects = gain(b, t, SelfUnit, 6.);
    effects.push(update(b, t));
    effects
}

fn reset_turn() -> Vec<Effect> {
    [SUPPORT, CHARGED, ENCORE].into_iter().map(revoke).collect()
}

fn sources(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, t: &Tuning) {
    let eligible = if t.back {
        all(vec![
            Condition::AlliedSource {
                row: Some(BattleRow::Front),
            },
            not(has(MUSICIAN, EventSource)),
        ])
    } else {
        Condition::AlliedSource { row: None }
    };
    for event in [BattleEvent::TurnStart, BattleEvent::ExtraTurnStart] {
        listen(scene, event, None, reset_turn());
    }
    if b.eidolons >= 2 {
        scene.add_trigger_at(
            if t.back { 0 } else { -100 },
            Trigger::new(
                scene.owner(),
                BattleEvent::BeforeSkillUse,
                vec![when(eligible.clone(), vec![grant(USING, EventSource)])],
            ),
        );
        listen(
            scene,
            BattleEvent::ActionEnd,
            None,
            vec![Effect::RemoveModifier {
                id: USING.into(),
                target: EventSource,
                from_any_source: false,
            }],
        );
    }
    let mut attack = vec![when(
        Condition::OwnerHasModifier {
            target: EventSource,
            id: GUEST.into(),
        },
        vec![increase(b, 2.)],
    )];
    attack.extend(gain(b, t, EventSource, 1.));
    attack.push(update(b, t));
    listen(
        scene,
        BattleEvent::AttackStart,
        None,
        vec![when(eligible.clone(), attack)],
    );

    let mut support = vec![grant(SUPPORT, EventSource)];
    support.extend(gain(b, t, EventSource, 1.));
    support.push(update(b, t));
    for event in [BattleEvent::Heal, BattleEvent::ShieldGained] {
        let mut effects = vec![];
        if !t.back && b.traces.b2 {
            effects.push(when(
                all(vec![
                    Condition::EventSourceIsTeammate,
                    not(has(MUSICIAN, EventSource)),
                    Condition::Any {
                        conditions: vec![
                            Condition::EventFlag {
                                flag: EventFlag::TargetIsSelf,
                            },
                            has(MUSICIAN, EventTarget),
                        ],
                    },
                ]),
                vec![branch(
                    at_least(RHYTHM, 1.),
                    vec![RHYTHM.set(n(12.))],
                    vec![grant(CHARGED, SelfUnit), RHYTHM.set(n(11.)), energy(3.)],
                )],
            ));
        }
        effects.push(when(
            all(vec![eligible.clone(), not(has(SUPPORT, EventSource))]),
            support.clone(),
        ));
        listen(scene, event, None, effects);
    }
}

fn ranks(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    let owner = scene.owner();
    if b.eidolons > 0 {
        listen(
            scene,
            BattleEvent::DamageResolved,
            None,
            vec![when(
                all(vec![
                    at_least(MEMBERS, 1.),
                    Condition::TeamDamageToEnemy,
                    not(Condition::HitAttackType {
                        attack_type: AttackType::TrueDamage,
                    }),
                ]),
                vec![RECORD.set(add(
                    RECORD.read(),
                    Expr::Event {
                        field: EventValue::Damage,
                    },
                ))],
            )],
        );
    }
    if b.eidolons >= 6 {
        listen(
            scene,
            BattleEvent::EnergyOverflow,
            Some(owner),
            vec![when(
                has(FEVER, SelfUnit),
                vec![OVERFLOW.set(min(
                    n(140.),
                    add(
                        OVERFLOW.read(),
                        Expr::Event {
                            field: EventValue::ResourceAmount,
                        },
                    ),
                ))],
            )],
        );
        scene.add_trigger(Trigger {
            subject: Some(owner.into()),
            action: Some(ULTIMATE.into()),
            ..Trigger::new(
                owner,
                BattleEvent::ActionEnd,
                vec![when(
                    compare(OVERFLOW.read(), Comparison::Greater, n(0.)),
                    vec![
                        Effect::DynamicEnergy {
                            target: SelfUnit,
                            amount: OVERFLOW.read(),
                        },
                        OVERFLOW.set(n(0.)),
                    ],
                )],
            )
        });
    }
}

/// 每次计时结束扣除当前气氛的一半，最低扣 12 点。归零时由忆灵退场监听恢复主人的行动。
fn countdown(b: &CharacterBuild, id: UnitId) -> Vec<Effect> {
    let mut effects = reset_turn();
    if b.eidolons >= 6 {
        effects.push(energy(140.));
    }
    let cost = Expr::Maximum {
        left: n(12.).into(),
        right: mul(MOOD.read(), n(0.5)).into(),
    };
    effects.push(
        MOOD.set(Expr::Maximum {
            left: n(0.).into(),
            right: Expr::Subtract {
                left: MOOD.read().into(),
                right: cost.into(),
            }
            .into(),
        }),
    );
    effects.push(branch(
        compare(MOOD.read(), Comparison::Greater, n(0.)),
        vec![timer(true)],
        vec![Effect::DismissMemosprite { id }],
    ));
    effects
}

pub(super) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, t: &Tuning, id: UnitId) {
    let owner = scene.owner();
    sources(scene, b, t);
    ranks(scene, b);
    let mut enter = vec![
        MEMBERS.set(n(1.)),
        RECORD.set(n(0.)),
        grant(MUSICIAN, OwnedMemosprite),
        grant(WAIT, OwnedMemosprite),
        aura::expose(),
        Effect::RegenerateEnergy {
            target: SelfUnit,
            amount: n(20.),
        },
        update(b, t),
    ];
    if !t.back && b.technique {
        enter.push(when(
            has(aura::SONG, SelfUnit),
            vec![grant(aura::SONG, OwnedMemosprite)],
        ));
    }
    listen(scene, BattleEvent::MemospriteEnter, Some(id), enter);
    let mut leave = aura::clear();
    if b.eidolons >= 6 {
        leave.push(OVERFLOW.set(n(0.)));
    }
    leave.extend([
        timer(false),
        MEMBERS.set(n(0.)),
        RECORD.set(n(0.)),
        Effect::Advance {
            target: SelfUnit,
            fraction: 0.5,
        },
    ]);
    listen(scene, BattleEvent::MemospriteExit, Some(id), leave);
    let mut death = aura::clear();
    death.push(timer(false));
    for key in [MOOD, MEMBERS, RECORD, RHYTHM, OVERFLOW] {
        death.push(Effect::SetDynamicValue {
            target: EventTarget,
            key: key.into(),
            value: n(0.),
        });
    }
    listen(scene, BattleEvent::Death, Some(owner), death);
    scene.add_trigger(Trigger::on_timer(owner, TIMER, countdown(b, id)));
}
