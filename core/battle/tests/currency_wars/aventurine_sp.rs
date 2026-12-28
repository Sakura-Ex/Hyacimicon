//! 4.8 砂金·戏浪。无防御量子靶，面板攻击 10，技能等级在星魂加级前指定。
use super::enemy_loss as loss;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

fn build(id: u32) -> CharacterBuild {
    super::elation_build(UnitId(0), id)
}
fn team(speed: f64) -> TeamBuild {
    TeamBuild {
        moment: Some(AhaMoment {
            speed,
            base_damage: 100.,
            ..Default::default()
        }),
        ..Default::default()
    }
}
fn solo(b: CharacterBuild, speed: f64) -> Scenario {
    let mut s = quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 2);
    s.ally_skill_points.initial = 3;
    s.mechanics.base_speed.insert(UnitId(0), 100.);
    if b.id == 1513 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup(&[b], team(speed)).unwrap();
    s
}

#[test]
fn auto_keeps_the_last_point_for_a_teammate_but_manual_can_spend_it() {
    for id in [1513, 151302] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
            2,
        );
        if id == 1513 {
            s.mechanics.currency_wars.clear();
        }
        s.ally_skill_points.initial = 1;
        s.mechanics.base_speed.insert(UnitId(0), 100.);
        s.install_lineup_with_fixed_allies(&[build(id)], team(1.))
            .unwrap();
        // 赛季阿哈时刻速度为 101，让本人先动。
        s.allies[0].stats.speed = 150.;
        s.mechanics.base_speed.insert(UnitId(0), 150.);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 0);
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 2);
        assert_eq!(play(&s, &[(0, Skill, None)]).ally_skill_points, 0);
    }
}

#[test]
fn basic_hits_only_the_selected_enemy_and_skill_hits_both() {
    let s = solo(build(1513), 1.);
    let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 10.);
    close(state(&r, UnitId(0)).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    let r = play(&s, &[(0, Skill, None)]);
    close(loss(&r, 0), 24. + 40. * (1. + 100. / 260.));
    close(loss(&r, 1), 24. + 40. * (1. + 100. / 260.));
    close(state(&r, UnitId(0)).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn ultimate_costs_130_and_buffs_speed() {
    let mut b = build(1513);
    b.initial_energy = Some(130.);
    let s = solo(b, 1.);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(loss(&r, 0), 40. + 72. * (1. + 100. / 260.));
    close(loss(&r, 1), 40. + 72. * (1. + 100. / 260.));
    close(state(&r, UnitId(0)).speed, 130.);
    close(state(&r, UnitId(0)).energy, 5.);
}

#[test]
fn war_front_registers_one_performer_and_back_only_contributes_to_roster() {
    let s = solo(build(151302), 150.);
    let m = s.mechanics.aha_moment.as_ref().unwrap();
    assert_eq!(m.performers.len(), 1);
    assert_eq!(m.performers[0].owner, UnitId(0));
    let r = simulate(&s, 42).unwrap();
    assert!(loss(&r, 0) > 0. && loss(&r, 1) > 0.);
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 100.), Back), (unit(UnitId(1), 80.), Front)],
        1,
    );
    s.install_lineup_with_fixed_allies(&[build(151302)], team(100.))
        .unwrap();
    assert!(!s.is_participant(0));
    assert!(s.mechanics.aha_moment.is_none());
}

#[test]
fn every_rank_and_star_runs_automatically_and_replays() {
    for id in [1513, 151302] {
        for rank in 0..=6 {
            for stars in 1..=if id == 1513 { 1 } else { 3 } {
                let mut b = build(id);
                b.eidolons = rank;
                b.stars = stars;
                b.traces = Traces::default();
                let mut s = solo(b, 80.);
                s.max_actions = 24;
                let r = simulate(&s, 42).unwrap();
                assert!(loss(&r, 0) + loss(&r, 1) > 0.);
                assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 42).unwrap()));
            }
        }
    }
}

