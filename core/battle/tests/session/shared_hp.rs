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
