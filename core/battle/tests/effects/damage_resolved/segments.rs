//! 同一攻击的各段共用出手生命，独立攻击重新绑定。
use super::*;

const HERO: UnitId = UnitId(0);
const FIRST: UnitId = UnitId(1);
const SECOND: UnitId = UnitId(2);

fn attacks() -> [Vec<Effect>; 5] {
    let scale = Scale::Attack;
    let target = Target::AllEnemies;
    let ratio = Expression::Constant { value: 0. };
    let flat = Expression::Constant { value: 25. };
    let element = DamageElement::RandomAll;
    let attack_type = AttackType::Direct;
    let elemental = Effect::ElementalDamage {
        scale,
        target,
        ratio: ratio.clone(),
        flat: flat.clone(),
        element,
        attack_type,
        can_crit: false,
    };
    let segment = Effect::AttackSegment {
        effects: vec![elemental.clone()],
    };
    [
        vec![Effect::Damage {
            scale,
            target,
            ratio: 0.,
            flat: 25.,
            hits: 2,
            can_crit: false,
        }],
        vec![Effect::DynamicDamage {
            scale,
            target,
            ratio: ratio.clone(),
            flat: flat.clone(),
            hits: 2,
            can_crit: false,
        }],
        vec![Effect::DynamicElementalDamage {
            scale,
            target,
            ratio,
            flat,
            element,
            attack_type,
            hits: 2,
            can_crit: false,
        }],
        vec![elemental; 2],
        vec![Effect::AttackInstance {
            effects: vec![segment; 2],
        }],
    ]
}

fn setup(effects: Vec<Effect>) -> Scenario {
    let mut s = scene(effects);
    s.waves[0].push(unit(SECOND, 1.));
    install_profiles(&mut s);
    // 监听器自伤也有一次段末通知。组末和攻击完成仅由外层攻击派发。
    s.mechanics.triggers = vec![
        listen(BattleEvent::AttackSegmentEnd, vec![reward(1.)]),
        listen(BattleEvent::AfterAttack, vec![reward(5.)]),
        listen(
            BattleEvent::AttackCompleted,
            vec![
                reward(10.),
                record("hits", EventValue::HitIndex),
                record("segments", EventValue::SegmentIndex),
            ],
        ),
    ];
    s
}

fn interrupt(s: &mut Scenario, event: BattleEvent, revive: bool) {
    if revive {
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    }
    let subject = if event == BattleEvent::BeforeDotHit {
        FIRST
    } else {
        HERO
    };
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(subject.into()),
        ..listen(event, vec![damage(1500., Target::SelfUnit)])
    });
}

#[test]
fn first_hit_keeps_its_damage_and_closes_only_the_started_segment() -> Result<(), String> {
    for effects in attacks() {
        for revive in [false, true] {
            let mut s = setup(effects.clone());
            interrupt(&mut s, BattleEvent::DamageResolved, revive);
            let r = simulate(&s, 42)?;
            assert_eq!(
                [FIRST, SECOND].map(|id| state(&r, id).hp),
                [975., 1000.],
                "{effects:?} revive={revive}"
            );
            let hero = state(&r, HERO);
            assert_eq!(hero.hp, if revive { 500. } else { 0. });
            if revive {
                assert_eq!(hero.energy, 17.);
                assert_eq!(hero.dynamic_values[&"hits".into()], 1.);
                assert_eq!(hero.dynamic_values[&"segments".into()], 1.);
            }
        }
    }
    Ok(())
}

#[test]
fn uninterrupted_segments_share_one_completion() -> Result<(), String> {
    for effects in attacks() {
        let r = simulate(&setup(effects), 42)?;
        assert_eq!([FIRST, SECOND].map(|id| state(&r, id).hp), [950., 950.]);
        let hero = state(&r, HERO);
        assert_eq!(hero.energy, 17.);
        assert_eq!(hero.dynamic_values[&"hits".into()], 4.);
        assert_eq!(hero.dynamic_values[&"segments".into()], 2.);
    }
    Ok(())
}

#[test]
fn revival_at_segment_end_allows_a_new_instance() -> Result<(), String> {
    let mut s = setup(vec![
        Effect::AttackInstance {
            effects: vec![damage(25., Target::AllEnemies); 2],
        },
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AllEnemies)],
        },
    ]);
    interrupt(&mut s, BattleEvent::AttackSegmentEnd, true);
    let r = simulate(&s, 42)?;
    assert_eq!([FIRST, SECOND].map(|id| state(&r, id).hp), [965., 965.]);
    assert_eq!(state(&r, HERO).energy, 33.);
    Ok(())
}

