//! 翡翠后台的手算对照。基础攻击 10，敌方防御和量子抗性均为零。
use super::quantum_scene;
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::*;

fn install_jade(s: &mut Scenario, stars: u8, team: TeamBuild) -> Result<(), String> {
    let mut b = CharacterBuild::new("jade", 131402);
    b.stars = stars;
    let index = s.allies.iter().position(|u| u.id == "jade").unwrap();
    b.eidolons = s.mechanics.currency_wars[index].eidolons;
    b.initial_energy = Some(s.allies[index].initial_energy);
    s.install_lineup_with_fixed_allies(&[b], team)
}

// 后台强度乘以全伤修正，独立星魂增幅另计。
fn power(stars: u8, rank: u8) -> f64 {
    [2., 3.2, 20.][usize::from(stars - 1)] * (1.75 + 0.05 * f64::from(rank))
}

fn party(n: usize) -> Scenario {
    let mut jade = unit("jade", 100.);
    jade.actions.clear();
    jade.max_energy = 140.;
    quantum_scene(vec![(jade, Back), (unit("front", 10.), Front)], n)
}

#[test]
fn stars_scale_speed_blast_and_opening_contract_independently() {
    for (stars, speed, borrower, hit) in [
        (1, 160., 60., 32.),
        (2, 200., 70., 40.),
        (3, 240., 90., 320.),
    ] {
        let mut s = party(4);
        s.waves[0][1].initial_hp = 90_000.;
        install_jade(&mut s, stars, TeamBuild::default()).unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "jade").speed, speed);
        close(state(&r, "front").speed, borrower);
        close(state(&r, "jade").energy, 20.);
        close(state(&r, "f1").hp, 90_000. - hit * power(stars, 0));
        for id in ["f0", "f2"] {
            close(state(&r, id).hp, 100_000. - hit * power(stars, 0) / 2.);
        }
        close(state(&r, "f3").hp, 100_000.);
    }
}

fn collector_attack(n: usize) -> Scenario {
    let mut s = party(n);
    let front = &mut s.allies[1];
    front.stats.speed = 400.;
    front.actions = vec![action(
        "double",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(1., Target::AllEnemies),
                damage(2., Target::AllEnemies),
            ],
        }],
    )];
    s
}

#[test]
fn extra_damage_counts_distinct_victims_and_costs_hp_once_even_at_low_health() {
    for (stars, additional) in [(1, 16.), (2, 20.), (3, 160.)] {
        for (hp, after) in [(1000., 980.), (10., 1.)] {
            let mut s = collector_attack(3);
            s.allies[1].initial_hp = hp;
            install_jade(&mut s, stars, TeamBuild::default()).unwrap();
            let r = simulate(&s, 42).unwrap();
            for id in ["f0", "f1", "f2"] {
                close(
                    state(&r, id).hp,
                    100_000. - 3. - additional * power(stars, 0),
                );
            }
            close(state(&r, "front").hp, after);
            close(state(&r, "jade").energy, 0.);
        }
    }
}

#[test]
fn collector_follows_team_scores_and_invalid_installations_leave_no_residue() {
    let mut s = party(1);
    s.allies.push(unit("other", 5.));
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.ally_positions = vec![
        BattlePosition::Line { row: Back, slot: 0 },
        BattlePosition::Line {
            row: Front,
            slot: 2,
        },
        BattlePosition::Line {
            row: Front,
            slot: 0,
        },
    ];
    let before = format!("{s:?}");
    for stars in [0, 4] {
        assert!(install_jade(&mut s, stars, TeamBuild::default()).is_err());
    }
    assert_eq!(format!("{s:?}"), before);
    let mut replay = s.clone();
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    assert!(install_jade(&mut s, 1, TeamBuild::default()).is_err());
    let mut team = TeamBuild::default();
    team.scores.insert(
        "front".into(),
        AllyScore {
            damage_carry: 1.,
            max_skill_tag_weight: 3.,
            ..Default::default()
        },
    );
    install_jade(&mut replay, 1, team).unwrap();
    for (scene, front, other) in [(&s, 10., 55.), (&replay, 60., 5.)] {
        let r = simulate(scene, 7).unwrap();
        close(state(&r, "front").speed, front);
        close(state(&r, "other").speed, other);
    }
}

#[test]
fn full_energy_cast_and_basic_do_not_ask_the_player_for_an_action() {
    let mut s = party(2);
    s.allies[0].initial_energy = 140.;
    s.max_actions = 2;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    let mut battle = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        assert!(d.legal.is_empty(), "unexpected manual action {d:?}");
        let id = d.id;
        battle.submit(id, None).unwrap();
    }
    let r = battle.into_result().unwrap();
    close(state(&r, "jade").energy, 20.);
    close(
        state(&r, "f0").hp + state(&r, "f1").hp,
        200_000. - (160. + 48.) * power(1, 0),
    );
}

