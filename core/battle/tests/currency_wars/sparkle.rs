//! 强化花火。按实付战技点计算幻相，区分终结技溢出和回合结束补点。
use super::{build_at, elation_scene, enemy_loss, play};
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const SPARKLE: UnitId = UnitId(0);

fn stage(base: bool) -> Scenario {
    let mut s = elation_scene(
        vec![
            (unit(SPARKLE, 100.), Front),
            (unit(UnitId(1), 80.), Front),
            (unit(UnitId(2), 90.), Front),
        ],
        2,
        base,
    );
    s.allies[1].stats.crit_rate = 1.;
    s.allies[1].actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            hits: 1,
            can_crit: true,
            target: Target::AllEnemies,
        }],
    )];
    s
}

fn install(s: &mut Scenario, b: CharacterBuild) {
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
}

#[test]
fn paid_skill_advances_only_the_other_target_and_buffs_their_critical_hit() {
    for id in [1306, 130602] {
        let mut s = stage(id == 1306);
        install(&mut s, build_at(SPARKLE, id, Some(0.)));
        s.max_actions = 2;
        let r = play(&s, &[(0, Skill, Some(UnitId(1))), (1, Basic, None)]);
        close(r.elapsed_av, 100.);
        close(state(&r, SPARKLE).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
        for i in 0..2 {
            close(enemy_loss(&r, i), 269. * 1.04);
        }
        s.allies[1].stats.speed = 1.;
        s.allies[2].stats.speed = 1.;
        let r = play(
            &s,
            &[(0, Skill, Some(SPARKLE)), (0, Basic, Some(UnitId(3)))],
        );
        close(r.elapsed_av, 200.);
        close(state(&r, SPARKLE).energy, 50.);
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn single_payment_counts_each_point_before_the_first_hit_and_caps_at_three() {
    for cost in [0, 1, 2, 3, 5] {
        let mut s = stage(true);
        s.ally_skill_points.initial = 5;
        s.allies[1].stats.speed = 110.;
        s.allies[1].actions[0].sp_cost = cost;
        install(&mut s, build_at(SPARKLE, 1306, Some(0.)));
        let r = simulate(&s, 42).unwrap();
        close(
            enemy_loss(&r, 0),
            200. * (1. + 0.04 * f64::from(cost.min(3))),
        );
        assert_eq!(r.ally_skill_points, 5 - cost);
    }
}

#[test]
fn technique_and_basic_restore_resources_without_counting_as_spending() {
    let mut s = stage(true);
    let mut b = build_at(SPARKLE, 1306, Some(0.));
    b.technique = true;
    install(&mut s, b);
    let r = play(&s, &[(0, Basic, Some(UnitId(4)))]);
    close(state(&r, SPARKLE).energy, 40.);
    assert_eq!(r.ally_skill_points, 7);
    close(enemy_loss(&r, 0), 0.);
    close(enemy_loss(&r, 1), 10.);
}

#[test]
fn terminal_overflow_refills_after_the_turn_and_only_up_to_the_recorded_amount() {
    for (initial, expected) in [(0, 2), (2, 4), (5, 7)] {
        let mut s = stage(true);
        s.ally_skill_points.initial = initial;
        s.allies[1].stats.speed = 110.;
        s.allies[1].actions[0].sp_cost = 4;
        install(&mut s, build_at(SPARKLE, 1306, Some(110.)));
        s.max_actions = 20;
        s.max_av = 95.;
        let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
        close(state(&r, SPARKLE).energy, 5.);
        close(enemy_loss(&r, 0), 260.);
        assert_eq!(r.ally_skill_points, expected);
    }
}

#[test]
fn capacity_overflow_rolls_back_and_a_retry_does_not_apply_the_bonus_twice() {
    let mut s = stage(false);
    s.ally_skill_points.maximum = 253;
    let mut b = build_at(SPARKLE, 130602, Some(0.));
    b.eidolons = 4;
    super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(&[b.clone()], TeamBuild::default())
    });
    s.ally_skill_points.maximum = 5;
    install(&mut s, b);
    assert_eq!(s.ally_skill_points.maximum, 8);
}

#[test]
fn s2_riddle_uses_star_and_height_even_without_a_moment() {
    for stars in 1..=4 {
        for height in [0, 2] {
            let mut s = stage(false);
            s.allies[1].stats.speed = 110.;
            let mut b = build_at(SPARKLE, 130602, Some(110.));
            b.stars = stars;
            b.extra_height = height;
            install(&mut s, b);
            s.max_actions = 2;
            let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
            close(
                enemy_loss(&r, 0),
                200. * (1. + 0.06 * (f64::from(stars) + f64::from(height))),
            );
        }
    }
}

#[test]
fn sparkle_with_aha_grants_punchlines_on_cast_only() {
    for stars in 1..=4 {
        let mut s = super::elation_scene(
            vec![(unit(SPARKLE, 100.), Front), (unit(UnitId(1), 1.), Front)],
            1,
            false,
        );
        let mut b = build_at(SPARKLE, 130602, Some(110.));
        b.stars = stars;
        s.install_lineup(
            &[b, build_at(UnitId(1), 151112, Some(0.))],
            super::elation_team(1.),
        )
        .unwrap();
        let r = play(&s, &[(0, Ultimate, None)]);
        assert_eq!(r.ally_skill_points, 7);
        #[cfg(feature = "diagnostics")]
        close(
            r.events
                .iter()
                .rev()
                .find(|e| e.kind == "punchlines")
                .unwrap()
                .amount
                .unwrap(),
            1. + 10. * f64::from(stars), // 阿哈入场已有一点。
        );
    }
}

#[test]
fn rank_and_skill_decisions_are_independent_across_forks() {
    for rank in 0..=6 {
        let mut s = stage(true);
        let mut b = build_at(SPARKLE, 1306, Some(0.));
        b.eidolons = rank;
        install(&mut s, b);
        assert_eq!(s.ally_skill_points.maximum, if rank >= 4 { 8 } else { 7 });
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        let skill = d
            .legal
            .iter()
            .find(|o| s.allies[0].actions[o.action].kind == Skill)
            .unwrap()
            .clone();
        assert!(session.submit_targeted(d.id, skill, UnitId(3)).is_err());
        let fork = session.fork().unwrap();
        let a = super::play_steps(&s, session, &[(0, Skill, Some(UnitId(1)))]);
        let b = super::play_steps(&s, fork, &[(0, Basic, Some(UnitId(3)))]);
        assert_eq!((a.ally_skill_points, b.ally_skill_points), (2, 4));
        close(a.elapsed_av, 10000. / if rank > 0 { 115. } else { 100. });
        close(enemy_loss(&b, 0), if rank >= 3 { 11. } else { 10. });
    }
}

#[test]
fn three_paid_points_make_one_skill_free_even_at_zero_balance() {
    let mut s = stage(true);
    s.allies[1].stats.speed = 110.;
    s.allies[1].actions[0].sp_cost = 3;
    let mut b = build_at(SPARKLE, 1306, Some(0.));
    b.traces.b2 = true;
    install(&mut s, b);
    s.max_actions = 2;
    let r = play(&s, &[(1, Basic, None), (0, Skill, Some(UnitId(1)))]);
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, SPARKLE).energy, 30.);
}

