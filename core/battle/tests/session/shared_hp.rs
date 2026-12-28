//! 召唤部位独立受击，损血归入当前召唤者。
use crate::common::*;
use battle_core::{engine::simulate, model::*};

#[test]
fn shared_hp_counts_loss_once_and_keeps_separate_toughness_and_shields() {
    let mut s = scene();
    let t = Target::ContextTarget;
    for i in [UnitId(1), UnitId(2)] {
        s.mechanics.toughness.insert(i, 60.);
        s.mechanics.max_toughness.insert(i, 60.);
    }
    let Effect::WithTargets { effects, .. } = &mut s.allies[0].actions[0].effects[0] else {
        unreachable!()
    };
    effects.insert(
        0,
        Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 30.,
            max_total: 100.,
            duration_turns: 0,
            target: t,
        },
    );
    effects.push(Effect::Toughness {
        amount: 10.,
        target: t,
    });
    effects.push(Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 20.,
        target: t,
    });
    let r = simulate(&s, 1).unwrap();
    let main = state(&r, UnitId(1));
    let part = state(&r, UnitId(2));
    close(main.hp, 950.);
    close(part.hp, 950.);
    close(main.accumulated_hp_loss, 70.);
    close(part.accumulated_hp_loss, 0.);
    close(main.toughness, 60.);
    close(part.toughness, 50.);
}
#[test]
fn lethal_part_hit_advances_the_owner_or_retires_both() {
    for phases in [true, false] {
        let mut s = scene();
        s.waves[0][0].initial_hp = 10.;
        if phases {
            s.mechanics.enemy_phases.insert(
                UnitId(1),
                vec![EnemyPhase {
                    max_hp: 1500.,
                    toughness: None,
                    actions: None,
                    clear_modifiers: false,
                }],
            );
        }
        let r = simulate(&s, 1).unwrap();
        for i in [UnitId(1), UnitId(2)] {
            let u = state(&r, i);
            close(u.hp, if phases { 1500. } else { 0. });
            assert_eq!(u.alive, phases);
        }
    }
}
#[test]
fn independent_enemies_cannot_be_registered_as_parts() {
    let mut s = scene();
    s.mechanics.shared_hp_reserves.insert(UnitId(1));
    assert!(simulate(&s, 1).is_err());
}

fn scene() -> Scenario {
    let mut hero = unit(UnitId(0), 200.);
    hero.actions = vec![action(
        "hit",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 0,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(100., Target::ContextTarget)],
        }],
    )];
    let mut s = scenario(
        vec![hero],
        vec![vec![unit(UnitId(1), 10.), unit(UnitId(2), 10.)]],
    );
    s.max_actions = 1;
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.mechanics.shared_hp_reserves.insert(UnitId(2));
    s.mechanics.triggers.push(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::BeforeCaster,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    ));
    s
}

#[test]
fn part_hit_reduces_the_owner_pool_once() {
    let s = scene();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 900.);
    close(state(&r, UnitId(2)).hp, 900.);
}

#[test]
fn part_keeps_its_slot_until_the_owner_changes_phase_or_revives() {
    for event in [BattleEvent::AfterAttack, BattleEvent::Death] {
        let mut s = scene();
        s.waves[0][0].initial_hp = 10.;
        s.waves[0].extend([unit(UnitId(3), 10.), unit(UnitId(4), 10.)]);
        s.mechanics.enemy_reserves = [(UnitId(3), UnitId(1)), (UnitId(4), UnitId(2))].into();
        s.mechanics.shared_hp_reserves = [UnitId(3)].into();
        s.mechanics.queue_capacity = Some(3);
        let (subject, hp) = if event == BattleEvent::AfterAttack {
            s.mechanics.enemy_phases.insert(
                UnitId(1),
                vec![EnemyPhase {
                    max_hp: 1500.,
                    toughness: None,
                    actions: None,
                    clear_modifiers: false,
                }],
            );
            (UnitId(0), 1500.)
        } else {
            s.waves[0][0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            (UnitId(1), 500.)
        };
        s.mechanics.register_trigger(Trigger {
            subject: Some(subject.into()),
            ..Trigger::new(
                UnitId(2),
                event,
                vec![Effect::SummonEnemy {
                    nearest_end: false,
                    inherit_hp: false,
                    delay_ratio: 1.,
                }],
            )
        });
        let r = simulate(&s, 1).unwrap();
        assert_eq!(r.units.len(), 4, "{event:?}");
        close(state(&r, UnitId(1)).hp, hp);
        close(state(&r, UnitId(3)).hp, hp);
        assert_eq!(
            r.queue.unwrap().active_slots,
            [3, 1, 2].map(|i| Some(UnitId(i)))
        );
    }
}

#[test]
fn part_revives_with_the_current_pool_before_listeners_run() {
    use battle_core::expression::{Expression, TargetHealthField};

    let mut s = scene();
    let owner = UnitId(1);
    let part = UnitId(2);
    s.waves[0][1].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        uses: 1,
        ..Trigger::new(
            part,
            BattleEvent::BeforeDamage,
            vec![Effect::ForceDefeatSelf],
        )
    });
    s.waves[0][1].max_energy = 1000.;
    s.mechanics.register_trigger(Trigger {
        subject: Some(part.into()),
        ..Trigger::new(
            part,
            BattleEvent::HpChanged,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::TargetHealth {
                    target: Target::SelfUnit,
                    field: TargetHealthField::Hp,
                },
            }],
        )
    });
    for hp in [700., 300.] {
        s.waves[0][0].initial_hp = hp;
        let r = simulate(&s, 1).unwrap();
        close(state(&r, owner).hp, hp);
        close(state(&r, part).hp, hp);
        close(state(&r, part).energy, hp);
        assert_eq!(state(&r, part).revivals_left, 0);
    }
}

