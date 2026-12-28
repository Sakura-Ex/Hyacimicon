use super::target_loss as lost;
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};

const XUEYI: UnitId = UnitId(0);

fn build(id: u32) -> CharacterBuild {
    let mut b = super::build_at(XUEYI, id, Some(0.));
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    b
}
fn scene(b: CharacterBuild, n: usize, weak: bool, team: TeamBuild) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(XUEYI, 100.), BattleRow::Front),
            (unit(UnitId(1), 1.), BattleRow::Front),
        ],
        n,
    );
    if b.id == 1214 {
        s.mechanics.currency_wars.clear();
    }
    for foe in &mut s.waves[0] {
        foe.stats.toughness_broken = false;
        s.mechanics.toughness.insert(foe.id, 500.);
        s.mechanics.max_toughness.insert(foe.id, 500.);
        s.mechanics
            .natural_weaknesses
            .insert(foe.id, if weak { vec![Element::Quantum] } else { vec![] });
    }
    s.ally_skill_points.initial = 1;
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    s
}
fn cast(s: &Scenario, kind: ActionKind, target: UnitId) -> BattleResult {
    super::play_steps(
        s,
        battle_core::engine::BattleSession::new(s, 42).unwrap(),
        &[(0, kind, Some(target))],
    )
}
fn karma(r: &BattleResult) -> f64 {
    state(r, XUEYI).dynamic_values[&"xueyi.karma".into()]
}
#[test]
fn basic_and_blast_use_real_targets_sp_energy_and_actual_toughness() {
    let s = scene(build(1214), 5, true, TeamBuild::default());
    let basic = cast(&s, ActionKind::Basic, UnitId(4));
    assert_eq!(basic.ally_skill_points, 2);
    close(state(&basic, XUEYI).energy, 20.);
    close(state(&basic, UnitId(4)).toughness, 490.);
    close(karma(&basic), 1.);
    close(lost(&basic, UnitId(4)), 9.);
    let blast = cast(&s, ActionKind::Skill, UnitId(4));
    assert_eq!(blast.ally_skill_points, 0);
    close(state(&blast, XUEYI).energy, 30.);
    for (id, loss, hp) in [
        (UnitId(2), 0., 0.),
        (UnitId(3), 10., 6.3),
        (UnitId(4), 20., 12.6),
        (UnitId(5), 10., 6.3),
        (UnitId(6), 0., 0.),
    ] {
        close(state(&blast, id).toughness, 500. - loss);
        close(lost(&blast, id), hp);
    }
    close(karma(&blast), 4.);
}
#[test]
fn replacement_has_half_off_element_reduction_but_base_does_not() {
    for (id, remaining) in [(1214, 500.), (121402, 490.)] {
        let s = scene(build(id), 1, false, TeamBuild::default());
        let r = cast(&s, ActionKind::Skill, UnitId(2));
        close(state(&r, UnitId(2)).toughness, remaining);
        close(karma(&r), (500. - remaining) / 10.);
    }
}
#[test]
fn ultimate_ignores_weakness_and_only_s2_applies_coffin() {
    for (id, stars, av) in [
        (1214, 1, 0.),
        (121402, 1, 25.),
        (121402, 2, 25.),
        (121402, 3, 999.),
    ] {
        let mut b = build(id);
        b.initial_energy = Some(120.);
        b.stars = stars;
        let s = scene(b, 2, false, TeamBuild::default());
        let r = cast(&s, ActionKind::Ultimate, UnitId(3));
        close(state(&r, UnitId(3)).toughness, 460.);
        close(lost(&r, UnitId(2)), 0.);
        close(state(&r, XUEYI).energy, 5.);
        close(karma(&r), 4.);
        close(r.enemy_timeline_suspension.remaining_av, av);
        let uses = state(&r, XUEYI)
            .dynamic_values
            .get(&"xueyi.shackle_coffin_uses".into())
            .copied();
        assert_eq!(uses, (id == 121402).then_some(1.));
    }
}
fn teammate(s: &mut Scenario, reduce: bool) {
    s.allies[0].stats.speed = 1.;
    s.allies[1].stats.speed = 200.;
    let mut effects = vec![
        damage(1., Target::AllEnemies),
        damage(1., Target::AllEnemies),
    ];
    if reduce {
        effects.push(Effect::Toughness {
            amount: 5.,
            target: Target::AllEnemies,
        });
    }
    s.allies[1].actions = vec![action("multi", vec![Effect::AttackInstance { effects }])];
}
#[test]
fn teammate_charge_counts_attacks_not_hits_or_enemies() {
    for (id, reduce, expected) in [
        (1214, false, 0.),
        (1214, true, 1.),
        (121402, false, 1.),
        (121402, true, 2.),
    ] {
        let mut s = scene(build(id), 3, true, TeamBuild::default());
        teammate(&mut s, reduce);
        close(karma(&simulate(&s, 42).unwrap()), expected);
    }
}
#[test]
fn idle_teammate_never_counts_as_an_attack() {
    let mut s = scene(build(121402), 2, true, TeamBuild::default());
    s.allies[1].stats.speed = 200.;
    close(karma(&simulate(&s, 42).unwrap()), 0.);
}