#[test]
fn inactive_sparkle_grants_neither_capacity_nor_entry_points() {
    let mut s = stage(false);
    s.mechanics.currency_wars[0].row = Back;
    let mut b = build_at(SPARKLE, 130602, Some(0.));
    b.technique = true;
    b.eidolons = 6;
    install(&mut s, b);
    assert_eq!(s.ally_skill_points.maximum, 5);
    assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 3);
}

#[test]
fn two_ultimates_share_one_ten_point_reserve() {
    let mut s = stage(true);
    s.ally_skill_points.initial = 7;
    s.max_actions = 2;
    install(&mut s, build_at(SPARKLE, 1306, Some(110.)));
    s.mechanics.triggers.push(Trigger {
        owner: SPARKLE.into(),
        subject: Some(SPARKLE.into()),
        action: None,
        event: BattleEvent::ActionEnd,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::Energy {
            amount: 110.,
            target: Target::SelfUnit,
        }],
    });
    let r = play(&s, &[(0, Ultimate, None), (0, Ultimate, None)]);
    close(
        state(&r, SPARKLE).dynamic_values[&"sparkle.reserve".into()],
        10.,
    );
    assert_eq!(r.ally_skill_points, 7);
}

#[test]
fn sixth_rank_spreads_dream_in_either_cast_order() {
    for rank in [5, 6] {
        for ult_first in [true, false] {
            let mut s = stage(true);
            s.max_actions = 3;
            s.allies[1].stats.speed = 99.;
            s.allies[2].stats.speed = 1.;
            let mut b = build_at(SPARKLE, 1306, Some(if ult_first { 110. } else { 80. }));
            b.eidolons = rank;
            install(&mut s, b);
            let mut moves = [
                (0, Ultimate, None),
                (0, Skill, Some(UnitId(2))),
                (1, Basic, None),
            ];
            if !ult_first {
                moves.swap(0, 1);
            }
            let r = play(&s, &moves);
            let crit = if rank == 6 {
                2. + 0.264 + 0.486 + 0.30
            } else {
                2.
            };
            close(enemy_loss(&r, 0), 100. * crit * (1. + 0.044 + 0.0648));
        }
    }
}