fn heat(r: &BattleResult) -> f64 {
    state(r, UnitId(0))
        .dynamic_values
        .get(&"aventurine_sp/heat".into())
        .copied()
        .unwrap_or(0.)
}

// 队友每 50 AV 攻击一次，每次两段；砂金本人和敌人都来不及行动。
fn partner(b: CharacterBuild, moment_speed: f64, max_av: f64) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 200.), Front)],
        1,
    );
    s.mechanics.currency_wars.clear();
    s.allies[1].actions = vec![action("double", vec![damage(1., Target::AllEnemies); 2])];
    s.mechanics.base_speed.insert(UnitId(0), 1.);
    s.max_av = max_av;
    s.max_actions = 200;
    s.install_lineup_with_fixed_allies(&[b], team(moment_speed))
        .unwrap();
    s
}

#[test]
fn heat_counts_attacks_once_and_does_not_reset_until_the_enhanced_moment() {
    let mut s = partner(build(1513), 18., 451.);
    let before = simulate(&s, 42).unwrap();
    close(heat(&before), 9.);
    close(loss(&before, 0), 18.);
    s.max_av = 501.;
    let after = simulate(&s, 42).unwrap();
    close(heat(&after), 10.);
    // 一段全体与十段弹射。固定计入20笑点，基础伤害取100。
    close(
        loss(&after, 0),
        20. + 100. * (0.60 + 10. * 0.18) * (1. + 100. / 260.),
    );
    s.max_av = 551.;
    let held = simulate(&s, 42).unwrap();
    close(heat(&held), 11.);
    close(loss(&held, 0) - loss(&after, 0), 2.);
    s.max_av = 557.;
    let enhanced = simulate(&s, 42).unwrap();
    close(heat(&enhanced), 0.);
    close(
        loss(&enhanced, 0) - loss(&held, 0),
        100. * (0.6 + 10. * 0.18 + 11. * 0.21) * (1. + 60. / 252.),
    );
}

#[test]
fn threshold_performance_attacks_the_newly_reinforced_enemy() {
    let mut s = partner(build(1513), 18., 501.);
    s.mechanics.queue_capacity = Some(1);
    let mut reserve = s.waves[0][0].clone();
    reserve.id = UnitId(3);
    s.mechanics
        .element_profiles
        .insert(reserve.id, s.mechanics.element_profiles[&UnitId(2)].clone());
    s.waves[0].push(reserve);
    // 第十次攻击同时触发热度阈值和补位。后备敌人承受全体攻击和全部十段弹射。
    s.waves[0][0].initial_hp = 20.;
    let result = simulate(&s, 42).unwrap();
    close(heat(&result), 10.);
    close(
        loss(&result, 1),
        100. * (0.60 + 10. * 0.18) * (1. + 100. / 260.),
    );
}

#[test]
fn old_dream_extra_heat_stops_after_six_qualifying_attacks() {
    let mut b = build(1513);
    b.traces.b3 = true;
    let mut s = partner(b, 1., 301.);
    close(heat(&simulate(&s, 42).unwrap()), 18.);
    s.max_av = 351.;
    close(heat(&simulate(&s, 42).unwrap()), 19.);
}

#[test]
fn first_rank_crossing_twenty_adds_exactly_one_more_cast() {
    let mut s = partner(build(1513), 1., 1001.);
    let one = simulate(&s, 42).unwrap();
    let mut b = build(1513);
    b.eidolons = 1;
    s = partner(b, 1., 1001.);
    let two = simulate(&s, 42).unwrap();
    close(heat(&one), 20.);
    close(heat(&two), 20.);
    close(loss(&two, 0) - 40., 2. * 1.24 * (loss(&one, 0) - 40.));
}

#[test]
fn technique_grants_heat_and_extra_damage_on_the_first_skill() {
    let mut b = build(1513);
    b.technique = true;
    let mut s = solo(b, 1.);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, None)]);
    close(heat(&r), 6.);
    for i in 0..2 {
        close(loss(&r, i), 10. + 24. + 40. * (1. + 200. / 280.));
    }
}