// 队友每50行动值出手。用时间限制固定主动出手次数，留出追击的插入窗口。
fn follow(b: CharacterBuild, n: usize, weak: bool, team: TeamBuild, turns: usize) -> Scenario {
    let mut s = scene(b, n, weak, team);
    teammate(&mut s, false);
    s.allies[0].initial_hp = 500.;
    s.max_av = turns as f64 * 50. + 1.;
    s.max_actions = 30;
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::Hit,
        subject: Some(XUEYI.into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    });
    s
}
#[test]
fn s2_follow_up_bounces_six_times_then_hits_each_enemy_without_recharging() {
    for (rank, turns) in [(0, 8), (5, 8), (6, 6)] {
        let mut b = build(121402);
        b.eidolons = rank;
        let mut s = follow(b, 3, true, TeamBuild::default(), turns);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).energy, 9.);
        close(state(&r, XUEYI).energy, 14.);
        close(karma(&r), 0.);
        for id in [UnitId(2), UnitId(3), UnitId(4)] {
            assert!(lost(&r, id) > 2. * turns as f64);
        }
        s.max_av -= 50.;
        let r = simulate(&s, 42).unwrap();
        close(karma(&r), (turns - 1) as f64);
        close(state(&r, UnitId(1)).energy, 0.);
    }
}
#[test]
fn base_follow_up_is_three_bounces_and_rank_two_heals_once() {
    for rank in 0..=2 {
        let mut b = build(1214);
        b.eidolons = rank;
        let mut s = follow(b, 1, false, TeamBuild::default(), 8);
        teammate(&mut s, true);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).energy, 3.);
        close(state(&r, XUEYI).energy, 6.);
        close(state(&r, XUEYI).hp, if rank == 2 { 550. } else { 500. });
        close(
            state(&r, UnitId(2)).toughness,
            if rank == 2 { 445. } else { 460. },
        );
        close(karma(&r), 0.);
    }
}
fn traits(fleet: usize, brk: usize) -> TeamBuild {
    TeamBuild {
        trait_status: vec![
            LineupTrait {
                id: Some(200502),
                members: brk,
                active_threshold: 0,
            },
            LineupTrait {
                id: None,
                members: 6,
                active_threshold: 6,
            },
            LineupTrait {
                id: Some(100102),
                members: fleet,
                active_threshold: 0,
            },
        ],
        ..Default::default()
    }
}
#[test]
fn innate_empowerment_compares_members_including_inactive_traits_and_ties_favor_damage() {
    let outcome = |fleet, brk| {
        let s = follow(build(121402), 1, true, traits(fleet, brk), 8);
        // 队友每次两段固定伤害，剔除这八次攻击后比较雪衣自身的倍率。
        let r = simulate(&s, 42).unwrap();
        (
            lost(&r, UnitId(2)) - 8. * 2. * 0.9,
            500. - state(&r, UnitId(2)).toughness,
        )
    };
    let equal = outcome(1, 1);
    assert_eq!(equal, outcome(2, 1));
    let more = outcome(1, 2);
    assert!(more.1 > 0.);
    close(equal.0, more.0 * 1.5);
    close(more.1, equal.1 * 1.5);
}
#[test]
fn charge_counts_separate_attacks_in_one_action_and_excludes_empty_toughness() {
    let mut s = scene(build(121402), 1, true, TeamBuild::default());
    teammate(&mut s, true);
    s.allies[1].actions[0].effects.push(Effect::AttackInstance {
        effects: vec![damage(1., Target::AllEnemies)],
    });
    close(karma(&simulate(&s, 42).unwrap()), 3.);
    s.mechanics.toughness.insert(UnitId(2), 0.);
    s.waves[0][0].stats.toughness_broken = true;
    close(karma(&simulate(&s, 42).unwrap()), 2.);
}
#[test]
fn overflow_returns_only_after_follow_up_and_requires_trace() {
    for enabled in [false, true] {
        let mut b = build(121402);
        b.traces.b3 = enabled;
        let mut s = follow(b, 1, true, TeamBuild::default(), 5);
        // 单次攻击给两层，先以一次无削韧攻击垫一层，合计九层。
        teammate(&mut s, true);
        s.mechanics.triggers.push(Trigger {
            owner: UnitId(1).into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies)],
            }],
        });
        s.max_av = 201.;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).energy, 7.);
        close(karma(&r), if enabled { 1. } else { 0. });
    }
}
#[cfg(feature = "diagnostics")]
#[test]
fn full_s2_form_round_trips_with_trait_counts_and_follow_up() {
    let mut b = build(121402);
    b.stars = 3;
    b.eidolons = 6;
    b.traces = Traces::default();
    let s = follow(b, 3, true, traits(1, 2), 6);
    let bytes = serde_json::to_vec(&s).unwrap();
    let restored: Scenario = serde_json::from_slice(&bytes).unwrap();
    for seed in [1, 42, 127] {
        let run = |scene| serde_json::to_value(simulate(scene, seed).unwrap()).unwrap();
        assert_eq!(run(&s), run(&restored));
    }
}

