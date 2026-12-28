//! 033 赛飞儿。固定攻击白值 10，量子抗性和防御为零，关闭幸运一击。
use super::{build_at, enemy_loss, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const BASE: u32 = 1406;
const S2: u32 = 140602;
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 100.), row), (unit(UnitId(1), 1.), Front)],
        n,
    );
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s
}
fn install(mut s: Scenario, b: CharacterBuild, coins: u32) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(
        &[b],
        TeamBuild {
            cipher_coins: coins,
            ..Default::default()
        },
    )
    .unwrap();
    s
}
fn build(id: u32) -> CharacterBuild {
    build_at(UnitId(0), id, Some(0.))
}
fn tally(r: &BattleResult) -> f64 {
    state(r, UnitId(0)).dynamic_values[&"cipher/record".into()]
}

#[test]
fn auto_uses_skill_at_four_points_and_prioritizes_the_patron() {
    for (points, left) in [(3, 4), (4, 3)] {
        let mut s = raw(Front, 3);
        s.waves[0][1].stats.max_hp = 120000.;
        s.ally_skill_points.initial = points;
        let s = install(s, build(BASE), 0);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, left);
        assert!(enemy_loss(&r, 1) > enemy_loss(&r, 0));
        assert!(enemy_loss(&r, 1) > enemy_loss(&r, 2));
    }
}
#[test]
fn manual_skill_moves_patron_before_blast_but_basic_does_not() {
    for id in [BASE, S2] {
        let mut s = raw(Front, 3);
        s.waves[0][0].stats.max_hp = 120000.;
        let s = install(s, build(id), 0);
        let a = play(&s, &[(0, Basic, Some(UnitId(3)))]);
        close(enemy_loss(&a, 1), 10.);
        close(tally(&a), 0.);
        close(state(&a, UnitId(0)).energy, 20.);
        let b = play(&s, &[(0, Skill, Some(UnitId(3)))]);
        close(enemy_loss(&b, 1), 26.);
        close(enemy_loss(&b, 0), 13.);
        close(enemy_loss(&b, 2), 13.);
        close(tally(&b), 26. * 0.12);
        close(state(&b, UnitId(0)).energy, 30.);
    }
}

#[test]
fn patron_uses_max_hp_and_discards_overflow_and_true_damage() {
    let mut s = raw(Front, 2);
    s.waves[0][1].stats.max_hp = 200000.;
    s.waves[0][1].initial_hp = 4.;
    let s = install(s, build(BASE), 0);
    let r = play(&s, &[(0, Basic, Some(UnitId(3)))]);
    close(state(&r, UnitId(3)).hp, 0.);
    close(tally(&r), 4. * 0.12);
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 400.;
    s.allies[1].actions = vec![action(
        "hit",
        vec![
            damage(100., Target::AllEnemies),
            Effect::TrueDamage {
                amount: battle_core::expression::Expression::Constant { value: 75. },
                target: Target::AllEnemies,
            },
        ],
    )];
    let r = simulate(&install(s, build(BASE), 0), 42).unwrap();
    close(enemy_loss(&r, 0), 175.);
    close(tally(&r), 12.);
}

#[test]
fn back_skill_hits_everyone_and_weights_the_patron_separately() {
    for (stars, speed, rate) in [(1, 160., 0.20), (2, 200., 0.24), (3, 240., 0.32)] {
        let mut s = raw(Back, 3);
        s.waves[0][2].stats.max_hp = 200000.;
        let mut b = build(S2);
        b.stars = stars;
        let r = simulate(&install(s, b, 0), 42).unwrap();
        close(state(&r, UnitId(0)).speed, speed);
        close(state(&r, UnitId(0)).energy, 30.);
        let hit = enemy_loss(&r, 0);
        assert!(hit > 0.);
        close(enemy_loss(&r, 1), hit);
        close(enemy_loss(&r, 2), hit);
        close(tally(&r), hit * rate * 2.);
    }
}

#[test]
fn both_rows_and_all_ranks_replay_with_the_same_seed() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.technique = true;
            b.traces = Traces {
                b1: true,
                b2: true,
                b3: true,
            };
            let mut s = raw(row, 3);
            s.max_actions = 10;
            s.max_av = 1500.;
            s.allies[1].stats.speed = 120.;
            s.allies[1].actions = vec![action("hit", vec![damage(100., Target::AllEnemies)])];
            let s = install(s, b, 0);
            let r = simulate(&s, 42).unwrap();
            let again = simulate(&s, 42).unwrap();
            assert_eq!(r.actions, 10);
            assert!(enemy_loss(&r, 0) > 0.);
            close(tally(&r), tally(&again));
            for id in [UnitId(0), UnitId(1), UnitId(2), UnitId(3), UnitId(4)] {
                close(state(&r, id).hp, state(&again, id).hp);
                close(state(&r, id).energy, state(&again, id).energy);
            }
        }
    }
}