#[test]
fn mixed_aha_and_waveflair_have_one_axis_and_keep_field_order() {
    for stars in 1..=3 {
        let mut s = quantum_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 95.), Front),
            ],
            2,
        );
        let mut b = super::elation_build(UnitId(1), 151302);
        b.stars = stars;
        b.traces = Traces::default();
        s.mechanics.base_speed.insert(UnitId(1), 95.);
        s.mechanics.base_speed.insert(UnitId(0), 100.);
        s.install_lineup(&[b, CharacterBuild::new(UnitId(0), 151112)], team(100.))
            .unwrap();
        let m = s.mechanics.aha_moment.as_ref().unwrap();
        assert_eq!(m.performers.len(), 1);
        assert_eq!(m.performers[0].owner, UnitId(1));
        s.max_actions = 1;
        close(simulate(&s, 42).unwrap().elapsed_av, 10000. / 150.);
        close(
            s.mechanics.currency_wars[1].front.base,
            [175., 280., 500.][(stars - 1) as usize],
        );
        s.max_actions = 15;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.units[1].id, UnitId(1));
        assert!(state(&r, UnitId(2)).hp < 100000.);
    }
}

#[test]
fn two_low_cost_candidates_share_one_promotion_and_keep_their_hp_ratio() {
    let mut winners = std::collections::BTreeSet::new();
    for seed in 0..64 {
        let mut s = quantum_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 100.), Front),
                (unit(UnitId(2), 100.), Back),
            ],
            1,
        );
        let mut lineup = [
            build(151302),
            CharacterBuild::new(UnitId(1), 100402),
            CharacterBuild::new(UnitId(2), 111202),
        ];
        s.allies[1].initial_hp = 250.;
        s.allies[2].initial_hp = 250.;
        s.apply_soulglad(&mut lineup, seed).unwrap();
        assert_eq!(lineup[0].stars, 1);
        assert_eq!(lineup[1].stars + lineup[2].stars, 3);
        let i = if lineup[1].stars == 2 { 1 } else { 2 };
        winners.insert(i);
        let u = &s.allies[i];
        close(u.stats.max_hp, 1300.);
        close(u.initial_hp, 325.);
        close(u.stats.speed, 110.);
        close(
            s.mechanics.currency_wars[i].back.base,
            if i == 1 { 160. } else { 180. },
        );
        close(s.allies[3 - i].stats.max_hp, 1000.);
    }
    assert_eq!(winners.len(), 2);
}

#[test]
fn soulglad_keeps_default_rows_when_creating_panels() {
    let mut s = scenario(
        vec![
            unit(UnitId(0), 100.),
            unit(UnitId(1), 95.),
            unit(UnitId(2), 90.),
        ],
        vec![vec![unit(UnitId(3), 1.)]],
    );
    let mut lineup = [
        build(151302),
        CharacterBuild::new(UnitId(1), 122002),
        CharacterBuild::new(UnitId(2), 604202),
    ];
    s.apply_soulglad(&mut lineup, 42).unwrap();
    assert_eq!(lineup[1].stars, 2);
    close(s.mechanics.currency_wars[1].front.base, 240.);
    s.install_lineup(&lineup, team(100.)).unwrap();
    assert_eq!(s.mechanics.currency_wars[2].row, Back);
    assert!(s.is_participant(2));
}

#[test]
fn soulglad_skips_capped_units_and_still_triggers_beside_phainon() {
    for (role, stars) in [(100402, 4), (110502, 4), (121202, 3)] {
        let mut s = quantum_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 100.), Front),
            ],
            1,
        );
        let mut other = CharacterBuild::new(UnitId(1), role);
        other.stars = stars;
        let mut lineup = [build(151302), other];
        let before = format!("{s:?}");
        s.apply_soulglad(&mut lineup, 42).unwrap();
        assert_eq!(lineup[1].stars, stars);
        assert_eq!(before, format!("{s:?}"));
    }
    let mut s = quantum_scene(
        vec![
            (unit(UnitId(0), 100.), Front),
            (unit(UnitId(1), 95.), Front),
            (unit(UnitId(2), 100.), Back),
        ],
        1,
    );
    let mut lineup = [
        build(151302),
        CharacterBuild::new(UnitId(1), 140802),
        CharacterBuild::new(UnitId(2), 100402),
    ];
    s.apply_soulglad(&mut lineup, 42).unwrap();
    assert_eq!(lineup[2].stars, 2);
}

