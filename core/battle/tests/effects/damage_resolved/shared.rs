//! 分摊份额沿用所属命中的类别和攻击编号。
use super::*;
use battle_core::modifiers::Property;

fn share(s: &mut Scenario, guard: UnitId) {
    let apply = timed_status(
        s,
        "guard",
        StatusKind::Buff,
        1,
        &[],
        None,
        Target::AllAllies,
    )
    .unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/guard".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![apply]));
}

fn follow_up_rewards(target: Target) -> Vec<Effect> {
    let award = |condition, amount| Effect::Conditional {
        condition,
        then_effects: vec![Effect::Energy { amount, target }],
        else_effects: vec![],
    };
    vec![
        award(Condition::IncomingFollowUp, 1.),
        award(
            Condition::HitAttackType {
                attack_type: AttackType::Insert,
            },
            10.,
        ),
    ]
}

#[test]
fn each_original_hit_and_its_share_keep_their_own_follow_up_type() {
    use FinalFormulaType::*;
    let (attacker, first, guard) = (UnitId(0), UnitId(1), UnitId(2));
    for final_formula in [Default, ByBaseDamage, ByPureDamage] {
        for first_is_follow_up in [true, false] {
            let mut s = scene(vec![Effect::FormulaDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 10. },
                element: DamageElement::Fixed {
                    element: Element::Ice,
                },
                attack_type: AttackType::Ultimate,
                final_formula,
                can_crit: false,
                target: Target::AllEnemies,
            }]);
            s.waves[0].push(unit(guard, 1.));
            install_profiles(&mut s);
            share(&mut s, guard);
            let alias = timed_status(
                &mut s,
                "alias",
                StatusKind::Buff,
                1,
                &[Property::UltimateAsFollowUp],
                None,
                if first_is_follow_up {
                    Target::SelfUnit
                } else {
                    Target::EventSource
                },
            )
            .unwrap();
            let switch = if first_is_follow_up {
                s.mechanics.register_trigger(Trigger::new(
                    attacker,
                    BattleEvent::BattleStart,
                    vec![alias],
                ));
                Effect::RemoveModifier {
                    id: "cw/status/alias".into(),
                    target: Target::EventSource,
                    from_any_source: true,
                }
            } else {
                alias
            };
            s.mechanics.register_trigger(Trigger::new(
                guard,
                BattleEvent::BeforeBeingAttacked,
                vec![flagged(EventFlag::TargetIsSelf, vec![switch])],
            ));
            // 原命中给各自目标回能，分摊份额给施放者回能，分别检查两种追击条件。
            s.mechanics.register_trigger(listen(
                BattleEvent::DamageResolved,
                vec![Effect::Conditional {
                    condition: Condition::EventFlag {
                        flag: EventFlag::SharedDamage,
                    },
                    then_effects: follow_up_rewards(Target::SelfUnit),
                    else_effects: follow_up_rewards(Target::EventTarget),
                }],
            ));
            #[cfg(feature = "diagnostics")]
            let r = {
                let result = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
                let hits: Vec<_> = result
                    .events
                    .iter()
                    .filter(|e| e.kind == "damage")
                    .map(|e| (e.attack_type, e.regarded_attack_type))
                    .collect();
                let expected = |alias: bool| {
                    (
                        Some(AttackType::Ultimate),
                        alias.then_some(AttackType::Insert),
                    )
                };
                assert_eq!(
                    hits,
                    [
                        expected(first_is_follow_up),
                        expected(first_is_follow_up),
                        expected(!first_is_follow_up)
                    ]
                );
                result
            };
            #[cfg(not(feature = "diagnostics"))]
            let r = simulate(&s, 42).unwrap();
            let (a, b) = if first_is_follow_up {
                (11., 0.)
            } else {
                (0., 11.)
            };
            close(state(&r, first).energy, a);
            close(state(&r, guard).energy, b);
            close(state(&r, attacker).energy, a);
            close(state(&r, first).hp, 995.);
            close(state(&r, guard).hp, 985.);
        }
    }
}

#[test]
fn shared_after_attack_damage_notifies_each_ally_once() {
    let (guard, ally, enemy) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(
        vec![unit(guard, 1.), unit(ally, 1.)],
        vec![vec![unit(enemy, 200.)]],
    );
    s.max_actions = 1;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(10., Target::AllEnemies)])];
    s.allies[0].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("show", vec![])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        performers: vec![AhaPerformer {
            owner: guard,
            number: 1,
            action: "show".into(),
            promoted_action: None,
        }],
        ..Default::default()
    });
    install_profiles(&mut s);
    share(&mut s, guard);
    s.mechanics.register_trigger(Trigger::new(
        enemy,
        BattleEvent::DamageResolved,
        vec![flagged(
            EventFlag::SharedDamage,
            vec![
                record("share", EventValue::AttackId),
                record("share_hit", EventValue::HitIndex),
            ],
        )],
    ));
    for owner in [guard, ally] {
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::AllyHpLostOncePerAttack,
            vec![flagged(EventFlag::TargetIsSelf, vec![reward(1.)])],
        ));
    }
    s.mechanics.register_trigger(Trigger::new(
        enemy,
        BattleEvent::AttackCompleted,
        vec![
            reward(1.),
            record("attack", EventValue::AttackId),
            record("total", EventValue::AttackDamage),
            record("hits", EventValue::HitIndex),
        ],
    ));
    let elation = Effect::ElationDamageBy {
        source: Target::EventSource,
        target: Target::AllEnemies,
        element: Element::Wind,
        ratio: 1.,
        additional: true,
    };
    for effect in [additional(100., false), elation] {
        let mut trial = s.clone();
        trial.mechanics.register_trigger(Trigger::new(
            enemy,
            BattleEvent::AfterAttack,
            vec![effect],
        ));
        let r = simulate(&trial, 42).unwrap();
        close(state(&r, guard).energy, 1.);
        close(state(&r, ally).energy, 1.);
        close(state(&r, guard).hp, 835.);
        close(state(&r, ally).hp, 945.);
        let attacker = state(&r, enemy);
        close(attacker.energy, 1.);
        close(attacker.dynamic_values[&"total".into()], 220.);
        close(attacker.dynamic_values[&"hits".into()], 2.);
        close(
            attacker.dynamic_values[&"share".into()],
            attacker.dynamic_values[&"attack".into()],
        );
        close(attacker.dynamic_values[&"share_hit".into()], 2.);

        // 同一动作内另起一次攻击，两人各收到第二次通知。
        trial.waves[0][0].actions[0].effects = vec![
            Effect::AttackInstance {
                effects: vec![damage(10., Target::AllEnemies)],
            };
            2
        ];
        let twice = simulate(&trial, 42).unwrap();
        close(state(&twice, guard).energy, 2.);
        close(state(&twice, ally).energy, 2.);
        close(state(&twice, enemy).energy, 2.);
        close(state(&twice, guard).hp, 670.);
        close(state(&twice, ally).hp, 890.);
    }
}
