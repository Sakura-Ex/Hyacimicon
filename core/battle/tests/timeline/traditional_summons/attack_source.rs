//! 攻击事件的监听主体和单位来源分别匹配。
use super::*;

#[test]
fn controlled_attack_uses_its_axis_for_listeners_and_its_owner_for_unit_effects() {
    use BattleEvent::*;
    for commanded in [false, true] {
        for event in [
            AttackStart,
            BeforeAttackHit,
            AttackSegmentEnd,
            AfterAttack,
            AttackCompleted,
        ] {
            let mut input = opening_summon();
            let (owner, ally, enemy) = (UnitId(0), UnitId(1), UnitId(2));
            input.allies.push(unit(ally, 90.));
            number_enemies(&mut input);
            input
                .mechanics
                .controlled_summons
                .insert("summon".into(), !commanded);
            input.max_actions = if commanded { 2 } else { 1 };
            if commanded {
                input.allies[0].actions = vec![action(
                    "call",
                    vec![Effect::ControlSummon {
                        id: "summon".into(),
                        active: true,
                        immediate: true,
                    }],
                )];
            } else {
                input.mechanics.traditional_summons[0].speed = 200.;
            }
            for (listener, condition, amount, target) in [
                (
                    owner,
                    Condition::EventFlag {
                        flag: EventFlag::SourceIsSelf,
                    },
                    1.,
                    Target::SelfUnit,
                ),
                (ally, Condition::EventSourceInTeam, 2., Target::SelfUnit),
                (
                    ally,
                    Condition::EventSourceIsTeammate,
                    4.,
                    Target::EventSource,
                ),
                (enemy, Condition::EventSourceIsEnemy, 8., Target::SelfUnit),
            ] {
                let mut trigger = Trigger::new(
                    listener,
                    event,
                    vec![Effect::Conditional {
                        condition,
                        then_effects: vec![Effect::Energy { amount, target }],
                        else_effects: vec![],
                    }],
                );
                trigger.subject = Some(EventId::Axis("summon".into()));
                input.mechanics.register_trigger(trigger);
            }
            // 按轴匹配的同一次攻击不会再次触发主人的单位主体监听。
            let mut unit_only = Trigger::new(
                owner,
                event,
                vec![Effect::Energy {
                    amount: 16.,
                    target: Target::SelfUnit,
                }],
            );
            unit_only.subject = Some(owner.into());
            input.mechanics.register_trigger(unit_only);
            let result = simulate(&input, 42).unwrap();
            assert_eq!(
                [owner, ally, enemy].map(|id| state(&result, id).energy),
                [5., 2., 8.],
                "{event:?}, commanded={commanded}"
            );
            close(state(&result, enemy).hp, 960.);
        }
    }
}

#[test]
fn controlled_damage_and_attack_completion_name_the_same_unit() {
    for effect in [
        damage(40., Target::EnemyLowestHp),
        Effect::MaxHpTrueDamage {
            ratio: 0.04,
            target: Target::EnemyLowestHp,
        },
    ] {
        let mut s = opening_summon();
        let (owner, enemy) = (UnitId(0), UnitId(1));
        s.max_actions = 1;
        s.mechanics.controlled_summons.insert("summon".into(), true);
        let pet = &mut s.mechanics.traditional_summons[0];
        pet.speed = 200.;
        pet.action.effects = vec![effect];
        for (event, amount) in [
            (BattleEvent::DamageResolved, 1.),
            (BattleEvent::AttackCompleted, 10.),
        ] {
            s.mechanics.register_trigger(Trigger::new(
                enemy,
                event,
                vec![Effect::Energy {
                    amount,
                    target: Target::EventSource,
                }],
            ));
        }
        let result = simulate(&s, 42).unwrap();
        close(state(&result, owner).energy, 11.);
        close(state(&result, enemy).hp, 960.);
    }
}