#[test]
fn trial_defaults_leave_explicit_levels_and_other_roles_alone() {
    for id in [1513, 151302] {
        assert_eq!(CharacterBuild::new(UnitId(0), id).levels.elation, 8);
    }
    assert_eq!(CharacterBuild::new(UnitId(0), 151112).levels.elation, 10);
    let s = solo(build(151302), 1.);
    close(s.mechanics.currency_wars[0].base_correction, 0.25);
    close(s.mechanics.currency_wars[0].correction_per_eidolon, 0.);
}

#[test]
fn opening_banger_lasts_through_turn_three_only() {
    for n in [3, 4] {
        let mut s = solo(build(1513), 1.);
        s.max_actions = n;
        let mut steps = vec![(0, Basic, Some(UnitId(1))); n as usize - 1];
        steps.push((0, Skill, None));
        let r = play(&s, &steps);
        close(
            loss(&r, 1),
            24. + if n == 3 { 40. * (1. + 100. / 260.) } else { 0. },
        );
    }
}

#[test]
fn speed_trace_uses_whole_points_above_the_threshold_and_caps_at_340() {
    for (speed, bonus) in [(139., 0.), (140., 0.3), (151.9, 0.41), (351., 2.3)] {
        let mut b = build(1513);
        b.traces.b1 = true;
        let mut s = solo(b, 500.);
        s.allies[0].stats.speed = speed;
        s.max_actions = 1;
        let r = simulate(&s, 42).unwrap();
        close(loss(&r, 0) + loss(&r, 1), 300. * 246. / 241. * (1. + bonus));
    }
}

#[test]
fn second_rank_refills_four_heat_and_caps_at_fifty_even_with_sixth_rank() {
    for rank in [2, 6] {
        let mut b = build(1513);
        b.eidolons = rank;
        let mut s = partner(b, 1., 501.);
        for (av, h, casts) in [
            (501., 14., 1.),
            (801., 24., 2.),
            (1101., 34., 3.),
            (1701., 50., 5.),
            (2001., 50., 5.),
        ] {
            s.max_av = av;
            let r = simulate(&s, 42).unwrap();
            close(heat(&r), h);
            close(
                state(&r, UnitId(0)).dynamic_values[&"aventurine_sp/casts".into()],
                casts,
            );
        }
    }
}

#[test]
fn sixth_rank_third_cast_adds_thirty_bounces_outside_the_moment() {
    let mut b = build(1513);
    b.eidolons = 6;
    let mut s = partner(b, 1., 801.);
    let first_two = loss(&simulate(&s, 42).unwrap(), 0) - 32.;
    s.max_av = 1101.;
    let all = loss(&simulate(&s, 42).unwrap(), 0) - 44.;
    // 同一靶，前两次各一组群攻和十次普通弹射。第三次按施放前的30点热意追加弹射。
    close(
        all - first_two,
        first_two / 2. * (1. + 10. * 0.30 + 30. * 0.35) / (1. + 10. * 0.30),
    );
}