#[test]
fn technique_hits_all_before_first_turn_and_does_not_consume_sp() {
    let mut b = build(1214);
    b.technique = true;
    let s = scene(b, 2, true, TeamBuild::default());
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 0.);
    close(karma(&r), 4.);
    assert_eq!(r.ally_skill_points, 1);
    for id in [UnitId(2), UnitId(3)] {
        close(lost(&r, id), 7.2);
        close(state(&r, id).toughness, 480.);
    }
}
#[test]
fn season_auto_compares_skill_and_basic_even_when_both_are_affordable() {
    for (points, expected, energy) in [(0, 1, 20.), (1, 2, 20.), (3, 2, 30.)] {
        let mut s = scene(build(121402), 1, true, TeamBuild::default());
        s.ally_skill_points.initial = points;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, expected);
        close(state(&r, XUEYI).energy, energy);
    }
}
#[test]
fn rank_three_increases_basic_and_skill_levels_before_scaling() {
    let mut b = build(1214);
    b.eidolons = 3;
    let s = scene(b, 1, true, TeamBuild::default());
    close(
        lost(&cast(&s, ActionKind::Basic, UnitId(2)), UnitId(2)),
        9.9,
    );
    close(
        lost(&cast(&s, ActionKind::Skill, UnitId(2)), UnitId(2)),
        13.86,
    );
}
#[test]
fn first_trace_uses_star_break_bonus_and_caps_the_conversion() {
    for (stars, ratio) in [(1, 2.), (2, 3.), (3, 3.4)] {
        let dmg = |enabled| {
            let mut b = build(121402);
            b.stars = stars;
            b.traces.b1 = enabled;
            let s = scene(b, 1, true, TeamBuild::default());
            lost(&cast(&s, ActionKind::Basic, UnitId(2)), UnitId(2))
        };
        close(dmg(true) / dmg(false), ratio);
    }
}
#[test]
fn ultimate_reads_current_gauge_before_hit_and_includes_half_threshold() {
    for (current, bonus) in [(249., 0.), (250., 0.1), (500., 0.1)] {
        let mut b = build(1214);
        b.initial_energy = Some(120.);
        b.traces.b2 = true;
        let mut s = scene(b, 1, false, TeamBuild::default());
        s.mechanics.toughness.insert(UnitId(2), current);
        let r = cast(&s, ActionKind::Ultimate, UnitId(2));
        close(lost(&r, UnitId(2)), 22.5 * (1.6 + bonus));
        close(state(&r, UnitId(2)).toughness, current - 40.);
    }
}
#[test]
fn fourth_rank_break_buff_applies_before_ultimate_and_expires_after_two_turns() {
    let mut b = build(1214);
    b.eidolons = 4;
    b.traces.b1 = true;
    b.initial_energy = Some(120.);
    let mut s = scene(b, 1, true, TeamBuild::default());
    let r = cast(&s, ActionKind::Ultimate, UnitId(2));
    close(lost(&r, UnitId(2)), 22.5 * 2.);
    let active = |r: &BattleResult| state(r, XUEYI).modifiers.iter().any(|m| m.id == "xueyi.e4");
    assert!(active(&r));
    // 到达动作上限会跳过最后一次回合结束，按行动值观察两个完整回合。
    s.max_actions = 10;
    s.max_av = 201.;
    assert!(!active(&simulate(&s, 42).unwrap()));
}