#[test]
fn revival_during_announcement_keeps_only_the_first_target() -> Result<(), String> {
    for effects in attacks() {
        for event in [
            BattleEvent::BeforeAttackHit,
            BattleEvent::ActionTargetResolved,
        ] {
            let mut s = setup(effects.clone());
            s.mechanics.triggers = vec![listen(
                event,
                vec![
                    reward(10.),
                    Effect::Energy {
                        amount: 1.,
                        target: Target::EventTarget,
                    },
                ],
            )];
            interrupt(&mut s, BattleEvent::BeforeAttackHit, true);
            let r = simulate(&s, 42)?;
            assert_eq!(
                [HERO, FIRST, SECOND].map(|id| state(&r, id).hp),
                [500., 1000., 1000.]
            );
            assert_eq!(
                [HERO, FIRST, SECOND].map(|id| state(&r, id).energy),
                [10., 1., 0.],
                "{event:?} {effects:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn resumed_outer_attack_stops_but_a_new_instance_can_announce_again() -> Result<(), String> {
    let mut s = setup(vec![
        Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: vec![damage(10., Target::AbilityTarget)],
            else_effects: vec![],
        },
        damage(20., Target::AllEnemies),
        Effect::AttackInstance {
            effects: vec![damage(30., Target::AllEnemies)],
        },
    ]);
    s.mechanics.triggers = vec![
        listen(
            BattleEvent::BeforeAttackHit,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::EventTarget,
            }],
        ),
        listen(
            BattleEvent::ActionTargetResolved,
            vec![Effect::Energy {
                amount: 10.,
                target: Target::EventTarget,
            }],
        ),
    ];
    interrupt(&mut s, BattleEvent::BeforeAttackHit, true);
    let r = simulate(&s, 42)?;
    assert_eq!([FIRST, SECOND].map(|id| state(&r, id).hp), [970., 970.]);
    assert_eq!([FIRST, SECOND].map(|id| state(&r, id).energy), [12., 11.]);
    Ok(())
}

#[test]
fn replacing_a_target_cancels_only_its_pending_hit() -> Result<(), String> {
    let mut s = setup(attacks()[0].clone());
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..listen(
            BattleEvent::BeforeFirstHit,
            vec![damage(1500., Target::EventTarget)],
        )
    });
    let r = simulate(&s, 42)?;
    assert_eq!([FIRST, SECOND].map(|id| state(&r, id).hp), [475., 950.]);
    assert_eq!(state(&r, HERO).dynamic_values[&"hits".into()], 3.);
    Ok(())
}

#[test]
fn pending_hits_recheck_the_attacker_after_each_response() -> Result<(), String> {
    for (hit, event) in [
        (
            Effect::MaxHpTrueDamage {
                target: Target::AllEnemies,
                ratio: 0.1,
            },
            BattleEvent::BeforeFirstHit,
        ),
        (
            Effect::DotAttack {
                element: Element::Fire,
                ratio: 1.,
                target: Target::AllEnemies,
            },
            BattleEvent::BeforeDotHit,
        ),
        (damage(10., Target::AllEnemies), BattleEvent::BeforeGroupHit),
    ] {
        let mut s = setup(vec![hit]);
        s.mechanics.triggers = vec![listen(BattleEvent::BeforeFirstHit, vec![reward(1.)])];
        interrupt(&mut s, event, true);
        let r = simulate(&s, 42)?;
        assert_eq!(
            [HERO, FIRST, SECOND].map(|id| state(&r, id).hp),
            [500., 1000., 1000.],
            "{event:?}"
        );
        assert_eq!(
            state(&r, HERO).energy,
            if event == BattleEvent::BeforeGroupHit {
                0.
            } else {
                1.
            }
        );
    }
    Ok(())
}

#[test]
fn late_dot_announcement_stops_before_the_next_target_and_next_effect() -> Result<(), String> {
    // DotAttack 在本段取得名单后才补报。后续随机直击没有提前确定的落点。
    let next = Effect::MaxHpTrueDamage {
        ratio: 0.1,
        target: Target::EnemyRandomUniform,
    };
    let mut s = setup(vec![
        Effect::DotAttack {
            element: Element::Fire,
            ratio: 1.,
            target: Target::AllEnemies,
        },
        next.clone(),
    ]);
    s.mechanics.triggers = vec![
        listen(BattleEvent::BeforeAttackHit, vec![reward(1.)]),
        listen(BattleEvent::ActionTargetResolved, vec![reward(10.)]),
        Trigger::new(HERO, next.on_start(), vec![reward(50.)]),
    ];
    interrupt(&mut s, BattleEvent::BeforeAttackHit, true);
    let r = simulate(&s, 42)?;
    assert_eq!(
        [HERO, FIRST, SECOND].map(|id| state(&r, id).hp),
        [500., 1000., 1000.]
    );
    assert_eq!(state(&r, HERO).energy, 11.);
    Ok(())
}