#[test]
fn blocked_out_of_turn_performance_waits_for_permission_without_stalling() {
    let mut b = build(1513);
    b.eidolons = 1;
    let mut s = partner(b, 1., 1001.);
    let mut permission = damage_mark(&mut s, "permission", 0.);
    s.mechanics.action_modifier_requirements.insert(
        UnitId(0),
        [("aventurine_sp/elation".into(), ("permission".into(), true))].into(),
    );
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.termination, Termination::AvBudgetExhausted);
    close(loss(&r, 0), 40.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"aventurine_sp/pending".into()],
        2.,
    );

    // 第二十次攻击之后才获得施放许可，补完此前等待的两次欢愉技。
    if let Effect::AddModifier { target, .. } = &mut permission {
        *target = Target::AllEnemies;
    }
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 10000. / 1000.5;
    foe.actions = vec![action("grant", vec![permission])];
    let resumed = simulate(&s, 42).unwrap();
    close(
        state(&resumed, UnitId(0)).dynamic_values[&"aventurine_sp/pending".into()],
        0.,
    );
    assert!(loss(&resumed, 0) > 40.);
}

#[test]
fn team_attacks_only_change_the_registered_owners_heat() {
    let mut s = partner(build(1513), 18., 557.);
    for id in [UnitId(0), UnitId(1)] {
        let values = s.mechanics.dynamic_values.entry(id).or_default();
        values.insert("untouched".into(), 37.);
        if id == UnitId(1) {
            values.insert("aventurine_sp/heat".into(), 16.);
        }
    }
    for (av, expected) in [(501., 10.), (557., 0.)] {
        s.max_av = av;
        let result = simulate(&s, 42).unwrap();
        close(heat(&result), expected);
        close(
            state(&result, UnitId(1)).dynamic_values[&"aventurine_sp/heat".into()],
            16.,
        );
        for id in [UnitId(0), UnitId(1)] {
            close(state(&result, id).dynamic_values[&"untouched".into()], 37.);
        }
    }
}

#[test]
fn a_fixed_ally_cannot_inherit_the_performers_runtime_by_copying_its_counters() {
    use battle_core::engine::BattleSession;
    let mut s = partner(build(1513), 1., 51.);
    let counters = s.mechanics.dynamic_values[&UnitId(0)].clone();
    s.mechanics.dynamic_values.insert(UnitId(1), counters);
    let skill = s.allies[0]
        .actions
        .iter()
        .find(|a| a.id == "aventurine_sp/elation")
        .unwrap()
        .clone();
    s.allies[1].actions.push(skill);
    BattleSession::new(&s, 42).unwrap();
    let peer = UnitId(1);
    let unknown = UnitId(3);
    for (owner, expected) in [
        (
            peer,
            format!(
                "invalid dynamic value rule owner {peer}: {peer:?} does not own and perform \"aventurine_sp/elation\""
            ),
        ),
        (unknown, format!("invalid performer owner {unknown}")),
    ] {
        s.mechanics.characters.aventurine_sp.as_mut().unwrap().0 = owner;
        assert!(
            matches!(BattleSession::new(&s, 42), Err(e) if e == expected),
            "unexpected binding for {owner}"
        );
    }
}

#[test]
fn a_blocked_enhanced_performance_keeps_its_pending_cast() {
    let mut b = build(1513);
    b.eidolons = 6;
    let mut s = partner(b, 1., 1101.);
    let _ = damage_mark(&mut s, "permission", 0.);
    for (blocked, casts, pending) in [(true, 2., 1.), (false, 3., 0.)] {
        s.mechanics.action_modifier_requirements.insert(
            UnitId(0),
            [(
                "aventurine_sp/all_in".into(),
                ("permission".into(), blocked),
            )]
            .into(),
        );
        let r = simulate(&s, 42).unwrap();
        let values = &state(&r, UnitId(0)).dynamic_values;
        close(values[&"aventurine_sp/casts".into()], casts);
        close(values[&"aventurine_sp/pending".into()], pending);
        close(heat(&r), 22. + 4. * casts);
    }
}

#[test]
fn a_summon_using_a_frontline_ally_as_its_source_does_not_build_heat() {
    let mut s = partner(build(1513), 1., 51.);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "guest".into(),
        owner: UnitId(1),
        speed: 300.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("double", vec![damage(3., Target::AllEnemies)])
        },
    });
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0), 5.);
    close(heat(&r), 1.);
}

