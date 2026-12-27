use super::{elation_build, elation_scene, elation_team, play};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

fn base(b: CharacterBuild, speed: f64) -> Scenario {
    let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], 3, true);
    s.install_lineup(&[b], elation_team(speed)).unwrap();
    s
}
#[test]
fn automatic_field_yields_to_reserve_and_basic_targets_the_middle() {
    let mut s = elation_scene(
        vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
        3,
        true,
    );
    s.install_lineup_with_fixed_allies(&[elation_build(UnitId(0), 1502)], elation_team(1.))
        .unwrap();
    assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], 25);
    s.ally_skill_points.initial = 1;
    assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 0);
    s.mechanics
        .auto_profiles
        .entry(UnitId(1))
        .or_default()
        .tags
        .insert(AutoTag::AlwaysNeedsPoint);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 2);
    for id in 2..=4 {
        assert!(state(&r, UnitId(id)).hp < 100000.);
    }
}
#[test]
fn blast_uses_selected_center_and_awards_thirty_energy() {
    let s = base(elation_build(UnitId(0), 1502), 1.);
    let r = play(&s, &[(0, Basic, Some(UnitId(1)))]);
    close(state(&r, UnitId(0)).energy, 30.);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, UnitId(3)).hp, 100000.);
    let mut hits = [
        100000. - state(&r, UnitId(1)).hp - 9.,
        100000. - state(&r, UnitId(2)).hp - 3.,
    ];
    hits.sort_by(f64::total_cmp);
    close(hits[0], 0.);
    close(hits[1], 20. * (1. + 100. / 260.));
}
#[test]
fn field_costs_one_point_and_technique_opens_it_for_free() {
    let mut b = elation_build(UnitId(0), 1502);
    let r = play(&base(b.clone(), 1.), &[(0, Skill, None)]);
    assert_eq!(r.ally_skill_points, 2);
    close(state(&r, UnitId(0)).energy, 30.);
    b.technique = true;
    let mut opener = base(b, 1.);
    opener.max_actions = 2;
    let r = play(&opener, &[(0, Basic, Some(UnitId(2)))]);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, UnitId(0)).energy, 60.);
}
#[test]
fn extra_moment_precedes_regular_axis_and_restores_points() {
    let mut b = elation_build(UnitId(0), 1502);
    b.initial_energy = Some(180.);
    b.traces.b2 = true;
    let mut s = base(b, 200.);
    s.max_actions = 3;
    let r = play(&s, &[(0, Ultimate, None)]);
    close(r.elapsed_av, 50.);
    assert_eq!(r.ally_skill_points, 5);
    close(state(&r, UnitId(0)).energy, 15.);
    #[cfg(feature = "diagnostics")]
    {
        let turns: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "aha_moment_start")
            .map(|e| (e.av, e.amount))
            .collect();
        assert_eq!(turns, [(0., Some(20.)), (50., Some(7.))]);
    }
}
#[test]
fn back_row_keeps_the_team_axis_and_shares_one_performance_per_member() {
    for stars in 1..=3 {
        for rank in 0..=6 {
            let mut s = elation_scene(
                vec![
                    (unit(UnitId(0), 110.), Back),
                    (unit(UnitId(1), 100.), Front),
                ],
                3,
                false,
            );
            let mut y = CharacterBuild::new(UnitId(0), 150202);
            let mut w = CharacterBuild::new(UnitId(1), 150602);
            for b in [&mut y, &mut w] {
                b.stars = stars;
                b.eidolons = rank;
            }
            s.install_lineup(&[w, y], elation_team(120.)).unwrap();
            let m = s.mechanics.aha_moment.as_ref().unwrap();
            assert_eq!(
                m.performers.iter().map(|p| p.owner).collect::<Vec<_>>(),
                [UnitId(0), UnitId(1)]
            );
            s.max_actions = 12;
            let r = simulate(&s, 42).unwrap();
            assert!(state(&r, UnitId(2)).hp < 100000.);
            close(
                state(&r, UnitId(2)).hp,
                state(&simulate(&s, 42).unwrap(), UnitId(2)).hp,
            );
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn fortune_deduplicates_targets_and_only_base_repeats_on_spend() {
    for (id, row) in [(1502, Front), (150202, Back)] {
        let mut s = elation_scene(
            vec![(unit(UnitId(0), 130.), Front), (unit(UnitId(1), 90.), row)],
            3,
            id == 1502,
        );
        s.install_lineup(
            &[elation_build(UnitId(0), 1513), elation_build(UnitId(1), id)],
            elation_team(1.),
        )
        .unwrap();
        s.max_actions = if row == Back { 2 } else { 1 };
        let r = play(&s, &[(0, Skill, None)]);
        let mut hits = r
            .events
            .iter()
            .filter(|e| e.kind == "damage" && e.action.as_deref() == Some("yao_guang/fortune"))
            .map(|e| match e.target.as_ref().unwrap() {
                EventId::Unit(id) => *id,
                other => panic!("unexpected fortune target {other:?}"),
            })
            .collect::<Vec<_>>();
        hits.sort_unstable();
        if row == Back {
            assert_eq!(hits, [UnitId(2), UnitId(3), UnitId(4)]);
        } else {
            assert_eq!(hits.len(), 2);
        }
    }
}

#[test]
fn second_eidolon_speed_applies_only_while_the_field_is_active() {
    let mut b = elation_build(UnitId(0), 1502);
    b.eidolons = 2;
    let mut s = base(b, 1.);
    let r = play(&s, &[(0, Skill, None)]);
    close(state(&r, UnitId(0)).speed, 112.);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Skill, None),
            (0, Basic, Some(UnitId(1))),
            (0, Basic, Some(UnitId(2))),
            (0, Basic, Some(UnitId(3))),
        ],
    );
    close(state(&r, UnitId(0)).speed, 100.);
}
#[test]
fn promoted_yao_refund_only_changes_with_the_second_aha_eidolon() {
    for variant in [151112, 151122, 151132] {
        for promoted in [false, true] {
            let run = |rank, reverse| {
                let (yao_id, aha_id) = if reverse {
                    (UnitId(1), UnitId(0))
                } else {
                    (UnitId(0), UnitId(1))
                };
                let mut party = vec![(unit(yao_id, 90.), Back), (unit(aha_id, 100.), Front)];
                if reverse {
                    party.reverse();
                }
                let mut s = elation_scene(party, 1, false);
                let mut aha = elation_build(aha_id, variant);
                aha.eidolons = rank;
                let mut yao = elation_build(yao_id, 150202);
                yao.initial_energy = Some(180.);
                s.install_lineup(&[yao, aha], elation_team(1.)).unwrap();
                if promoted {
                    let effect = war_buff(&mut s, AHA_MANIFOLD, &[]);
                    s.mechanics.triggers.push(Trigger::new(
                        aha_id,
                        BattleEvent::BattleStart,
                        vec![effect],
                    ));
                }
                s.max_actions = 1;
                let r = simulate(&s, 42).unwrap();
                state(&r, yao_id).energy
            };
            for (rank, extra) in [(1, 12.), (2, 30.)] {
                for reverse in [false, true] {
                    close(run(rank, reverse), 5. + if promoted { extra } else { 0. });
                }
            }
        }
    }
}