#[test]
fn speed_thresholds_scale_record_without_requiring_a_critical_hit() {
    for (speed, scale) in [(139., 1.), (140., 1.5), (169., 1.5), (170., 2.)] {
        let mut s = raw(Front, 2);
        s.allies[0].stats.speed = speed;
        s.mechanics.base_speed.insert(UnitId(0), speed);
        s.waves[0][0].stats.max_hp = 120000.;
        s.allies[1].stats.speed = 500.;
        s.allies[1].actions = vec![action("hit", vec![damage(100., Target::AllEnemies)])];
        let mut b = build(BASE);
        b.traces.b1 = true;
        b.traces.b2 = true;
        let r = simulate(&install(s, b, 0), 42).unwrap();
        close(tally(&r), 20. * scale);
    }
}

#[test]
fn ten_coin_threshold_changes_new_records_and_kills_do_not_reprice_old_damage() {
    for (stars, rate, step) in [(1, 0.2, 0.005), (2, 0.24, 0.006), (3, 0.32, 0.008)] {
        for coins in [9, 10, 19, 20] {
            let mut b = build(S2);
            b.stars = stars;
            let s = install(raw(Back, 1), b, coins);
            let r = simulate(&s, 42).unwrap();
            close(
                tally(&r),
                enemy_loss(&r, 0) * (rate + f64::from(coins / 10) * step),
            );
        }
    }
    let mut s = raw(Back, 1);
    s.waves[0][0].initial_hp = 10.;
    let r = simulate(&install(s, build(S2), 9), 42).unwrap();
    close(tally(&r), 2.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"cipher/coins".into()],
        10.,
    );
}

#[test]
fn ultimate_splits_the_old_record_between_live_blast_targets_only() {
    for (target, n) in [(0, 2), (1, 3)] {
        let s = install(raw(Front, 4), build_at(UnitId(0), BASE, Some(130.)), 0);
        let cast = |mut s: Scenario, value| {
            s.mechanics
                .dynamic_values
                .get_mut(&UnitId(0))
                .unwrap()
                .insert("cipher/record".into(), value);
            play(
                &s,
                &[(
                    0,
                    Ultimate,
                    Some(if target == 0 { UnitId(2) } else { UnitId(3) }),
                )],
            )
        };
        let a = cast(s.clone(), 0.);
        let b = cast(s, 120.);
        for i in 0..4 {
            let share = if i < n { 90. / n as f64 } else { 0. };
            close(
                enemy_loss(&b, i) - enemy_loss(&a, i),
                share + if i == target { 30. } else { 0. },
            );
        }
        close(tally(&b), 0.);
        close(state(&b, UnitId(0)).energy, 5.);
    }
}

#[test]
fn jade_and_cipher_share_attacks_but_keep_separate_state_in_either_build_order() {
    for (cipher, jade) in [(Back, Front), (Front, Back)] {
        let mut s = quantum_scene(
            vec![
                (unit(UnitId(0), 110.), cipher),
                (unit(UnitId(1), 100.), jade),
            ],
            3,
        );
        for u in &s.allies {
            s.mechanics.base_attack.insert(u.id, u.stats.attack);
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
        }
        s.max_actions = 12;
        s.max_av = 1000.;
        s.ally_skill_points.initial = 3;
        let mut reverse = s.clone();
        let mut builds = [build(S2), build_at(UnitId(1), 131402, Some(0.))];
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        builds.reverse();
        reverse
            .install_lineup(&builds, TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        let other = simulate(&reverse, 42).unwrap();
        assert_eq!(r.actions, 12);
        assert!(!state(&r, UnitId(1))
            .dynamic_values
            .contains_key(&"cipher/record".into()));
        assert!(!state(&r, UnitId(0))
            .dynamic_values
            .contains_key(&"jade.charge".into()));
        for id in [UnitId(1), UnitId(0), UnitId(2), UnitId(3), UnitId(4)] {
            close(state(&r, id).hp, state(&other, id).hp);
            assert_eq!(
                state(&r, id).dynamic_values,
                state(&other, id).dynamic_values
            );
        }
        #[cfg(feature = "diagnostics")]
        {
            let saved: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            assert_eq!(
                serde_json::to_value(&r).unwrap(),
                serde_json::to_value(simulate(&saved, 42).unwrap()).unwrap()
            );
        }
    }
}

#[test]
fn back_follow_up_is_once_per_owner_turn_and_records_its_own_damage() {
    let mut s = raw(Back, 2);
    s.waves[0][0].stats.max_hp = 150000.;
    s.allies[1].stats.speed = 1000.;
    s.allies[1].actions = vec![action(
        "double",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(60., Target::AllEnemies),
                damage(40., Target::AllEnemies),
            ],
        }],
    )];
    s.max_actions = 4;
    let r = simulate(&install(s, build(S2), 0), 42).unwrap();
    close(state(&r, UnitId(0)).energy, 10.);
    let hit = enemy_loss(&r, 0);
    close(hit, enemy_loss(&r, 1));
    close(tally(&r), hit * 0.3);
    assert!(hit > 3. * 130.);
}