#[test]
fn a_teammate_using_the_ultimate_name_only_counts_as_a_teammate_attack_while_the_owner_lives() {
    let mut s = partner(build(1513), 1., 51.);
    s.allies[1].actions[0].id = "aventurine_sp/ultimate".into();
    s.allies[0].initial_hp = 1.;
    for (foe_speed, alive, expected) in [(1., true, 1.), (300., false, 0.)] {
        let foe = &mut s.waves[0][0];
        foe.stats.speed = foe_speed;
        foe.actions = vec![action("strike", vec![damage(50., Target::EnemyLowestHp)])];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, UnitId(0)).alive, alive);
        close(loss(&r, 0), 2.);
        close(heat(&r), expected);
    }
}

#[test]
fn two_attack_groups_give_heat_twice_and_old_dream_once() {
    let mut b = build(1513);
    b.traces.b3 = true;
    let mut s = partner(b, 1., 51.);
    let attack = &mut s.allies[1].actions[0];
    attack.effects.push(Effect::AttackFinish);
    attack.effects.extend_from_within(..);
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0), 4.);
    close(heat(&r), 4.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"aventurine_sp/old_dream".into()],
        1.,
    );
}

#[test]
fn missing_performer_counters_and_team_buff_are_rejected_before_the_first_action() {
    use battle_core::engine::BattleSession;
    let mut s = partner(build(1513), 1., 51.);
    for key in ["heat", "pending", "casts", "ready", "spent", "old_dream"] {
        let key = format!("aventurine_sp/{key}");
        let v = s
            .mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .remove(&key.as_str().into())
            .unwrap();
        assert!(
            matches!(BattleSession::new(&s, 42), Err(e) if e.contains("missing performer counter") && e.contains(&battle_core::variables::ValueKey::from(key.as_str()).to_string())),
            "unexpected binding without {key}"
        );
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert(key.into(), v);
    }
    s.mechanics
        .modifier_definitions
        .remove("aventurine_sp/crit");
    assert!(
        matches!(BattleSession::new(&s, 42), Err(e) if e.contains("invalid performer team modifier") && e.contains(&format!("{:?}", UnitId(0))))
    );
}

#[test]
fn claras_counter_triggers_old_dream_once_per_attack() {
    for dream in [false, true] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 1.), Front)],
            1,
        );
        s.mechanics.currency_wars.clear();
        let mut b = build(1513);
        b.traces.b3 = dream;
        s.install_lineup(&[b, super::build_at(UnitId(1), 1107, Some(0.))], team(1.))
            .unwrap();
        let foe = &mut s.waves[0][0];
        foe.stats.speed = 200.;
        foe.actions = vec![action("attack", vec![damage(10., Target::AllEnemies); 3])];
        s.max_av = 51.;
        s.max_actions = 20;
        let r = simulate(&s, 42).unwrap();
        assert!(loss(&r, 0) > 0.);
        close(heat(&r), if dream { 3. } else { 1. });
        close(
            state(&r, UnitId(0)).dynamic_values[&"aventurine_sp/old_dream".into()],
            f64::from(dream),
        );
    }
}

#[test]
fn only_insert_damage_that_counts_as_a_hit_can_trigger_old_dream() {
    use battle_core::{
        elements::{DamageElement, Element},
        expression::Expression,
    };
    for counts_as_hit in [false, true] {
        let mut b = build(1513);
        b.traces.b3 = true;
        let mut s = partner(b, 1., 51.);
        let extra = Effect::AdditionalDamage {
            from_context: false,
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0. },
            flat: Expression::Constant { value: 1. },
            element: DamageElement::Fixed {
                element: Element::Quantum,
            },
            attack_type: AttackType::Insert,
            can_crit: false,
            target: Target::AllEnemies,
            counts_as_hit,
        };
        s.allies[1].actions[0]
            .effects
            .extend([extra.clone(), extra]);
        let r = simulate(&s, 42).unwrap();
        close(loss(&r, 0), 4.);
        // 普攻结束一次。组内两段追击附伤均算命中时，只额外触发一次。
        close(heat(&r), if counts_as_hit { 5. } else { 3. });
        close(
            state(&r, UnitId(0)).dynamic_values[&"aventurine_sp/old_dream".into()],
            if counts_as_hit { 2. } else { 1. },
        );
    }
}

