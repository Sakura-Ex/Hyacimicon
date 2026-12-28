//! 角色队列顺序故意与行内格号不同。
use crate::common::*;
use battle_core::{engine::simulate, model::*};
use BattlePosition::*;
use BattleRow::*;
use TargetArea as A;
use TargetSide::*;

fn group(side: TargetSide, area: A, effect: Effect) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(side)
        },
        effects: vec![effect],
    }
}
fn pay() -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 0.01 },
        minimum_hp: 0.0,
        target: Target::ContextTarget,
    }
}
const OWNER: UnitId = UnitId(0);
const REAR: UnitId = UnitId(1);
const LEFT: UnitId = UnitId(2);
const GAP: UnitId = UnitId(3);
const DRAGON: UnitId = UnitId(4);
const OUTSIDE: UnitId = UnitId(5);
fn party(effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        [OWNER, REAR, LEFT, GAP, DRAGON, OUTSIDE]
            .map(|id| unit(id, 10.0))
            .to_vec(),
        vec![vec![unit(UnitId(6), 1.0)]],
    );
    s.mechanics.ally_positions = vec![
        Line {
            row: Front,
            slot: 1,
        },
        Line { row: Back, slot: 1 },
        Line {
            row: Front,
            slot: 0,
        },
        Line {
            row: Front,
            slot: 3,
        },
        Support,
        Beyond,
    ];
    s.max_actions = 1;
    s.allies[0].stats.speed = 100.0;
    s.allies[0].actions = vec![action("test", effects)];
    s
}

#[test]
fn implicit_front_and_back_slots_keep_independent_counts() {
    let mut s = party(vec![
        group(
            Friendly,
            A::Slot {
                row: Front,
                slot: 1,
            },
            pay(),
        ),
        group(Friendly, A::Slot { row: Back, slot: 2 }, pay()),
        group(Friendly, A::Neighbors, pay()),
    ]);
    s.mechanics.ally_positions.clear();
    s.mechanics.currency_wars = [Back, Front, Back, Front, Back, Front]
        .map(|row| CurrencyWarsPanel {
            row,
            ..Default::default()
        })
        .to_vec();
    let r = simulate(&s, 5).unwrap();
    // 后台首格的邻位是第三位队员，前台第二格、后台第三格是第四、五位队员。
    for (id, loss) in [OWNER, REAR, LEFT, GAP, DRAGON, OUTSIDE]
        .into_iter()
        .zip([0., 0., 10., 10., 10., 0.])
    {
        close(state(&r, id).accumulated_hp_loss, loss);
    }
}

#[test]
fn first_slot_follows_replacement_and_wave_entry() {
    for queue in [true, false] {
        let mut hero = unit(UnitId(0), 200.);
        let mut first = unit(UnitId(1), 1.);
        first.initial_hp = 200.;
        let (other_id, next_id) = if queue {
            (UnitId(2), UnitId(3))
        } else {
            (UnitId(3), UnitId(2))
        };
        let other = unit(other_id, 1.);
        let next = unit(next_id, 1.);
        let mut kill = action("kill", vec![damage(1500., Target::EnemyLowestHp)]);
        kill.sp_cost = 1;
        hero.actions = vec![
            kill,
            action(
                "slot",
                vec![group(
                    Opposing,
                    A::Slot {
                        row: Front,
                        slot: 0,
                    },
                    damage(10., Target::ContextTarget),
                )],
            ),
        ];
        let waves = if queue {
            vec![vec![first, other, next]]
        } else {
            vec![vec![first], vec![next, other]]
        };
        let mut s = scenario(vec![hero], waves);
        s.max_actions = 2;
        s.ally_skill_points.initial = 1;
        s.mechanics.queue_capacity = queue.then_some(2);
        let r = simulate(&s, 5).unwrap();
        close(state(&r, UnitId(1)).hp, 0.);
        close(state(&r, other_id).hp, 1000.);
        close(state(&r, next_id).hp, 990.);
    }
}