#[test]
fn auto_ultimate_prefers_seventy_percent_health_over_the_first_intact_enemy() {
    for id in [1214, 121402] {
        let mut b = build(id);
        b.initial_energy = Some(120.);
        let mut s = scene(b, 2, false, TeamBuild::default());
        s.waves[0][1].initial_hp *= 0.7;
        assert_eq!(s.mechanics.ultimate_priority[&XUEYI], 30);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).toughness, 460.);
        close(state(&r, UnitId(2)).toughness, 500.);
    }
}

#[test]
fn auto_prefers_an_unbroken_quantum_weak_enemy_but_manual_target_wins() {
    let mut s = scene(build(1214), 3, false, TeamBuild::default());
    s.ally_skill_points.initial = 0;
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(4), vec![Element::Quantum]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(4)).toughness, 490.);
    let manual = cast(&s, ActionKind::Basic, UnitId(2));
    close(lost(&manual, UnitId(4)), 0.);
    close(lost(&manual, UnitId(2)), 9.);
}

#[test]
fn ultimate_breaks_a_short_gauge_and_counts_only_actual_loss() {
    let mut b = build(121402);
    b.initial_energy = Some(120.);
    let mut s = scene(b, 1, false, TeamBuild::default());
    s.mechanics.toughness.insert(UnitId(2), 5.);
    let r = cast(&s, ActionKind::Ultimate, UnitId(2));
    close(state(&r, UnitId(2)).toughness, 0.);
    close(karma(&r), 1.);
}

#[test]
fn rear_xueyi_is_inactive_and_conflicting_front_karma_rolls_back() {
    for back in [true, false] {
        let mut s = super::quantum_scene(
            vec![(
                unit(XUEYI, 100.),
                if back {
                    BattleRow::Back
                } else {
                    BattleRow::Front
                },
            )],
            1,
        );
        s.mechanics.ally_positions = vec![BattlePosition::Line {
            row: if back {
                BattleRow::Back
            } else {
                BattleRow::Front
            },
            slot: 0,
        }];
        if !back {
            s.mechanics
                .dynamic_values
                .entry(XUEYI)
                .or_default()
                .insert("xueyi.karma".into(), 3.);
        }
        let installed = s.install_lineup_with_fixed_allies(&[build(121402)], TeamBuild::default());
        if back {
            installed.unwrap();
            assert!(s.mechanics.roster_only.contains(&0));
            assert!(s.allies[0].actions.is_empty());
        } else {
            assert!(installed.is_err());
            assert_eq!(s.allies[0].actions[0].id, "wait");
        }
        assert!(s.mechanics.triggers.is_empty());
        assert!(s.mechanics.modifier_definitions.is_empty());
    }
}

#[test]
fn s2_star_tables_apply_to_each_bounce_and_single_finisher() {
    for (stars, strength, bounce, finish) in
        [(1, 2., 1.2, 1.), (2, 3.2, 1.5, 1.25), (3, 20., 12., 10.)]
    {
        let mut b = build(121402);
        b.stars = stars;
        let s = follow(b, 1, true, traits(1, 2), 8);
        let r = simulate(&s, 42).unwrap();
        let expected = 10. * (6. * bounce + finish) * strength * 2.25 * 0.9;
        close(lost(&r, UnitId(2)), 14.4 + expected);
    }
}

#[test]
fn first_bounce_kill_does_not_pay_for_remaining_hits_or_finisher() {
    let mut s = follow(build(121402), 1, true, TeamBuild::default(), 8);
    s.waves[0][0].initial_hp = 20.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 0.);
    close(state(&r, XUEYI).energy, 2.);
}