#[test]
fn defeated_part_stays_dead_when_the_owner_pays_hp() {
    let mut s = scene();
    s.allies[0].actions[0].effects.clear();
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(2),
            BattleEvent::EnemyEntered,
            vec![Effect::ForceDefeatSelf],
        )
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(1),
            BattleEvent::EnemyDefeated,
            vec![Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 0.2 },
                minimum_hp: 1.,
                target: Target::SelfUnit,
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 800.);
    assert!(!state(&r, UnitId(2)).alive);
}

#[test]
fn part_revival_charges_do_not_block_refill_after_the_owner_dies() {
    let mut s = scene();
    s.waves[0].extend((3..=5).map(|i| unit(UnitId(i), 10.)));
    s.mechanics.enemy_reserves = [(UnitId(5), UnitId(1))].into();
    s.mechanics.shared_hp_reserves = [UnitId(5)].into();
    s.mechanics.queue_capacity = Some(2);
    s.waves[0][0].initial_hp = 20.;
    s.waves[0][4].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.triggers.insert(
        0,
        Trigger::new(
            UnitId(2),
            BattleEvent::BattleStart,
            vec![Effect::ForceDefeatSelf],
        ),
    );
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, UnitId(1)).alive);
    assert!(!state(&r, UnitId(5)).alive);
    let queue = r.queue.unwrap();
    assert_eq!(queue.active_slots, [Some(UnitId(3)), Some(UnitId(4))]);
    assert!(queue.remaining_ids.is_empty());
}

#[test]
fn part_reads_the_owner_recoverable_cap_during_entry() {
    use battle_core::{
        expression::{Expression, TargetHealthField},
        modifiers::{Property, PropertyChange},
    };
    let mut s = scene();
    s.waves[0][1].max_energy = 1000.;
    let wound = war_buff(&mut s, "wound", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("wound")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::RecoverableHpReduction,
            value: Expression::Constant { value: 0.35 },
        });
    s.mechanics.triggers[0].effects.insert(0, wound);
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            UnitId(2),
            BattleEvent::EnemyEntered,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::TargetHealth {
                    target: Target::SelfUnit,
                    field: TargetHealthField::RecoverableHpCap,
                },
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).energy, 650.);
}

#[test]
fn owner_health_limit_is_visible_on_parts_before_the_next_hit() {
    let mut s = scene();
    let mut wound = damage_mark(&mut s, "wound", -0.5);
    s.mechanics
        .modifier_definitions
        .get_mut("wound")
        .unwrap()
        .properties[0]
        .property = battle_core::modifiers::Property::MaxHpRatio;
    if let Effect::AddModifier { target, .. } = &mut wound {
        *target = Target::SelfUnit;
    }
    s.mechanics.triggers[0].effects.push(wound);
    s.allies[0].actions[0].effects.clear();
    let r = simulate(&s, 1).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        close(state(&r, id).max_hp, 500.);
        close(state(&r, id).hp, 500.);
    }
}

#[test]
fn part_shield_ends_with_its_owner() {
    for dies in [false, true] {
        let mut s = scene();
        s.waves[0].push(unit(UnitId(3), 10.));
        s.mechanics.enemy_reserves = [(UnitId(3), UnitId(1))].into();
        s.mechanics.shared_hp_reserves = [UnitId(3)].into();
        s.mechanics.triggers.push(Trigger::new(
            UnitId(3),
            BattleEvent::BattleStart,
            vec![Effect::TeamShield {
                key: 71,
                amount: battle_core::expression::Expression::Constant { value: 300. },
            }],
        ));
        if dies {
            s.mechanics.triggers.push(Trigger::new(
                UnitId(1),
                BattleEvent::BattleStart,
                vec![Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: 1. },
                    minimum_hp: 0.,
                    target: Target::SelfUnit,
                }],
            ));
        }
        s.allies[0].actions[0].effects = vec![damage(100., Target::AllEnemies)];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, if dies { 900. } else { 1000. });
    }
}