#[test]
fn trace_energy_is_once_per_buffed_spend_and_basic_gets_ten_extra() {
    let mut s = stage(true);
    s.ally_skill_points.initial = 5;
    s.allies[1].actions[0].sp_cost = 3;
    let mut b = build_at(SPARKLE, 1306, Some(0.));
    b.traces.b1 = true;
    install(&mut s, b);
    close(
        state(&play(&s, &[(0, Basic, Some(UnitId(3)))]), SPARKLE).energy,
        30.,
    );
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(UnitId(1))), (1, Basic, None)]);
    close(state(&r, SPARKLE).energy, 31.);
}

#[test]
fn automatic_skill_uses_the_supplied_carry_score() {
    let mut s = stage(false);
    let mut team = TeamBuild::default();
    team.scores.insert(
        UnitId(1),
        AllyScore {
            damage_carry: 100.,
            ..Default::default()
        },
    );
    s.install_lineup_with_fixed_allies(&[build_at(SPARKLE, 130602, None)], team)
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, SPARKLE).energy, 85.);
    assert!(state(&r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id == "sparkle.dream"));
}

#[test]
fn phase_change_restores_both_auras_without_granting_extra_turns() {
    for clear in [true, false] {
        let mut s = stage(false);
        super::phase_first_enemy(&mut s, 1., clear);
        s.allies[1].stats.speed = 110.;
        s.allies[1].actions[0].sp_cost = 1;
        s.allies[2].stats.speed = 105.;
        s.allies[2].actions = vec![action("probe", vec![damage(100., Target::AllEnemies)])];
        install(&mut s, build_at(SPARKLE, 130602, Some(110.)));
        s.max_actions = 3;
        let r = play(
            &s,
            &[(0, Ultimate, None), (1, Basic, None), (2, Basic, None)],
        );
        close(enemy_loss(&r, 0), 116.);
        close(enemy_loss(&r, 1), 348.);
    }
}

#[test]
fn riddle_and_illusion_expire_on_separate_turns_of_sparkle() {
    let mut s = stage(false);
    s.allies[1].stats.speed = 1.;
    s.allies[2].stats.speed = 1.;
    install(&mut s, build_at(SPARKLE, 130602, Some(110.)));
    s.max_actions = 20;
    for turns in 1..=3 {
        s.max_av = 100. * f64::from(turns) + 1.;
        let mut commands = vec![(0, Ultimate, None), (0, Skill, Some(SPARKLE))];
        for _ in 1..turns {
            commands.push((0, Basic, Some(UnitId(3))));
        }
        let r = play(&s, &commands);
        let has = |unit, id: &str| state(&r, unit).modifiers.iter().any(|m| m.id == id);
        assert_eq!(has(SPARKLE, "sparkle.talent"), turns < 2);
        assert_eq!(has(UnitId(3), "sparkle.vulnerability"), turns < 2);
        assert_eq!(has(SPARKLE, "sparkle.riddle"), turns < 3);
        assert_eq!(has(UnitId(3), "sparkle.riddle.vulnerability"), turns < 3);
        assert!(has(UnitId(1), "sparkle.cipher"));
    }
}