#[test]
fn first_eidolon_reaches_eight_on_third_single_target_attack_and_stacks_before_hit() {
    for (rank, follow) in [(0, 0.), (1, 60. * 1.05 * 1.32)] {
        let mut s = collector_attack(1);
        s.allies[1].stats.speed = 1000.;
        s.mechanics.currency_wars[0].eidolons = rank;
        s.max_actions = 4;
        install_jade(&mut s, 1, TeamBuild::default()).unwrap();
        let r = simulate(&s, 42).unwrap();
        let count = if rank == 0 { 4. } else { 3. };
        close(
            state(&r, "f0").hp,
            100_000. - count * 3. - (count * 16. + follow) * power(1, rank),
        );
        close(state(&r, "jade").energy, if rank == 0 { 0. } else { 30. });
    }
}

#[test]
fn ultimate_buffs_exactly_two_attacks_and_they_do_not_charge_themselves() {
    let mut s = collector_attack(4);
    s.allies[0].initial_energy = 140.;
    s.allies[1].stats.speed = 1000.;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    // 终结技命中四人，之后只有收债人补充充能，追击自身被 InPursuedAttack 排除。
    let mut expected = 100_000. - 80. * power(1, 0);
    for i in 1..=3 {
        s.max_actions = 3 * i;
        let r = simulate(&s, 99).unwrap();
        let jade = state(&r, "jade");
        let stacks = f64::from(i);
        expected -=
            (if i == 1 { 1. } else { 2. }) * (3. + 16. * power(1, 0) * (1. + 0.05 * (stacks - 1.)));
        expected -= if i <= 2 { 120. } else { 60. } * power(1, 0) * (1. + 0.05 * stacks);
        close(jade.energy, 30. * stacks);
        close(jade.dynamic_values[&"jade.charge".into()], 0.);
        close(jade.dynamic_values[&"jade.pawn".into()], stacks);
        close(
            jade.dynamic_values[&"jade.enhanced".into()],
            (2. - stacks).max(0.),
        );
        close(state(&r, "f0").hp, expected);
    }
}

#[test]
fn sixth_eidolon_gives_jade_the_contract_but_does_not_double_count_her_attack() {
    let mut s = party(2);
    s.mechanics.currency_wars[0].eidolons = 6;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    let r = simulate(&s, 5).unwrap();
    let jade = state(&r, "jade");
    close(jade.hp, 1000.);
    close(jade.dynamic_values[&"jade.charge".into()], 3.);
    close(state(&r, "front").hp, 1000.);
    // 三、五魂各提供独立增幅，六魂提供量子穿透。
    close(
        state(&r, "f0").hp,
        100_000. - (32. + 16.) * power(1, 6) * 1.06 * 1.2,
    );
}

#[test]
fn front_uses_base_actions_and_back_requires_a_collector() {
    let mut s = party(1);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: Front,
            slot: 1,
        },
    ];
    let mut front = s.clone();
    install_jade(&mut front, 1, TeamBuild::default()).unwrap();
    assert!(front.allies[0]
        .actions
        .iter()
        .any(|a| a.kind == ActionKind::Skill));
    s.mechanics.ally_positions = vec![
        BattlePosition::Line { row: Back, slot: 0 },
        BattlePosition::Support,
    ];
    assert!(install_jade(&mut s, 1, TeamBuild::default()).is_err());
}

#[test]
fn catalog_strength_and_correction_apply_once() {
    for (stars, strength, base) in [(1, 200., 32.), (2, 320., 40.), (3, 2000., 320.)] {
        let mut s = party(1);
        s.mechanics.currency_wars[0].eidolons = 1;
        install_jade(&mut s, stars, TeamBuild::default()).unwrap();
        close(s.mechanics.currency_wars[0].strength(), strength);
        let r = simulate(&s, 7).unwrap();
        close(state(&r, "f0").hp, 100_000. - base * strength / 100. * 1.8);
    }
}