#[test]
fn mixed_finale_lineup_is_independent_of_build_order_and_uses_one_axis() {
    for star_first in [false, true] {
        let (yao_id, wolf_id, aha_id) = if star_first {
            (UnitId(1), UnitId(2), UnitId(0))
        } else {
            (UnitId(0), UnitId(1), UnitId(2))
        };
        let mut party = vec![
            (unit(yao_id, 90.), Back),
            (unit(wolf_id, 110.), Front),
            (unit(aha_id, 100.), Front),
        ];
        if star_first {
            party.rotate_right(1);
        }
        let mut s = elation_scene(party, 2, false);
        s.install_lineup(
            &[
                elation_build(aha_id, 151112),
                elation_build(wolf_id, 150602),
                elation_build(yao_id, 150202),
            ],
            elation_team(180.),
        )
        .unwrap();
        assert_eq!(s.mechanics.aha_moment.as_ref().unwrap().performers.len(), 2);
        s.max_actions = 9;
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, UnitId(3)).hp < 100000.);
    }
}

#[test]
fn field_shares_the_owners_speed_conversion_once_including_to_herself() {
    for (speed, elation) in [(119., 0.), (120., 0.30), (150., 0.60), (350., 2.30)] {
        for field in [false, true] {
            let mut s = elation_scene(vec![(unit(UnitId(0), speed), Front)], 1, true);
            let mut b = elation_build(UnitId(0), 1502);
            b.traces.b1 = true;
            b.technique = field;
            s.install_lineup(&[b], elation_team(1.)).unwrap();
            s.max_actions = if field { 2 } else { 1 };
            let r = play(&s, &[(0, Basic, Some(UnitId(1)))]);
            let shared = if field { 0.2 * elation } else { 0. };
            close(
                super::enemy_loss(&r, 0),
                9. + 20. * (1. + 100. / 260.) * (1. + elation + shared),
            );
        }
    }
}