#[test]
fn base_first_rank_buffs_only_the_follow_up() {
    let run = |rank| {
        let mut b = build(1214);
        b.eidolons = rank;
        let mut s = follow(b, 1, true, TeamBuild::default(), 8);
        teammate(&mut s, true);
        lost(&simulate(&s, 42).unwrap(), UnitId(2)) - 14.4
    };
    close(run(0), 3. * 9. * 0.9);
    close(run(1), run(0) * 1.4);
}

#[test]
fn s2_ultimate_star_ratios_stack_with_the_correct_loss_bonus() {
    for (stars, power, ratio, bonus) in
        [(1, 2., 2.5, 0.6), (2, 3.2, 3.125, 0.9), (3, 20., 25., 1.2)]
    {
        let mut b = build(121402);
        b.stars = stars;
        b.initial_energy = Some(120.);
        let s = scene(b, 1, false, TeamBuild::default());
        let r = cast(&s, ActionKind::Ultimate, UnitId(2));
        close(
            lost(&r, UnitId(2)),
            10. * ratio * (1. + bonus) * power * 2.25 * 0.9,
        );
    }
}

fn repeated_ultimates(stars: u8) -> Scenario {
    let mut b = build(121402);
    b.stars = stars;
    b.initial_energy = Some(120.);
    b.break_damage = None;
    let mut s = scene(b, 1, false, TeamBuild::default());
    s.max_actions = 500;
    s.max_av = 60.;
    s.allies[0].stats.speed = 1000.;
    s.waves[0][0].stats.max_hp = 1e9;
    s.waves[0][0].initial_hp = 1e9;
    // 每个自然回合回满能量，让同一次锁定覆盖多次终结技。
    s.mechanics.triggers.push(Trigger {
        owner: XUEYI.into(),
        event: BattleEvent::TurnStart,
        subject: Some(XUEYI.into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 120.,
            target: Target::SelfUnit,
        }],
    });
    s
}

#[test]
fn shackle_coffin_does_not_refresh_or_spend_a_use_while_active() {
    for (stars, uses, elapsed) in [(1, 2, 110.), (2, 3, 135.), (3, 1, 1059.)] {
        let mut s = repeated_ultimates(stars);
        // 跨轮次时整场次数不重置。
        s.mechanics.cycles = vec![20., 40.];
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, XUEYI).dynamic_values[&"xueyi.shackle_coffin_uses".into()],
            f64::from(uses),
        );
        close(r.elapsed_av, elapsed);
    }
}

#[cfg(feature = "diagnostics")]
fn installed_lock(stars: u8, s: &mut Scenario) -> Effect {
    let built = repeated_ultimates(stars);
    let key = "xueyi.shackle_coffin_uses";
    // 把锁轴效果移植给测试单位时，一并登记它使用的次数槽。
    s.mechanics
        .register_variable_key(UnitId(0), VariableKey::new(2, key))
        .unwrap();
    s.mechanics
        .dynamic_values
        .entry(UnitId(0))
        .or_default()
        .insert(
            key.into(),
            built.mechanics.dynamic_values[&XUEYI][&key.into()],
        );
    let ultimate = built.allies[0]
        .actions
        .iter()
        .find(|a| a.kind == ActionKind::Ultimate)
        .unwrap();
    ultimate
        .effects
        .iter()
        .find(|effect| {
            let Effect::Conditional { then_effects, .. } = effect else {
                return false;
            };
            then_effects
                .iter()
                .any(|e| matches!(e, Effect::SuspendEnemyActions { .. }))
        })
        .unwrap()
        .clone()
}