#[test]
fn manual_ultimate_can_be_declined_without_skipping_the_automatic_one() {
    let mut s = party(1);
    s.allies.swap(0, 1);
    s.mechanics.currency_wars.swap(0, 1);
    let mut ult = action("manual", vec![damage(1., Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.;
    s.allies[0].actions.push(ult);
    s.allies[0].initial_energy = 100.;
    s.allies[1].initial_energy = 140.;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = battle.advance().unwrap() else {
        panic!("expected a manual insert")
    };
    assert_eq!(d.legal.len(), 1);
    assert_eq!(d.legal[0].actor, 0);
    let id = d.id;
    battle.submit(id, None).unwrap();
    let BattleStep::Finished(r) = battle.advance().unwrap() else {
        panic!("automatic cast must resolve")
    };
    close(state(r, "jade").energy, 0.);
    close(state(r, "front").energy, 100.);
    close(state(r, "f0").hp, 100_000. - 80. * power(1, 0));
}

#[test]
fn pawn_threshold_and_cap_follow_the_number_of_resolved_follow_ups() {
    let mut s = collector_attack(4);
    s.allies[1].stats.speed = 1000.;
    // 排除翡翠自然回合和满能插入，隔离追击链。
    s.allies[0].stats.speed = 1.;

    s.mechanics.currency_wars[0].eidolons = 2;
    s.max_av = 3000.;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    s.allies[0].max_energy = 10000.;
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == ActionKind::Ultimate)
        .unwrap()
        .energy_cost = 10000.;
    for foe in &mut s.waves[0] {
        foe.stats.max_hp = 1e8;
        foe.initial_hp = 1e8;
    }
    for count in [14, 15, 100] {
        s.max_actions = count * 3;
        let r = simulate(&s, 42).unwrap();
        let jade = state(&r, "jade");
        close(
            jade.dynamic_values[&"jade.pawn".into()],
            f64::from(count.min(99)),
        );
        assert_eq!(
            jade.modifiers.iter().any(|m| m.id.ends_with("/e2")),
            count >= 15
        );
    }
}

#[test]
fn sixth_eidolon_does_not_grant_penetration_to_untyped_team_damage() {
    let mut s = party(1);
    s.mechanics.currency_wars[0].eidolons = 6;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    let baseline = simulate(&s, 42).unwrap();
    // 同一角色携带的外来无属性效果。它仍享受队伍独立乘区。
    s.allies[0].actions[0]
        .effects
        .push(damage(100., Target::AllEnemies));
    let r = simulate(&s, 42).unwrap();
    close(
        state(&baseline, "f0").hp - state(&r, "f0").hp,
        100. * power(1, 6) * 1.06,
    );
}

#[test]
fn defeated_collector_is_replaced_on_the_next_turn() {
    let mut s = party(1);
    s.allies[1].initial_hp = 10.;
    s.allies.push(unit("reserve", 5.));
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.currency_wars[0].eidolons = 6;
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 300.;
    foe.actions = vec![action("kill", vec![damage(20., Target::EnemyLowestHp)])];
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, "front").alive);
    close(state(&r, "reserve").speed, 5.);
    assert!(!state(&r, "jade")
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/e6")));
    s.max_actions = 2;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, "reserve").speed, 55.);
    assert!(state(&r, "jade")
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/e6")));
}

#[test]
fn fourth_eidolon_ignore_defense_expires_on_the_third_turn_end() {
    let mut s = party(1);
    s.allies[0].initial_energy = 140.;
    s.mechanics.currency_wars[0].eidolons = 4;
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    // 翡翠自然回合在 62.5、125、187.5 AV。其间还有收债人回合。
    s.max_actions = 20;
    for av in [1., 63., 126., 187., 188.] {
        s.max_av = av;
        let r = simulate(&s, 3).unwrap();
        assert_eq!(
            state(&r, "jade")
                .modifiers
                .iter()
                .any(|m| m.id.ends_with("/e4")),
            av < 187.5,
            "AV {av}"
        );
    }
}

#[test]
fn scoring_prefers_a_damage_dealer_and_falls_back_after_death() {
    let mut s = party(1);
    let mut carry = unit("carry", 5.);
    carry.initial_hp = 10.;
    s.allies.push(carry);
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    let scores = [
        (
            "front".into(),
            AllyScore {
                max_skill_tag_weight: 6.,
                damage_carry: 0.,
                ..Default::default()
            },
        ),
        (
            "carry".into(),
            AllyScore {
                max_skill_tag_weight: 3.,
                damage_carry: 1.,
                ..Default::default()
            },
        ),
    ]
    .into();
    install_jade(
        &mut s,
        1,
        TeamBuild {
            scores,
            ..Default::default()
        },
    )
    .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "carry").speed, 55.);
    close(state(&r, "front").speed, 10.);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 300.;
    foe.actions = vec![action("kill", vec![damage(20., Target::EnemyLowestHp)])];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "carry").alive);
    close(state(&r, "front").speed, 60.);
}