#[test]
fn two_groups_reward_waveflair_twice_but_fortune_only_once() {
    for reverse in [false, true] {
        let (yao_id, wave_id) = if reverse {
            (UnitId(1), UnitId(0))
        } else {
            (UnitId(0), UnitId(1))
        };
        let mut party = vec![
            (unit(yao_id, 1.), Front),
            (unit(wave_id, 1.), Front),
            (unit(UnitId(2), 100.), Front),
        ];
        if reverse {
            party.swap(0, 1);
        }
        let mut s = elation_scene(party, 1, true);
        s.install_lineup(
            &[
                elation_build(wave_id, 1513),
                elation_build(yao_id, 1502),
                elation_build(UnitId(2), 1107),
            ],
            elation_team(1.),
        )
        .unwrap();
        let group = vec![
            damage(1., Target::AllEnemies),
            damage(1., Target::AllEnemies),
            Effect::AttackFinish,
        ];
        s.allies[2]
            .actions
            .iter_mut()
            .find(|a| a.kind == Basic)
            .unwrap()
            .effects = [group.clone(), group].concat();
        let r = play(&s, &[(2, Basic, None)]);
        close(
            state(&r, wave_id).dynamic_values[&"aventurine_sp/heat".into()],
            2.,
        );
        close(super::enemy_loss(&r, 0), 4. + 20. * (1. + 100. / 260.));
    }
}

#[test]
fn a_paid_attack_reselects_after_the_first_fortune_kills_a_target() {
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 130.), Front),
            (unit(UnitId(1), 90.), Front),
        ],
        2,
        true,
    );
    s.install_lineup(
        &[
            elation_build(UnitId(0), 1513),
            elation_build(UnitId(1), 1502),
        ],
        elation_team(1.),
    )
    .unwrap();
    let paid = s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap();
    assert_eq!(paid.sp_cost, 1);
    paid.effects = vec![damage(1., Target::AllEnemies)];
    for foe in &mut s.waves[0] {
        foe.initial_hp = 20.;
    }
    let r = play(&s, &[(0, Skill, None)]);
    assert!(!state(&r, UnitId(2)).alive && !state(&r, UnitId(3)).alive);
}

#[test]
fn backline_moment_refunds_energy_once_per_axis_not_per_performer() {
    for stars in 1..=3 {
        let mut b = elation_build(UnitId(0), 150202);
        b.stars = stars;
        let mut s = elation_scene(
            vec![(unit(UnitId(0), 50.), Back), (unit(UnitId(1), 50.), Front)],
            1,
            false,
        );
        s.install_lineup(&[b, elation_build(UnitId(1), 151302)], elation_team(200.))
            .unwrap();
        for (actions, energy) in [(1, 30.), (2, 55.)] {
            s.max_actions = actions;
            let r = simulate(&s, 42).unwrap();
            close(state(&r, UnitId(0)).energy, energy);
        }
    }
}

#[test]
fn waveflair_and_field_share_only_the_pre_share_bonus_in_either_order() {
    for reverse in [false, true] {
        let (yao_id, wave_id) = if reverse {
            (UnitId(1), UnitId(0))
        } else {
            (UnitId(0), UnitId(1))
        };
        let mut party = vec![(unit(yao_id, 150.), Front), (unit(wave_id, 200.), Front)];
        if reverse {
            party.reverse();
        }
        let mut s = elation_scene(party, 1, true);
        let mut y = elation_build(yao_id, 1502);
        y.traces.b1 = true;
        y.technique = true;
        let mut w = elation_build(wave_id, 1513);
        w.traces.b2 = true;
        s.install_lineup(&[w, y], elation_team(1.)).unwrap();
        s.max_actions = 2;
        let r = play(&s, &[(usize::from(!reverse), Basic, Some(UnitId(2)))]);
        // 爻光分享前为 0.6 + 0.2，砂金本人为 0.8 + 0.2。附伤取分享后较高的一方。
        close(
            super::enemy_loss(&r, 0),
            10. + 20. * (1. + 100. / 260.) * (1. + 1. + 0.8 * 0.2),
        );
    }
}