#[test]
fn an_unbuffed_teammate_does_not_gain_cipher_exposure_from_others() {
    let mut s = stage(true);
    s.allies[1].stats.speed = 110.;
    s.allies[1].actions[0].sp_cost = 1;
    install(&mut s, build_at(SPARKLE, 1306, Some(110.)));
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
    close(enemy_loss(&r, 0), 220.);

    s.allies[1].actions[0].effects.insert(
        0,
        Effect::RemoveModifier {
            id: "sparkle.cipher".into(),
            target: Target::SelfUnit,
            from_any_source: true,
        },
    );
    let r = play(&s, &[(0, Ultimate, None), (1, Basic, None)]);
    assert!(state(&r, SPARKLE)
        .modifiers
        .iter()
        .any(|m| m.id == "sparkle.cipher"));
    close(enemy_loss(&r, 0), 208.);
}

#[test]
fn incapacitation_and_revival_preserve_full_skill_points_without_payment() {
    for rank in [0, 4] {
        let mut s = stage(true);
        s.allies[0].initial_hp = 10.;
        s.waves[0][0].stats.speed = 120.;
        s.waves[0][0].actions = vec![action("hit", vec![damage(200., Target::AllEnemies)])];
        s.ally_skill_points.initial = if rank == 0 { 7 } else { 8 };
        let mut b = build_at(SPARKLE, 1306, Some(0.));
        b.eidolons = rank;
        install(&mut s, b);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::SkillPointsSpent,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, SPARKLE).hp, 0.);
        close(state(&r, UnitId(1)).energy, 0.);
        // 实测花火无法战斗时，已有战技点不会减少。
        assert_eq!(r.ally_skill_points, s.ally_skill_points.initial);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 0.,
        });
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, SPARKLE).hp > 0.);
        assert_eq!(r.ally_skill_points, s.ally_skill_points.initial);
    }
}

#[test]
fn third_trace_affects_team_attack_but_only_the_buffed_character_gets_penetration() {
    let mut s = stage(true);
    let mut b = build_at(SPARKLE, 1306, Some(0.));
    b.traces.b3 = true;
    s.allies[1].stats.crit_rate = 0.;
    s.allies[1].actions[0].effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 1.,
        flat: 0.,
        hits: 1,
        can_crit: false,
        target: Target::AllEnemies,
    }];
    install(&mut s, b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(UnitId(1))), (1, Basic, None)]);
    close(enemy_loss(&r, 0), 14.5 * 1.10 * 1.04);
    s.allies[1].stats.speed = 110.;
    s.max_actions = 1;
    let r = simulate(&s, 42).unwrap();
    close(enemy_loss(&r, 0), 14.5);
}

#[test]
fn second_rank_reduces_defense_per_paid_point_through_three_stacks() {
    for cost in [1, 2, 3, 4] {
        let mut s = stage(true);
        s.allies[1].stats.speed = 120.;
        s.allies[1].actions[0].sp_cost = cost;
        s.ally_skill_points.initial = 4;
        s.waves[0][0].stats.defense = 210.;
        let mut b = build_at(SPARKLE, 1306, Some(0.));
        b.eidolons = 2;
        install(&mut s, b);
        let r = simulate(&s, 42).unwrap();
        let stacks = f64::from(cost.min(3));
        close(
            enemy_loss(&r, 0),
            200. * (1. + 0.04 * stacks) / (2. - 0.1 * stacks),
        );
    }
}