#[test]
fn collector_charge_is_spent_only_by_a_follow_up_that_executes() {
    let mut s = collector_attack(1);
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    s.max_actions = 8;
    s.mechanics
        .dynamic_values
        .get_mut("jade")
        .unwrap()
        .insert("jade.charge".into(), 7.);
    s.waves[0][0].stats.speed = 400.;
    s.waves[0][0].actions = vec![action("wait", vec![])];
    // 收债人的攻击先将追击排队，再封锁追击。敌人空过后解除限制。
    super::block_follow_until(&mut s, "jade", BattleEvent::ActionEnd, Some("front"), "f0");
    for (av, actions, charge, damage) in [
        (24., 1, 8., 3. + 16. * power(1, 0)),
        (26., 3, 0., 3. + (16. + 60. * 1.05) * power(1, 0)),
    ] {
        s.max_av = av;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, actions);
        close(
            state(&r, "jade").dynamic_values[&"jade.charge".into()],
            charge,
        );
        close(state(&r, "f0").hp, 100000. - damage);
    }
    // 满两组时，每次实际出手分别消费八点，保留溢出。
    let mut s = party(1);
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    s.mechanics
        .dynamic_values
        .get_mut("jade")
        .unwrap()
        .insert("jade.charge".into(), 17.);
    s.max_actions = 4;
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, "jade").dynamic_values[&"jade.charge".into()], 1.);
}

#[test]
fn named_charge_survives_key_conversion_without_leaking_to_the_collector() {
    for stars in 1..=3 {
        let mut s = collector_attack(3);
        install_jade(&mut s, stars, TeamBuild::default()).unwrap();
        s.mechanics
            .dynamic_values
            .get_mut("jade")
            .unwrap()
            .insert("jade.charge".into(), 4.);
        s.mechanics
            .dynamic_values
            .entry("front".into())
            .or_default()
            .insert("jade.charge".into(), 19.);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "jade").dynamic_values[&"jade.charge".into()], 7.);
        close(
            state(&r, "front").dynamic_values[&"jade.charge".into()],
            19.,
        );
        close(state(&r, "front").hp, 980.);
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
fn front_contract_and_unassigned_branch_keep_separate_charge_and_speed() {
    use ActionKind::{Basic, Skill};
    for id in [1314, 131402] {
        let mut s = quantum_scene(
            vec![(unit("jade", 110.), Front), (unit("peer", 100.), Front)],
            3,
        );
        s.ally_skill_points.initial = 3;
        s.allies[1].actions = vec![action("hit", vec![damage(2., Target::AllEnemies)])];
        s.max_actions = 2;
        for u in &s.allies {
            s.mechanics.base_attack.insert(u.id.clone(), u.stats.attack);
            s.mechanics.base_speed.insert(u.id.clone(), u.stats.speed);
        }
        s.install_lineup_with_fixed_allies(
            &[super::build_at("jade", id, Some(0.))],
            TeamBuild::default(),
        )
        .unwrap();
        let mut a = BattleSession::new(&s, 42).unwrap();
        let _ = super::next_decision(&mut a);
        let b = a.fork().unwrap();
        let signed = super::play_steps(&s, a, &[(0, Skill, Some("peer")), (1, Basic, None)]);
        let unsigned = super::play_steps(&s, b, &[(0, Basic, Some("f0")), (1, Basic, None)]);
        close(state(&signed, "peer").speed, 130.);
        close(state(&signed, "peer").hp, 980.);
        close(state(&unsigned, "peer").speed, 100.);
        close(state(&unsigned, "peer").hp, 1000.);
        close(
            state(&signed, "jade").dynamic_values[&"jade.charge".into()],
            3.,
        );
        close(
            state(&unsigned, "jade").dynamic_values[&"jade.charge".into()],
            2.,
        );
    }
}

#[test]
fn automatic_blast_can_prefer_quantum_weakness_over_lower_hp() {
    let mut s = party(4);
    s.waves[0][1].initial_hp = 90000.;
    s.mechanics
        .natural_weaknesses
        .insert("f2".into(), vec![battle_core::elements::Element::Quantum]);
    install_jade(&mut s, 1, TeamBuild::default()).unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "f0").hp, 100000.);
    close(state(&r, "f1").hp, 90000. - 16. * power(1, 0));
    close(state(&r, "f2").hp, 100000. - 32. * power(1, 0));
    close(state(&r, "f3").hp, 100000. - 16. * power(1, 0));
}

#[test]
fn automatic_front_basic_hits_a_center_while_manual_can_target_the_edge() {
    let mut s = quantum_scene(
        vec![(unit("jade", 110.), Front), (unit("peer", 1.), Front)],
        3,
    );
    s.ally_skill_points.initial = 0;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id.clone(), u.stats.attack);
        s.mechanics.base_speed.insert(u.id.clone(), u.stats.speed);
    }
    s.install_lineup_with_fixed_allies(
        &[super::build_at("jade", 131402, Some(0.))],
        TeamBuild::default(),
    )
    .unwrap();
    let auto = simulate(&s, 42).unwrap();
    let manual = super::play(&s, &[(0, ActionKind::Basic, Some("f0"))]);
    close(super::enemy_loss(&auto, 0), 3.);
    close(super::enemy_loss(&auto, 1), 9.);
    close(super::enemy_loss(&auto, 2), 3.);
    close(super::enemy_loss(&manual, 0), 9.);
    close(super::enemy_loss(&manual, 2), 0.);
}