#[test]
fn single_use_summon_keeps_an_independent_attack_source() {
    let mut s = opening_summon();
    let owner = UnitId(0);
    s.max_actions = 2;
    s.mechanics.traditional_summons[0]
        .action
        .effects
        .push(Effect::DismissSummon);
    s.allies[0].actions = vec![action(
        "deploy",
        vec![Effect::DeploySingleUseSummon {
            action: "summon_strike".into(),
            immediate: true,
        }],
    )];
    let mut trigger = Trigger::new(
        owner,
        BattleEvent::AttackCompleted,
        vec![
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
            Effect::Energy {
                amount: 10.,
                target: Target::EventSource,
            },
        ],
    );
    trigger.subject = Some(EventId::Axis("summon".into()));
    s.mechanics.register_trigger(trigger);
    let result = simulate(&s, 42).unwrap();
    close(state(&result, owner).energy, 1.);
    close(state(&result, UnitId(1)).hp, 960.);
}

#[test]
fn single_use_summon_keeps_the_hit_alias_and_the_independent_source() {
    for (original, energy) in [(AttackType::Direct, 0.), (AttackType::TrueDamage, 11.)] {
        let mut s = opening_summon();
        let (owner, enemy) = (UnitId(0), UnitId(1));
        s.max_actions = 2;
        s.allies[0].actions = vec![action(
            "deploy",
            vec![Effect::DeploySingleUseSummon {
                action: "summon_strike".into(),
                immediate: true,
            }],
        )];
        let hit = Effect::MaxHpTrueDamage {
            ratio: 0.1,
            target: Target::AllEnemies,
        };
        s.mechanics.traditional_summons[0].action.effects = vec![
            Effect::WithAttackTypeAlias {
                original,
                regarded_as: AttackType::Insert,
                effects: vec![hit.clone()],
            },
            hit,
            Effect::DismissSummon,
        ];

        let reward = |condition, amount| Effect::Conditional {
            condition,
            then_effects: vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        };
        s.mechanics.register_trigger(Trigger {
            subject: Some(EventId::Axis("summon".into())),
            ..Trigger::new(
                enemy,
                BattleEvent::DamageResolved,
                vec![
                    reward(Condition::IncomingFollowUp, 1.),
                    reward(
                        Condition::HitAttackType {
                            attack_type: AttackType::Insert,
                        },
                        10.,
                    ),
                    Effect::Energy {
                        amount: 20.,
                        target: Target::EventSource,
                    },
                ],
            )
        });
        let r = simulate(&s, 42).unwrap();
        // 仅第一击能取到本招声明的真伤别名。独立召唤轴仍没有可选的来源单位。
        close(state(&r, enemy).hp, 800.);
        close(state(&r, enemy).energy, energy);
        close(state(&r, owner).energy, 0.);
    }
}

#[test]
fn active_attack_keeps_the_unit_source_and_matches_only_its_own_subject() {
    let (owner, ally, enemy, sprite) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    for actor in [ally, sprite] {
        let mut s = scenario(
            vec![unit(owner, 1.), unit(ally, 1.)],
            vec![vec![unit(enemy, 1.)]],
        );
        s.max_actions = 1;
        let mut attacker = unit(actor, 200.);
        attacker.actions = vec![action("strike", vec![damage(7., Target::EnemyLowestHp)])];
        if actor == ally {
            s.allies[1] = attacker;
        } else {
            s.mechanics.memosprites.push(Memosprite {
                owner,
                unit: attacker,
                position: BattlePosition::Line {
                    row: BattleRow::Front,
                    slot: 2,
                },
                dismiss_on_owner_death: true,
                currency_wars: None,
            });
            s.mechanics.triggers.push(Trigger::new(
                owner,
                BattleEvent::BattleStart,
                vec![Effect::SummonMemosprite { id: sprite }],
            ));
        }
        let mark = |amount, target| Effect::Energy { amount, target };
        for subject in [actor, owner] {
            let mut t = Trigger::new(
                owner,
                BattleEvent::AttackCompleted,
                vec![
                    mark(1., Target::EventSource),
                    mark(2., Target::EventTarget),
                    mark(if subject == actor { 4. } else { 8. }, Target::SelfUnit),
                ],
            );
            t.subject = Some(subject.into());
            s.mechanics.register_trigger(t);
        }
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, enemy).hp, 993.);
        assert_eq!(state(&r, actor).energy, 1.);
        assert_eq!(state(&r, enemy).energy, 2.);
        assert_eq!(state(&r, owner).energy, 4.);
    }
}