#[test]
fn restraint_keeps_the_middle_slot_empty_for_blast() {
    let mut s = scenario(
        vec![
            unit(UnitId(0), 100.),
            unit(UnitId(1), 10.),
            unit(UnitId(2), 10.),
        ],
        vec![vec![unit(UnitId(3), 120.)]],
    );
    s.allies[1].initial_hp = 900.;
    let bind = s.register_restraint().unwrap();
    s.waves[0][0].actions = vec![action("grip", vec![bind])];
    s.allies[0].actions = vec![action(
        "blast",
        vec![
            group(Friendly, A::AllyBlast(OWNER), pay()),
            group(Friendly, A::AllyBlast(REAR), pay()),
        ],
    )];
    s.max_actions = 2;
    let r = simulate(&s, 5).unwrap();
    assert_eq!(state(&r, UnitId(1)).modifiers.len(), 1);
    close(state(&r, UnitId(0)).hp, 990.);
    close(state(&r, UnitId(1)).hp, 900.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

#[test]
fn friendly_targets_respect_gaps_rows_support_and_beyond() {
    for (area, expected) in [
        (A::Neighbors, vec![LEFT]),
        (A::AllyBlast(OWNER), vec![OWNER, LEFT]),
        (A::AllyBlast(DRAGON), vec![DRAGON]),
        (A::Ally(DRAGON), vec![DRAGON]),
        (A::Ally(OUTSIDE), vec![]),
        (A::Support, vec![DRAGON]),
        (A::Beyond, vec![OUTSIDE]),
        (A::Row(Back), vec![REAR]),
        (
            A::Slot {
                row: Front,
                slot: 3,
            },
            vec![GAP],
        ),
        (A::All, vec![OWNER, REAR, LEFT, GAP, DRAGON]),
    ] {
        let s = party(vec![group(Friendly, area, pay())]);
        let r = simulate(&s, 5).unwrap();
        for u in &s.allies {
            close(
                state(&r, u.id).hp,
                if expected.contains(&u.id) {
                    990.0
                } else {
                    1000.0
                },
            );
        }
    }
}

#[test]
fn ordinary_enemy_selection_and_blast_cannot_reach_support_or_beyond() {
    let mut s = party(vec![]);
    s.allies[0].initial_hp = 800.0;
    for i in [4, 5] {
        s.allies[i].initial_hp = 100.0;
    }
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 200.0;
    foe.actions = vec![action(
        "sweep",
        vec![
            damage(10.0, Target::AllEnemies),
            damage(20.0, Target::EnemyLowestHp),
            group(Opposing, A::Blast, damage(30.0, Target::ContextTarget)),
            group(Opposing, A::Splash, damage(40.0, Target::ContextTarget)),
        ],
    )];
    let r = simulate(&s, 5).unwrap();
    for (id, hp) in [
        (OWNER, 740.0),
        (LEFT, 920.0),
        (GAP, 990.0),
        (REAR, 990.0),
        (DRAGON, 100.0),
        (OUTSIDE, 100.0),
    ] {
        close(state(&r, id).hp, hp);
    }
}

#[test]
fn talent_shields_front_only_and_breaks_attack_ties_by_slot() {
    let mut s = party(vec![pay_self()]);
    let mark = damage_mark(&mut s, "cw/cover/owner/bonus", 0.2);
    let shield = Effect::Shield {
        scale: Scale::MaxHp,
        ratio: 0.,
        flat: 120.,
        max_total: 120.,
        duration_turns: 2,
        target: Target::ContextTarget,
    };
    s.mechanics.triggers.push(Trigger {
        owner: OWNER.into(),
        event: BattleEvent::TurnStart,
        subject: Some(OWNER.into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![
            group(Friendly, A::Row(Front), shield),
            Effect::WithTargets {
                selection: TargetSelection {
                    area: A::Row(Front),
                    exclude_self: true,
                    order: TargetOrder::HighestAttack,
                    count: Some(1),
                    ..TargetSelection::new(Friendly)
                },
                effects: vec![mark],
            },
        ],
    });
    for (gap_attack, chosen) in [(10.0, LEFT), (20.0, GAP)] {
        s.allies[3].stats.attack = gap_attack;
        let r = simulate(&s, 6).unwrap();
        for (u, p) in s.allies.iter().zip(&s.mechanics.ally_positions) {
            let b = state(&r, u.id);
            close(
                b.shield,
                if matches!(p, Line { row: Front, .. }) {
                    120.0
                } else {
                    0.0
                },
            );
            assert_eq!(!b.modifiers.is_empty(), u.id == chosen);
        }
    }
}
fn pay_self() -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 0.01 },
        minimum_hp: 0.0,
        target: Target::SelfUnit,
    }
}