#[cfg(feature = "diagnostics")]
#[test]
fn nested_lock_replays_without_spending_a_second_use() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let script: ReplayScript = serde_json::from_value(
        json!({"schema_version":1,"steps":[{"point":"insert","choice":{"kind":"skip"}},{"point":"insert","choice":{"kind":"skip"}}]}),
    )
    .unwrap();
    for (stars, elapsed) in [(1, 85.), (2, 85.), (3, 1059.)] {
        let mut s = scenario(vec![unit(UnitId(0), 1.)], vec![vec![unit(UnitId(1), 1.)]]);
        s.max_av = 60.;
        let lock = installed_lock(stars, &mut s);
        s.mechanics.triggers.push(Trigger {
            event: BattleEvent::BattleStart,
            owner: UnitId(0).into(),
            subject: None,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Repeat {
                count: battle_core::expression::Expression::Constant { value: 2. },
                effects: vec![lock],
            }],
        });
        let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let replayed = replay(&file, 42, &script).unwrap();
        let r = replayed.battle_result();
        close(r.elapsed_av, elapsed);
        close(
            state(r, UnitId(0)).dynamic_values[&"xueyi.shackle_coffin_uses".into()],
            1.,
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn installed_lock_action_keeps_its_per_battle_limit() {
    use battle_core::diagnostics::ScenarioFile;
    for (stars, uses, elapsed) in [(1, 2., 110.), (2, 3., 135.), (3, 1., 1059.)] {
        let mut s = scenario(
            vec![unit(UnitId(0), 1000.)],
            vec![vec![unit(UnitId(1), 1.)]],
        );
        s.max_av = 60.;
        let lock = installed_lock(stars, &mut s);
        s.allies[0].actions = vec![action("repeat", vec![lock])];
        let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let r = simulate(&file.battle, 42).unwrap();
        close(
            state(&r, UnitId(0)).dynamic_values[&"xueyi.shackle_coffin_uses".into()],
            uses,
        );
        close(r.elapsed_av, elapsed);
    }
}

#[test]
fn another_suspension_cannot_spend_xueyis_uses() {
    let mut s = repeated_ultimates(1);
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::BattleStart,
        owner: UnitId(1).into(),
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![
            Effect::SuspendEnemyActions { duration_av: 15. },
            Effect::SuspendCycleCountdown { duration_av: 15. },
        ],
    });
    let mut first = s.clone();
    first.max_actions = 1;
    let r = simulate(&first, 42).unwrap();
    close(r.enemy_timeline_suspension.remaining_av, 15.);
    close(
        state(&r, XUEYI)
            .dynamic_values
            .get(&"xueyi.shackle_coffin_uses".into())
            .copied()
            .unwrap_or_default(),
        0.,
    );
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 125.);
    close(
        state(&r, XUEYI).dynamic_values[&"xueyi.shackle_coffin_uses".into()],
        2.,
    );
    assert!(!state(&r, UnitId(1))
        .dynamic_values
        .contains_key(&"xueyi.shackle_coffin_uses".into()));
}

