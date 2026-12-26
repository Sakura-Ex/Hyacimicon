//! 弹射按本轮选中的实例计数，常规和额外施放分别开始。
use super::*;

fn dynamic_scene(hits: f64, selection: BounceSelection, enemies: Vec<Unit>) -> Scenario {
    single_effect(
        Effect::DynamicBounce {
            hits: Expression::Constant { value: hits },
            selection,
            repeat_factor: 0.5,
            effects: vec![strike()],
        },
        enemies,
    )
}

#[test]
fn bound_bounces_keep_the_original_reference_and_spread_at_each_landing() {
    let hit = Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: field(Field::IsPrimary),
        flat: field(Field::Distance),
        hits: 1,
        can_crit: false,
        target: Target::ContextTarget,
    };
    let effects = vec![hit.clone(), spread(TargetArea::ContextBlast, hit)];
    let dynamic = |selection| Effect::DynamicBounce {
        hits: Expression::Constant { value: 2. },
        selection,
        repeat_factor: 1.,
        effects: effects.clone(),
    };
    for bounce in [
        dynamic(BounceSelection::BoundFirst),
        dynamic(BounceSelection::PreferUnhit),
    ] {
        let mut first = unit(UnitId(1), 1.);
        first.initial_hp = 9.;
        let mut s = single_effect(bounce, vec![first, unit(UnitId(2), 1.)]);
        s.mechanics
            .triggers
            .push(track_target(BattleEvent::AttackSegmentEnd));
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, UnitId(1)).alive);
        // 首段击杀原主目标，邻位受 1 点扩散。次段直击仍按邻位计 1，扩散以新落点为中心计 10。
        close(state(&r, UnitId(2)).hp, 988.);
        close(state(&r, UnitId(2)).energy, 2.);
    }
}

#[test]
fn dynamic_hits_must_be_finite_positive_integers_within_the_bounce_limit() {
    for hits in [-1., 0., 0.5, 2.25, 256., f64::INFINITY, f64::NAN] {
        let s = dynamic_scene(hits, BounceSelection::Random, vec![unit(UnitId(1), 1.)]);
        let reason = if hits.is_finite() {
            "dynamic bounce hits must be an integer in 1..=255"
        } else {
            "nonfinite dynamic expression result"
        };
        assert_eq!(simulate(&s, 42).unwrap_err(), reason);
    }
    let s = single_effect(
        Effect::DynamicBounce {
            hits: Expression::Constant { value: 255. },
            selection: BounceSelection::BoundFirst,
            repeat_factor: 1.,
            effects: vec![damage(1., Target::ContextTarget)],
        },
        vec![unit(UnitId(1), 1.)],
    );
    close(state(&simulate(&s, 42).unwrap(), UnitId(1)).hp, 745.);
}

#[test]
fn prefer_unhit_tracks_repeated_templates_as_distinct_instances_in_small_and_large_groups() {
    for n in [2, 6, 7, 12] {
        let s = dynamic_scene(
            (n + 1) as f64,
            BounceSelection::PreferUnhit,
            (1..=n).map(|i| unit(UnitId(i), 1.)).collect(),
        );
        let r = simulate(&s, 42).unwrap();
        let mut losses: Vec<_> = r
            .units
            .iter()
            .filter(|u| !u.ally)
            .map(|u| u.accumulated_hp_loss)
            .collect();
        losses.sort_unstable_by(f64::total_cmp);
        // 每个实例先受 10 点伤害，最后一段只有一人再受 5 + 1 点。
        assert_eq!(&losses[..n - 1], vec![10.; n - 1]);
        close(losses[n - 1], 16.);
    }
}

#[test]
fn prefer_unhit_rebuilds_the_pool_after_death_and_skips_forbidden_targets() {
    let mut s = dynamic_scene(
        4.,
        BounceSelection::PreferUnhit,
        [UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
            .map(|id| unit(id, 1.))
            .to_vec(),
    );
    s.waves[0][0].initial_hp = 9.;
    let hide = crate::common::restrict_turn(
        &mut s,
        "hide",
        Permission::Target,
        Target::ContextTarget,
        None,
    );
    s.allies[0].actions[0].effects.insert(
        0,
        spread(
            TargetArea::Slot {
                row: BattleRow::Front,
                slot: 1,
            },
            hide,
        ),
    );
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(1)).alive);
    close(state(&r, UnitId(2)).hp, 1000.);
    let mut losses = [UnitId(3), UnitId(4)].map(|id| state(&r, id).accumulated_hp_loss);
    losses.sort_unstable_by(f64::total_cmp);
    assert_eq!(losses, [10., 16.]);
}