/// 计时条触发的独立攻击没有普通动作 ID，仍要向砂金发送一次攻击结束事件。
#[test]
fn timer_attack_notifies_the_performer_without_an_action_id() {
    let mut scene = partner(build(1513), 18., 25.);
    scene.mechanics.triggers.extend([
        Trigger::new(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![Effect::SetTimer {
                key: "pulse".into(),
                speed: 100.,
                remaining_av: battle_core::expression::Expression::Constant { value: 10. },
            }],
        ),
        Trigger::on_timer(
            UnitId(1),
            "pulse",
            vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies); 2],
            }],
        ),
    ]);
    let result = simulate(&scene, 42).unwrap();
    close(loss(&result, 0), 2.);
    close(heat(&result), 1.);
}

#[test]
fn fork_keeps_waveflair_heat_and_diagnostic_names_local_to_each_choice() {
    use battle_core::engine::BattleSession;
    for id in [1513, 151302] {
        let mut s = solo(build(id), 1.);
        s.allies[0].stats.speed = 200.;
        let mut parent = BattleSession::new(&s, 42).unwrap();
        let _ = super::next_decision(&mut parent);
        let fork = parent.fork().unwrap();
        let skill = super::play_steps(&s, fork, &[(0, Skill, None)]);
        let basic = super::play_steps(&s, parent, &[(0, Basic, Some(UnitId(1)))]);
        for (r, expected) in [(&skill, 4.), (&basic, 0.)] {
            let vars = &state(r, UnitId(0)).dynamic_values;
            close(vars[&"aventurine_sp/heat".into()], expected);
            for key in [
                "aventurine_sp/spent",
                "aventurine_sp/casts",
                "aventurine_sp/old_dream",
                "aventurine_sp/pending",
                "aventurine_sp/ready",
            ] {
                close(vars[&key.into()], 0.);
            }
        }
        #[cfg(feature = "diagnostics")]
        {
            let restored: Scenario =
                serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            let replay = super::play_steps(
                &restored,
                BattleSession::new(&restored, 42).unwrap(),
                &[(0, Skill, None)],
            );
            assert_eq!(
                serde_json::to_value(skill).unwrap(),
                serde_json::to_value(replay).unwrap()
            );
        }
    }
}

#[test]
fn manifold_uses_ahas_second_rank_instead_of_the_game_mode() {
    for (id, aha) in [(1513, 1511), (151302, 151112)] {
        for rank in [0, 2] {
            let mut s = super::elation_scene(
                vec![
                    (unit(UnitId(0), 90.), Front),
                    (unit(UnitId(1), 95.), Front),
                    (unit(UnitId(2), 400.), Front),
                ],
                1,
                id == 1513,
            );
            s.allies[2].actions = vec![action("peer", vec![damage(1., Target::AllEnemies)])];
            let mut a = super::elation_build(UnitId(1), aha);
            a.eidolons = rank;
            let mut wave = build(id);
            wave.traces.b2 = true;
            s.install_lineup_with_fixed_allies(&[wave, a], team(1.))
                .unwrap();
            let promote = war_buff(&mut s, AHA_MANIFOLD, &[]);
            s.mechanics.register_trigger(Trigger::new(
                UnitId(1),
                BattleEvent::BattleStart,
                vec![promote],
            ));
            let r = simulate(&s, 42).unwrap();
            close(heat(&r), if rank == 2 { 3. } else { 2. });
            close(
                state(&r, UnitId(2)).speed,
                400. * if rank == 2 { 1.25 } else { 1.15 },
            );
        }
    }
}