#[cfg(feature = "diagnostics")]
#[test]
fn installed_ultimate_serializes_both_independent_suspensions() {
    let s = repeated_ultimates(2);
    let encoded = serde_json::to_string(&s).unwrap();
    assert!(encoded.contains(r#""type":"suspend_enemy_actions""#));
    assert!(encoded.contains(r#""type":"suspend_cycle_countdown""#));
    let decoded: Scenario = serde_json::from_str(&encoded).unwrap();
    let r = simulate(&decoded, 42).unwrap();
    close(r.elapsed_av, 135.);
    close(
        state(&r, XUEYI).dynamic_values[&"xueyi.shackle_coffin_uses".into()],
        3.,
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn scene_rejects_removed_and_malformed_suspensions() {
    use battle_core::diagnostics::ScenarioFile;
    use serde_json::json;
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.allies[0].actions = vec![action("repeat", vec![])];
    let mut value = serde_json::to_value(s).unwrap();
    for bad in [
        json!({"type":"shackle_coffin","stars":1}),
        json!({"type":"suspend_enemy_timeline","duration_av":25.}),
        json!({"type":"suspend_enemy_actions"}),
        json!({"type":"suspend_cycle_countdown","duration_av":0.}),
        json!({"type":"shackle_coffin"}),
        json!({"type":"shackle_coffin","stars":4}),
        json!({"type":"shackle_coffin","stars":1,"typo":1}),
    ] {
        value["allies"][0]["actions"][0]["effects"] = json!([bad]);
        let input = serde_json::to_vec(&value).unwrap();
        assert!(ScenarioFile::from_slice(&input)
            .and_then(|file| simulate(&file.battle, 42))
            .is_err());
    }
}

#[test]
fn full_karma_follows_on_the_new_phase_and_spends_reserve_once() {
    for (rank, cap, reserve, follow_ups) in [(0, 8., 0., 1), (6, 6., 6., 2)] {
        let mut b = build(121402);
        b.eidolons = rank;
        b.traces.b3 = true;
        let mut s = scene(b, 1, true, TeamBuild::default());
        s.max_actions = 4;
        s.max_av = 65.;
        teammate(&mut s, false);
        let values = s.mechanics.dynamic_values.get_mut(&XUEYI).unwrap();
        values.insert("xueyi.karma".into(), cap - 1.);
        values.insert("xueyi.karma_overflow".into(), reserve);
        s.waves[0][0].initial_hp = 1.;
        s.mechanics.enemy_phases.insert(
            UnitId(2),
            vec![EnemyPhase {
                max_hp: 12345.,
                ..Default::default()
            }],
        );
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1 + follow_ups);
        assert!(state(&r, UnitId(2)).hp < 12345.);
        close(karma(&r), 0.);
        close(
            state(&r, XUEYI).dynamic_values[&"xueyi.karma_overflow".into()],
            0.,
        );
    }
}

#[test]
fn full_karma_keeps_its_place_ahead_of_later_wave_attacks() {
    let mut s = scene(build(121402), 2, true, TeamBuild::default());
    teammate(&mut s, false);
    for foe in &mut s.waves[0] {
        foe.initial_hp = 1.;
    }
    let second = s.waves[0].pop().unwrap();
    s.waves.push(vec![second]);
    s.mechanics
        .dynamic_values
        .get_mut(&XUEYI)
        .unwrap()
        .insert("xueyi.karma".into(), 7.);
    // 后登记的开波攻击击杀第一波并叠满恶报。第二波若抢先出手，雪衣将失去追击机会。
    let mut opening = s.allies[1].actions[0].clone();
    opening.kind = ActionKind::FollowUp;
    opening.id = "opening".into();
    s.allies[1].actions.push(opening);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::WaveStart,
        vec![Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some("opening".into()),
            target: Target::SelfUnit,
        }],
    ));
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(karma(&r), 0.);
    assert!(state(&r, XUEYI).energy > 0.);
}

#[test]
fn base_auto_compares_point_scarcity_and_splash_while_manual_keeps_both_actions() {
    for (targets, points, energy) in [(1, 1, 20.), (3, 5, 30.)] {
        let mut s = scene(build(1214), targets, true, TeamBuild::default());
        s.ally_skill_points.initial = points;
        let auto = simulate(&s, 42).unwrap();
        close(state(&auto, XUEYI).energy, energy);
        close(
            state(&cast(&s, ActionKind::Skill, UnitId(2)), XUEYI).energy,
            30.,
        );
        close(
            state(&cast(&s, ActionKind::Basic, UnitId(2)), XUEYI).energy,
            20.,
        );
    }
}

#[test]
fn typed_karma_overflow_and_coffin_reject_stale_initialization_atomically() {
    for key in [
        "xueyi.karma",
        "xueyi.karma_overflow",
        "xueyi.shackle_coffin_uses",
    ] {
        let mut s = super::quantum_scene(vec![(unit(XUEYI, 100.), BattleRow::Front)], 1);
        let b = super::build_at(XUEYI, 121402, Some(120.));
        s.mechanics
            .dynamic_values
            .entry(XUEYI)
            .or_default()
            .insert(key.into(), 4.);
        super::rejected_install(&mut s, |s| {
            s.install_lineup(std::slice::from_ref(&b), TeamBuild::default())
        });
        s.mechanics
            .dynamic_values
            .get_mut(&XUEYI)
            .unwrap()
            .remove(&key.into());
        s.install_lineup(&[b], TeamBuild::default()).unwrap();
        close(s.mechanics.dynamic_values[&XUEYI][&key.into()], 0.);
    }
}

#[test]
fn choosing_the_ultimate_in_one_fork_does_not_spend_the_other_coffin() {
    let mut b = build(121402);
    b.initial_energy = Some(120.);
    let s = scene(b, 1, true, traits(0, 1));
    let mut session = battle_core::engine::BattleSession::new(&s, 42).unwrap();
    super::next_decision(&mut session);
    let fork = session.fork().unwrap();
    let ult = super::play_steps(&s, session, &[(0, ActionKind::Ultimate, Some(UnitId(2)))]);
    let basic = super::play_steps(&s, fork, &[(0, ActionKind::Basic, Some(UnitId(2)))]);
    let count = |r| state(r, XUEYI).dynamic_values[&"xueyi.shackle_coffin_uses".into()];
    close(count(&ult), 1.);
    close(count(&basic), 0.);
    close(karma(&basic), 1.);
}