#[test]
fn single_target_ties_keep_runtime_slot_and_center_order() {
    let single = |area| Effect::WithTargets {
        selection: TargetSelection {
            area,
            order: TargetOrder::LowestHpRatio,
            count: Some(1),
            ..TargetSelection::new(Friendly)
        },
        effects: vec![pay()],
    };
    let direct = Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 0.01 },
        minimum_hp: 0.0,
        target: Target::AllyLowestHp,
    };
    for (effect, left_hp, expected) in [
        (direct, 1000.0, OWNER),
        (single(A::All), 1000.0, LEFT),
        (single(A::AllyBlast(OWNER)), 1000.0, OWNER),
        (single(A::AllyBlast(OWNER)), 900.0, LEFT),
    ] {
        let mut s = party(vec![effect]);
        s.allies[2].initial_hp = left_hp;
        let r = simulate(&s, 5).unwrap();
        for u in &s.allies {
            close(
                state(&r, u.id).accumulated_hp_loss,
                if u.id == expected { 10.0 } else { 0.0 },
            );
        }
    }
}

#[test]
fn orders_use_current_values_and_skip_defeated_units() {
    for (order, expected) in [
        (TargetOrder::Fastest, OWNER),
        (TargetOrder::HighestMaxHp, LEFT),
        (TargetOrder::LowestHp, REAR),
        (TargetOrder::LowestHpRatio, LEFT),
    ] {
        let mut s = party(vec![
            group(
                Friendly,
                A::Ally(GAP),
                Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: 1.0 },
                    minimum_hp: 0.0,
                    target: Target::ContextTarget,
                },
            ),
            Effect::WithTargets {
                selection: TargetSelection {
                    order,
                    count: Some(1),
                    ..TargetSelection::new(Friendly)
                },
                effects: vec![pay()],
            },
        ]);
        s.allies[1].initial_hp = 500.0;
        s.allies[2].stats.max_hp = 2000.0;
        s.allies[2].initial_hp = 600.0;
        s.allies[3].stats.max_hp = 3000.0;
        let r = simulate(&s, 5).unwrap();
        assert!(!state(&r, GAP).alive);
        let b = state(&r, expected);
        close(b.accumulated_hp_loss, b.max_hp * 0.01);
    }
}

#[test]
fn random_selection_freezes_distinct_targets_or_draws_with_replacement() {
    for repeat in [true, false] {
        let s = party(vec![Effect::WithTargets {
            selection: TargetSelection {
                area: A::Row(Front),
                order: TargetOrder::Random,
                exclude_self: true,
                count: Some(5),
                repeat,
                ..TargetSelection::new(Friendly)
            },
            effects: vec![pay()],
        }]);
        let run = || {
            let r = simulate(&s, 42).unwrap();
            [LEFT, GAP].map(|id| state(&r, id).accumulated_hp_loss)
        };
        let a = run();
        assert_eq!(a, run());
        close(a.iter().sum(), if repeat { 50.0 } else { 20.0 });
    }
}

#[test]
fn direct_selection_checks_exclusions_and_repeat_count() {
    let pick = |area, repeat| Effect::WithTargets {
        selection: TargetSelection {
            area,
            order: TargetOrder::Random,
            count: Some(3),
            repeat,
            exclude_self: true,
            ..TargetSelection::new(Friendly)
        },
        effects: vec![pay()],
    };
    let s = party(vec![
        pick(A::Ally(OWNER), true),
        pick(A::Ally(DRAGON), true),
        pick(
            A::Slot {
                row: Front,
                slot: 0,
            },
            false,
        ),
        pick(
            A::Slot {
                row: Front,
                slot: 2,
            },
            true,
        ),
    ]);
    let r = simulate(&s, 42).unwrap();
    for (u, loss) in s.allies.iter().zip([0., 0., 10., 0., 30., 0.]) {
        close(state(&r, u.id).accumulated_hp_loss, loss);
    }
}