#[test]
fn a_paid_extra_turn_can_unlock_the_next_free_skill() {
    let mut s = stage(true);
    s.allies[1].actions[0].sp_cost = 3;
    let mut b = build_at(SPARKLE, 1306, Some(0.));
    b.traces.b2 = true;
    install(&mut s, b);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some("hit".into()),
            target: Target::SelfUnit,
        }],
    ));
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, SPARKLE).energy, 30.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn nested_turn_keeps_its_own_spending_separate_from_the_parent() {
    for (outer, inner, free) in [(3, 0, true), (2, 1, false), (0, 3, true), (2, 0, false)] {
        let mut s = stage(true);
        s.ally_skill_points.initial = 5;
        s.allies[1].stats.speed = 120.;
        s.allies[1].actions[0].sp_cost = outer;
        s.allies[2].actions[0].sp_cost = inner;
        let nested = s.allies[2].actions[0].id.clone();
        let mut b = build_at(SPARKLE, 1306, Some(0.));
        b.traces.b2 = true;
        install(&mut s, b);
        s.mechanics.uninterruptible_extra_turns.insert(UnitId(2));
        s.mechanics.triggers.push(Trigger {
            owner: UnitId(2).into(),
            subject: Some(UnitId(1).into()),
            action: None,
            event: BattleEvent::ActionEnd,
            uses: 1,
            duration: 0,
            expires_on: None,
            effects: vec![Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: Some(nested),
                target: Target::SelfUnit,
            }],
        });
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, SPARKLE).energy, 30.);
        assert_eq!(
            r.ally_skill_points,
            5 - outer - inner - u8::from(!free),
            "outer {outer}, inner {inner}"
        );
    }
}

#[test]
fn stage_damage_ignores_both_enemy_exposure_and_the_trigger_owners_cipher() {
    for cipher in [false, true] {
        for cost in [0, 1] {
            let mut s = stage(true);
            s.allies[1].stats.speed = 125.;
            s.allies[1].actions[0].sp_cost = cost;
            s.allies[1].actions[0].effects = vec![Effect::TraitDamage {
                element: battle_core::elements::Element::Physical,
                amount: 100.,
                target: Target::AllEnemies,
            }];
            install(
                &mut s,
                build_at(SPARKLE, 1306, Some(if cipher { 110. } else { 0. })),
            );
            let mut commands = vec![];
            if cipher {
                commands.push((0, Ultimate, None));
            }
            commands.push((1, Basic, None));
            s.max_actions = if cipher { 2 } else { 1 };
            let r = play(&s, &commands);
            close(enemy_loss(&r, 0), 100.);
        }
    }
}

#[test]
fn the_free_skill_counts_actual_point_losses_from_cost_and_effect_together() {
    for (cost, change, expected) in [(1, -2., 2), (1, -1., 2), (1, 1., 4), (0, -3., 2)] {
        let mut s = stage(true);
        s.ally_skill_points.initial = 5;
        s.allies[1].stats.speed = 120.;
        s.allies[1].actions[0].sp_cost = cost;
        s.allies[1].actions[0].effects.push(Effect::SkillPoints {
            amount: battle_core::expression::Expression::Constant { value: change },
        });
        let mut b = build_at(SPARKLE, 1306, Some(0.));
        b.traces.b2 = true;
        install(&mut s, b);
        s.max_actions = 2;
        let r = play(&s, &[(1, Basic, None), (0, Skill, Some(UnitId(1)))]);
        assert_eq!(r.ally_skill_points, expected, "cost {cost} change {change}");
    }
}

#[test]
fn crit_weight_excludes_a_noncrit_carry_from_the_draw() {
    for id in [1306, 130602] {
        let mut s = stage(id == 1306);
        let mut team = TeamBuild::default();
        for (i, carry, no_crit) in [(1, 100., 1.), (2, 10., 0.)] {
            team.scores.insert(
                UnitId(i),
                AllyScore {
                    damage_carry: carry,
                    damage_need_no_crit: Some(no_crit),
                    ..Default::default()
                },
            );
        }
        s.install_lineup_with_fixed_allies(&[build_at(SPARKLE, id, Some(0.))], team)
            .unwrap();
        for seed in 0..4 {
            let r = simulate(&s, seed).unwrap();
            assert!(state(&r, UnitId(2))
                .modifiers
                .iter()
                .any(|m| m.id == "sparkle.dream"));
        }
        let r = play(&s, &[(0, Skill, Some(UnitId(1)))]);
        assert!(state(&r, UnitId(1))
            .modifiers
            .iter()
            .any(|m| m.id == "sparkle.dream"));
    }
}