#[test]
fn losing_the_field_owner_removes_the_teams_speed_bonus_and_fortune() {
    let mut s = elation_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), Front)],
        1,
        true,
    );
    let mut b = elation_build(UnitId(0), 1502);
    b.eidolons = 2;
    b.technique = true;
    s.allies[0].initial_hp = 1.;
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 150.;
    foe.actions = vec![action("strike", vec![damage(10., Target::EnemyLowestHp)])];
    s.install_lineup(&[b, elation_build(UnitId(1), 1513)], elation_team(1.))
        .unwrap();
    s.max_actions = 3;
    let r = play(&s, &[(1, Basic, Some(UnitId(2)))]);
    assert!(!state(&r, UnitId(0)).alive);
    close(state(&r, UnitId(1)).speed, 100.);
    close(super::enemy_loss(&r, 0), 10.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn extra_moment_and_team_multipliers_separate_direct_and_additional_damage() {
    let damage = |rank| {
        let mut b = elation_build(UnitId(0), 1502);
        b.eidolons = rank;
        b.initial_energy = Some(180.);
        let mut s = base(b, 200.);
        s.max_actions = 3;
        let r = play(&s, &[(0, Ultimate, None)]);
        let mut amounts = [[0.; 2]; 2];
        let mut moment = 0;
        for e in &r.events {
            if e.kind == "aha_moment_start" {
                moment += 1;
            }
            if e.kind == "damage" {
                let which = match e.action.as_deref() {
                    Some("yao_guang/elation") => 0,
                    Some("yao_guang/fortune") => 1,
                    _ => continue,
                };
                amounts[moment - 1][which] += e.amount.unwrap();
            }
        }
        assert_eq!(moment, 2);
        assert!(amounts.iter().flatten().all(|&v| v > 0.));
        amounts
    };
    let before = damage(3);
    let after = damage(4);
    close(after[0][0], 1.5 * before[0][0]);
    close(after[0][1], before[0][1]);
    close(after[1][0], before[1][0]);
    close(after[1][1], before[1][1]);
    let fifth = damage(5);
    let sixth = damage(6);
    for i in 0..2 {
        // 六魂令欢愉技自身倍率翻倍，所有欢愉伤害再提高 25%。
        close(sixth[i][0], 2.5 * fifth[i][0]);
        close(sixth[i][1], 1.25 * fifth[i][1]);
    }
}

#[test]
fn first_eidolon_ignores_defense_only_for_elation_damage() {
    for (rank, divisor) in [(0, 2.), (1, 1.8)] {
        let mut y = elation_build(UnitId(0), 1502);
        y.eidolons = rank;
        let mut s = base(y, 1.);
        // 等级 1 的防御常数与目标防御均为 210。普攻伤害始终减半。
        for foe in &mut s.waves[0] {
            foe.stats.defense = 210.;
        }
        let r = play(&s, &[(0, Basic, Some(UnitId(1)))]);
        let total = super::enemy_loss(&r, 0) + super::enemy_loss(&r, 1);
        let fortune = 20. * (1. + 100. / 260.);
        close(total, 6. + fortune / divisor);
    }
}

#[test]
fn missing_field_definition_fails_during_binding() {
    use battle_core::engine::BattleSession;
    let mut s = base(elation_build(UnitId(0), 1502), 1.);
    s.mechanics.modifier_definitions.remove("yao_guang/field");
    assert!(
        matches!(BattleSession::new(&s,42), Err(e) if e.contains("missing performer field") && e.contains("yao_guang/field"))
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_snapshot_cannot_move_the_field_to_another_performer() {
    use battle_core::engine::BattleSession;
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 100.), Front),
            (unit(UnitId(1), 120.), Front),
        ],
        1,
        true,
    );
    s.install_lineup(
        &[
            elation_build(UnitId(0), 1502),
            elation_build(UnitId(1), 1513),
        ],
        elation_team(1.),
    )
    .unwrap();
    let mut json = serde_json::to_value(&s).unwrap();
    json["mechanics"]["characters"]["yao_guang"]["owner"] =
        serde_json::to_value(UnitId(1)).unwrap();
    let other: Scenario = serde_json::from_value(json).unwrap();
    assert!(
        matches!(BattleSession::new(&other,42), Err(e) if e.contains("does not own and perform") && e.contains("yao_guang/elation"))
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn performer_rules_round_trip_in_both_forms() {
    for (variant, row, ids) in [
        (false, Front, [1502, 1513, 1506]),
        (true, Back, [150202, 151302, 150602]),
    ] {
        let mut scene = elation_scene(
            vec![
                (unit(UnitId(0), 100.), row),
                (unit(UnitId(1), 120.), Front),
                (unit(UnitId(2), 110.), Front),
            ],
            1,
            !variant,
        );
        let party = [
            elation_build(UnitId(0), ids[0]),
            elation_build(UnitId(1), ids[1]),
            elation_build(UnitId(2), ids[2]),
        ];
        scene.install_lineup(&party, elation_team(1.)).unwrap();
        let bytes = serde_json::to_vec(&scene).unwrap();
        let decoded: Scenario = serde_json::from_slice(&bytes).unwrap();
        let file = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
        let expected = serde_json::to_value(&scene.mechanics.characters).unwrap();
        for input in [&decoded, &file.battle] {
            let rules = serde_json::to_value(&input.mechanics.characters).unwrap();
            assert_eq!(rules, expected);
        }
    }
}

#[test]
fn immediate_revival_restores_the_field_speed_before_the_next_axis_step() {
    let mut s = elation_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), Front)],
        1,
        true,
    );
    let mut b = elation_build(UnitId(0), 1502);
    b.eidolons = 2;
    b.technique = true;
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.waves[0][0].stats.speed = 150.;
    s.install_lineup(&[b, elation_build(UnitId(1), 1513)], elation_team(1.))
        .unwrap();
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(0).into(),
        event: BattleEvent::TurnEnd,
        subject: Some(UnitId(2).into()),
        action: None,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 1. },
            minimum_hp: 0.,
            target: Target::SelfUnit,
        }],
    });
    s.max_actions = 3;
    s.max_av = 90.;
    let r = simulate(&s, 42).unwrap();
    let yao = state(&r, UnitId(0));
    assert_eq!(yao.revivals_left, 0);
    assert!(yao.alive);
    close(state(&r, UnitId(1)).speed, 112.);
    // 敌方在 66.67 AV 行动。复活保留已走距离，下一位队员应在 89.29 AV 出手。
    assert_eq!(r.actions, 3);
    close(r.elapsed_av, 10000. / 112.);
}