#[cfg(feature = "diagnostics")]
#[test]
fn manual_first_target_then_only_new_targets_until_the_pool_is_exhausted() {
    let enemies = [UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
        .map(|id| unit(id, 1.))
        .to_vec();
    let s = dynamic_scene(6., BounceSelection::PreferUnhit, enemies.clone());
    for invalid in [vec![UnitId(2)], vec![UnitId(4), UnitId(4)]] {
        let error = replay_bounces(&s, Some(UnitId(2)), &invalid).unwrap_err();
        assert!(error.contains("illegal uniform_enemy target"), "{error}");
    }
    // 第四段只剩 a 未选，不消耗记录。覆盖过所有实例后可连续两段重复选择 b。
    let r = replay_bounces(
        &s,
        Some(UnitId(2)),
        &[UnitId(4), UnitId(3), UnitId(2), UnitId(2)],
    )
    .unwrap();
    let targets: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.target.clone().unwrap())
        .collect();
    assert_eq!(
        targets,
        [
            EventId::Unit(UnitId(2)),
            EventId::Unit(UnitId(4)),
            EventId::Unit(UnitId(3)),
            EventId::Unit(UnitId(1)),
            EventId::Unit(UnitId(2)),
            EventId::Unit(UnitId(2))
        ]
    );
    close(state(&r, UnitId(2)).accumulated_hp_loss, 20.5);
    // 指定首段后自由随机的模式允许立即再次选中 b。
    let unrestricted = dynamic_scene(2., BounceSelection::BoundFirst, enemies);
    let r = replay_bounces(&unrestricted, Some(UnitId(2)), &[UnitId(2)]).unwrap();
    close(state(&r, UnitId(2)).accumulated_hp_loss, 16.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn anaxa_starts_a_new_preferred_pool_for_the_extra_skill() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let mut file = ScenarioFile::from_slice(include_bytes!(
        "../../../examples/anaxa-s2-full-battle.json"
    ))
    .unwrap();
    let s = &mut file.battle;
    s.max_actions = 2;
    s.allies[0].stats.crit_rate = 0.;
    // 开场施加场景本身的揭秘状态，让第一次战技登记额外施放。
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::AddModifier {
            id: "sublimation_disclosure".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllEnemies,
        }],
    });
    // 手选战技与额外战技均锁定 enemy_1，第二段必须打 enemy_2，后续三段可重复。
    let mut draws = Vec::new();
    for step in [1, 2] {
        for _ in 0..3 {
            draws.push(json!({"step":step, "actor":0, "action":"140502_skill",
                       "result":{"kind":"uniform_enemy","target":1}}));
        }
    }
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version": 1,
        "steps": [
            {"point": "insert", "choice": {"kind": "skip"}},
            {"point": "normal_turn", "choice": {
                "kind": "action", "actor": 0, "action": "140502_skill", "target": 1
            }},
            {"point": "insert", "choice": {"kind": "skip"}}
        ],
        "random_outcomes": draws
    }))
    .unwrap();
    let report = replay(&file, 42, &script).unwrap();
    let r = report.battle_result();
    let hits: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "damage")
        .map(|e| e.target.clone().unwrap())
        .collect();
    assert_eq!(
        hits,
        [1, 2, 1, 1, 1]
            .repeat(2)
            .into_iter()
            .map(|i| EventId::Unit(UnitId(i)))
            .collect::<Vec<_>>()
    );
    assert_eq!(r.ally_skill_points, 2);
    close(state(r, UnitId(0)).energy, 60.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn constant_bounce_round_trip_preserves_the_seeded_sequence() {
    use serde_json::json;
    let enemies = [UnitId(1), UnitId(2), UnitId(3)]
        .map(|id| unit(id, 1.))
        .to_vec();
    let encoded = json!({"type":"dynamic_bounce", "hits":{"op":"constant","value":8.0},"selection":"bound_first", "repeat_factor":0.5, "effects":[strike()]});
    let effect: Effect = serde_json::from_value(encoded.clone()).unwrap();
    assert_eq!(serde_json::to_value(&effect).unwrap(), encoded);
    let fixed = single_effect(effect, enemies.clone());
    let dynamic = dynamic_scene(8., BounceSelection::BoundFirst, enemies);
    let trace = |s: &Scenario, seed| {
        battle_core::diagnostics::simulate(s, seed, true)
            .unwrap()
            .events
            .into_iter()
            .filter(|e| e.kind == "damage")
            .map(|e| (e.target.unwrap(), e.amount.unwrap()))
            .collect::<Vec<_>>()
    };
    for seed in 0..8 {
        let hits = trace(&fixed, seed);
        assert_eq!(hits.len(), 8);
        assert_eq!(hits[0], (EventId::Unit(UnitId(1)), 10.));
        assert_eq!(trace(&dynamic, seed), hits);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn prefer_unhit_preserves_order_across_inline_and_heap_target_buffers() {
    for (n, expected) in [
        (6, &[1, 5, 3, 2, 6, 4, 5][..]),
        (7, &[1, 5, 3, 4, 7, 2, 6, 7][..]),
        (12, &[1, 8, 4, 5, 11, 6, 10, 12, 3, 9, 7, 2, 10][..]),
    ] {
        let s = dynamic_scene(
            (n + 1) as f64,
            BounceSelection::PreferUnhit,
            (1..=n).map(|i| unit(UnitId(i), 1.)).collect(),
        );
        let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
        let hits: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .map(|e| e.target.as_ref().unwrap().clone())
            .collect();
        assert_eq!(
            hits,
            expected
                .iter()
                .map(|&i| EventId::Unit(UnitId(i)))
                .collect::<Vec<_>>()
        );
    }
}