#[test]
fn killing_the_blast_center_excludes_it_from_the_remaining_true_damage() {
    let mut s = raw(Front, 3);
    s.waves[0][1].initial_hp = 13.;
    let mut s = install(s, build_at(UnitId(0), BASE, Some(130.)), 0);
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("cipher/record".into(), 120.);
    let r = play(&s, &[(0, Ultimate, Some(UnitId(3)))]);
    close(state(&r, UnitId(3)).hp, 0.);
    for i in [0, 2] {
        // 主目标在单体真伤中退场。两名幸存者中一人接任老主顾，其后续量子伤害也入账。
        close(
            enemy_loss(&r, i),
            4. + (120. + (12. + 4.) * 0.12) * 0.75 / 2.,
        );
    }
}

#[test]
fn only_e6_refunds_a_fifth_of_the_preexisting_record() {
    for rank in [5, 6] {
        let cast = |prior| {
            let mut b = build_at(UnitId(0), BASE, Some(130.));
            b.eidolons = rank;
            let mut s = install(raw(Front, 1), b, 0);
            s.mechanics
                .dynamic_values
                .get_mut(&UnitId(0))
                .unwrap()
                .insert("cipher/record".into(), prior);
            play(&s, &[(0, Ultimate, Some(UnitId(2)))])
        };
        let empty = cast(0.);
        let full = cast(300.);
        close(
            tally(&full) - tally(&empty),
            if rank == 6 { 60. } else { 0. },
        );
        close(enemy_loss(&full, 0) - enemy_loss(&empty, 0), 300.);
    }
}

#[test]
fn chimera_bonus_counts_toward_the_rate_but_never_the_saved_balance() {
    for temporary in [10, 20, 40] {
        let mut s = raw(Back, 1);
        let t = TeamBuild {
            cipher_coins: 9,
            cipher_bonus_coins: temporary,
            ..Default::default()
        };
        s.install_lineup_with_fixed_allies(&[build(S2)], t).unwrap();
        let r = simulate(&s, 42).unwrap();
        close(
            tally(&r),
            enemy_loss(&r, 0) * (0.2 + 0.005 * f64::from(temporary / 10)),
        );
        close(
            state(&r, UnitId(0)).dynamic_values[&"cipher/coins".into()],
            9.,
        );
    }
}

#[test]
fn equal_max_hp_uses_seeded_ties_without_leaking_selection_state() {
    let mut s = raw(Front, 3);
    s.waves[0][1].stats.max_hp = 110000.;
    s.waves[0][2].stats.max_hp = 110000.;
    s.allies[1].stats.speed = 300.;
    let s = install(s, build(BASE), 0);
    let marked = |seed| {
        let r = simulate(&s, seed).unwrap();
        assert!(!state(&r, UnitId(0))
            .dynamic_values
            .contains_key(&"cipher/max_hp".into()));
        let ids = [UnitId(2), UnitId(3), UnitId(4)]
            .into_iter()
            .filter(|&id| {
                state(&r, id)
                    .modifiers
                    .iter()
                    .any(|m| m.id == "cipher/patron")
            })
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 1);
        ids[0]
    };
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..24 {
        let target = marked(seed);
        assert_eq!(target, marked(seed));
        seen.insert(target);
    }
    assert_eq!(seen, [UnitId(3), UnitId(4)].into());
}

