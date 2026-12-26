use crate::common::*;
use battle_core::{engine::simulate, model::*};
#[test]
fn repeated_enemy_entry_inherits_hp_and_keeps_previous_life() {
    let mut wolf = unit(UnitId(1), 150.);
    wolf.stats.max_hp = 1250.;
    wolf.initial_hp = 700.;
    wolf.actions = vec![action(
        "call",
        vec![Effect::SummonEnemy {
            nearest_end: true,
            inherit_hp: true,
            delay_ratio: 0.8,
        }],
    )];
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("clear", vec![damage(800., Target::EnemyLowestHp)])];
    let mut s = scenario(vec![hero], vec![vec![wolf, unit(UnitId(2), 10.)]]);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.max_actions = 1;
    let r = simulate(&s, 7).unwrap();
    let first = state(&r, UnitId(2));
    close(first.hp, 700.);
    close(first.max_hp, 1250.);
    close(first.remaining_distance, 8000.);
    s.allies[0].actions = vec![action("clear", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 3;
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.units.len(), 3);
    close(state(&r, UnitId(2)).hp, 690.);

    s.allies[0].actions = vec![action(
        "clear",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 1,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(800., Target::ContextTarget)],
        }],
    )];
    let r = simulate(&s, 7).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(3)).hp, 700.);
    s.mechanics.queue_capacity = Some(1);
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.units.len(), 2);
}