#[test]
fn equal_hp_at_the_cutoff_uses_formation_order() {
    for (n, count) in [
        (6, 3),
        (7, 3),
        (8, 3),
        (9, 3),
        (35, 3),
        (6, 9),
        (16, 2),
        (16, 6),
        (16, 7),
        (16, 8),
        (35, 8),
        (35, 9),
    ] {
        let mut s = scenario(
            (0..n).map(|i| unit(UnitId(i), 10.)).collect(),
            vec![vec![unit(UnitId(n), 1.)]],
        );
        s.max_actions = 1;
        s.mechanics.ally_positions = (0..n).rev().map(|slot| Line { row: Front, slot }).collect();
        s.allies[1].initial_hp = 100.;
        s.allies[0].stats.speed = 100.;
        s.allies[0].actions = vec![action(
            "lowest",
            vec![Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::LowestHp,
                    count: Some(count),
                    ..TargetSelection::new(Friendly)
                },
                effects: vec![pay()],
            }],
        )];
        let r = simulate(&s, 42).unwrap();
        // 1 号血量最低，其余按反向站位依次排入，人数可少于请求数。
        let expected: Vec<_> = std::iter::once(1)
            .chain((0..n).rev().filter(|&i| i != 1))
            .take(usize::from(count))
            .collect();
        for (i, u) in s.allies.iter().enumerate() {
            close(
                state(&r, u.id).accumulated_hp_loss,
                if expected.contains(&i) { 10. } else { 0. },
            );
        }
        #[cfg(feature = "diagnostics")]
        {
            let run = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
            let targets: Vec<_> = run
                .events
                .iter()
                .filter(|e| e.kind == "hp_consumed")
                .map(|e| e.target.clone())
                .collect();
            assert_eq!(
                targets,
                expected
                    .iter()
                    .map(|&i| Some(s.allies[i].id.into()))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn ranked_group_returns_only_eligible_units_when_slots_are_unfilled() {
    for (area, expected) in [(A::Row(Back), REAR), (A::Neighbors, LEFT)] {
        let mut s = party(vec![Effect::WithTargets {
            selection: TargetSelection {
                area,
                order: TargetOrder::LowestHp,
                count: Some(3),
                ..TargetSelection::new(Friendly)
            },
            effects: vec![pay()],
        }]);
        for i in 6..10 {
            s.allies.push(unit(UnitId(i), 10.0));
            s.mechanics.ally_positions.push(Beyond);
        }
        s.waves[0][0].id = UnitId(10);
        let result = simulate(&s, 17).unwrap();
        for ally in &s.allies {
            close(
                state(&result, ally.id).accumulated_hp_loss,
                if ally.id == expected { 10.0 } else { 0.0 },
            );
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn random_group_preserves_the_order_of_the_remaining_pool() {
    let draw = |count| Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::Random,
            count: Some(count),
            ..TargetSelection::new(Opposing)
        },
        effects: vec![damage(1500., Target::ContextTarget)],
    };
    for n in [5, 9] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.)],
            vec![(0..n).map(|i| unit(UnitId(i + 1), 1.)).collect()],
        );
        s.max_actions = 1;
        let mut run = |effects, seed| {
            s.allies[0].actions = vec![action("draw", effects)];
            battle_core::diagnostics::simulate(&s, seed, true)
                .unwrap()
                .events
                .into_iter()
                .filter(|e| e.kind == "damage")
                .map(|e| e.target)
                .collect::<Vec<_>>()
        };
        for seed in 0..8 {
            // 每次击倒一人后重新选，剩余单位仍按原格号排列。
            let successive = run(vec![draw(1); n], seed);
            assert_eq!(successive.len(), n);
            assert_eq!(run(vec![draw(12)], seed), successive);
        }
    }
}

#[test]
fn invalid_positions_and_selection_commands_fail_early() {
    let mut s = party(vec![pay_self()]);
    s.mechanics.ally_positions[1] = s.mechanics.ally_positions[0];
    assert!(simulate(&s, 0).is_err());
    s.mechanics.ally_positions.pop();
    assert!(simulate(&s, 0).is_err());
    let friendly = TargetSelection::new(Friendly);
    for selection in [
        TargetSelection {
            area: A::Support,
            ..TargetSelection::new(Opposing)
        },
        TargetSelection {
            area: A::Blast,
            ..friendly
        },
        TargetSelection {
            count: Some(0),
            ..friendly
        },
        TargetSelection {
            order: TargetOrder::Random,
            repeat: true,
            ..friendly
        },
        TargetSelection {
            repeat: true,
            count: Some(1),
            ..friendly
        },
    ] {
        let invalid = party(vec![Effect::WithTargets {
            selection,
            effects: vec![pay()],
        }]);
        assert!(simulate(&invalid, 0).is_err(), "{selection:?}");
    }
}