#[test]
fn pending_follow_up_waits_for_the_next_wave_after_a_lethal_attack() {
    let mut s = raw(Front, 2);
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 5.;
    s.allies[1].stats.speed = 400.;
    s.allies[1].actions = vec![action("kill", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = simulate(&install(s, build(BASE), 0), 42).unwrap();
    close(state(&r, UnitId(0)).energy, 5.);
    close(enemy_loss(&r, 1), 15.);
    close(tally(&r), (5. + 15.) * 0.12);
}

#[test]
fn patron_is_unique_after_a_simultaneous_phase_change_and_kill() {
    let mut s = raw(Front, 3);
    s.waves[0][0].stats.max_hp = 120000.;
    s.waves[0][1].initial_hp = 1.;
    super::phase_first_enemy(&mut s, 1., false);
    s.allies[1].stats.speed = 500.;
    s.allies[1].actions = vec![action("sweep", vec![damage(5., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = simulate(&install(s, build(BASE), 0), 42).unwrap();
    assert_eq!(state(&r, UnitId(2)).phase, 2);
    assert_eq!(
        [UnitId(2), UnitId(4)]
            .into_iter()
            .filter(|&id| state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id == "cipher/patron"))
            .count(),
        1
    );
}

#[test]
fn revoke_aura_during_an_attack_includes_zero_hp_pending_boss_only_for_removal() {
    let mut s = raw(Front, 2);
    super::phase_first_enemy(&mut s, 1., false);
    s.max_actions = 2;
    let mut mark = damage_mark(&mut s, "old", 0.);
    let mut later = damage_mark(&mut s, "new", 0.);
    for m in [&mut mark, &mut later] {
        if let Effect::AddModifier { target, .. } = m {
            *target = Target::EnemyAuraRecipients;
        }
    }
    s.allies[0].actions = vec![action(
        "sweep",
        vec![
            mark,
            damage(2., Target::AllEnemies),
            Effect::RemoveModifier {
                id: "old".into(),
                target: Target::EnemyAuraRecipients,
                from_any_source: true,
            },
            later,
        ],
    )];
    s.allies[0].stats.speed = 100.;
    s.allies[1].stats.speed = 90.;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, UnitId(2)).phase, 2);
    for (id, expected) in [(UnitId(2), false), (UnitId(3), true)] {
        let has = |key| state(&r, id).modifiers.iter().any(|m| m.id == key);
        assert!(!has("old"));
        assert_eq!(has("new"), expected);
    }
}

#[test]
fn second_eidolon_applies_vulnerability_before_the_basic_hit_only_to_the_selected_target() {
    for id in [BASE, S2] {
        for (rank, expected) in [(1, 10.), (2, 13.)] {
            let mut s = raw(Front, 3);
            s.waves[0][0].stats.max_hp = 120000.;
            let mut b = build(id);
            b.eidolons = rank;
            let r = play(&install(s, b, 0), &[(0, Basic, Some(UnitId(3)))]);
            close(enemy_loss(&r, 1), expected);
            close(tally(&r), 0.);
            for unit in [UnitId(2), UnitId(3), UnitId(4)] {
                assert_eq!(
                    state(&r, unit)
                        .modifiers
                        .iter()
                        .any(|m| m.id == "cipher/vulnerability"),
                    rank == 2 && unit == UnitId(3)
                );
            }
        }
    }
}

#[test]
fn first_eidolon_boosts_all_four_hits_of_the_triggering_follow_up() {
    for id in [BASE, S2] {
        for (rank, follow_up) in [(0, 15.), (1, 27.)] {
            let mut s = raw(Front, 3);
            s.max_actions = 2;
            s.waves[0][0].stats.max_hp = 150000.;
            s.allies[1].stats.speed = 120.;
            s.allies[1].actions = vec![action("hit", vec![damage(100., Target::AllEnemies)])];
            let mut b = build(id);
            b.eidolons = rank;
            let r = simulate(&install(s, b, 0), 42).unwrap();
            close(enemy_loss(&r, 0) - 100., follow_up);
            close(enemy_loss(&r, 1), 100.);
            let owner = state(&r, UnitId(0));
            let buff = owner
                .modifiers
                .iter()
                .find(|m| m.id == "cipher/follow_attack");
            assert_eq!(buff.is_some(), rank == 1);
            if let Some(m) = buff {
                assert_eq!(m.remaining_ticks, Some(2));
                assert_eq!(m.stacks, 1);
            }
        }
    }
}