#[test]
fn mixed_elation_replay_keeps_score_and_moment_order_across_install_orders() {
    for stars in 1..=3 {
        let mut s = elation_scene(
            vec![
                (unit(UnitId(0), 110.), Back),
                (unit(UnitId(1), 100.), Front),
            ],
            3,
            false,
        );
        let mut builds = [
            elation_build(UnitId(0), 150202),
            elation_build(UnitId(1), 150602),
        ];
        for b in &mut builds {
            b.stars = stars;
            b.eidolons = 6;
        }
        s.max_actions = 18;
        let mut reversed = s.clone();
        s.install_lineup(&builds, elation_team(120.)).unwrap();
        builds.reverse();
        reversed
            .install_lineup(&builds, elation_team(120.))
            .unwrap();
        let a = simulate(&s, 53).unwrap();
        let b = simulate(&reversed, 53).unwrap();
        assert!(state(&a, UnitId(1))
            .dynamic_values
            .contains_key(&"silver_wolf_999/score".into()));
        assert!(!state(&a, UnitId(0))
            .dynamic_values
            .contains_key(&"silver_wolf_999/score".into()));
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}

#[test]
fn early_center_kill_preserves_the_other_three_splash_segments() {
    let mut s = base(elation_build(UnitId(0), 1502), 1.);
    s.waves[0][1].initial_hp = 1.;
    let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
    assert!(!state(&r, UnitId(2)).alive);
    let mut lost = [
        100000. - state(&r, UnitId(1)).hp,
        100000. - state(&r, UnitId(3)).hp,
    ];
    lost.sort_by(f64::total_cmp);
    close(lost[0], 3.);
    close(lost[1], 3. + 20. * (1. + 100. / 260.));
}
