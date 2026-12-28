//! 翡翠后台的手算对照。基础攻击 10，敌方防御和量子抗性均为零。
use super::quantum_scene;
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::*;

const JADE: UnitId = UnitId(0);
const FRONT: UnitId = UnitId(1);
const RESERVE: UnitId = UnitId(2);

fn install_jade(s: &mut Scenario, owner: UnitId, stars: u8, team: TeamBuild) -> Result<(), String> {
    let mut b = CharacterBuild::new(owner, 131402);
    b.stars = stars;
    let index = owner.index();
    b.eidolons = s.mechanics.currency_wars[index].eidolons;
    b.initial_energy = Some(s.allies[index].initial_energy);
    s.install_lineup_with_fixed_allies(&[b], team)
}

// 后台强度乘以全伤修正，独立星魂增幅另计。
fn power(stars: u8, rank: u8) -> f64 {
    [2., 3.2, 20.][usize::from(stars - 1)] * (1.75 + 0.05 * f64::from(rank))
}

fn jade(owner: UnitId) -> Unit {
    let mut jade = unit(owner, 100.);
    jade.actions.clear();
    jade.max_energy = 140.;
    jade
}

fn party(n: usize) -> Scenario {
    quantum_scene(vec![(jade(JADE), Back), (unit(FRONT, 10.), Front)], n)
}

/// 第三位固定队友沿用默认玩法面板，敌人从第四个位置开始编号。
fn party_with_reserve() -> Scenario {
    let mut s = quantum_scene(
        vec![
            (jade(JADE), Back),
            (unit(FRONT, 10.), Front),
            (unit(RESERVE, 5.), Front),
        ],
        1,
    );
    s.mechanics.currency_wars[RESERVE.index()] = CurrencyWarsPanel::default();
    s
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
        install_jade(&mut s, JADE, stars, TeamBuild::default()).unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, JADE).speed, speed);
        close(state(&r, FRONT).speed, borrower);
        close(state(&r, JADE).energy, 20.);
        close(state(&r, UnitId(3)).hp, 90_000. - hit * power(stars, 0));
        for id in [UnitId(2), UnitId(4)] {
            close(state(&r, id).hp, 100_000. - hit * power(stars, 0) / 2.);
        }
        close(state(&r, UnitId(5)).hp, 100_000.);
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
            install_jade(&mut s, JADE, stars, TeamBuild::default()).unwrap();
            let r = simulate(&s, 42).unwrap();
            for id in [UnitId(2), UnitId(3), UnitId(4)] {
                close(
                    state(&r, id).hp,
                    100_000. - 3. - additional * power(stars, 0),
                );
            }
            close(state(&r, FRONT).hp, after);
            close(state(&r, JADE).energy, 0.);
        }
    }
}

#[test]
fn collector_follows_team_scores_and_invalid_installations_leave_no_residue() {
    let mut s = party_with_reserve();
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
        assert!(install_jade(&mut s, JADE, stars, TeamBuild::default()).is_err());
    }
    assert_eq!(format!("{s:?}"), before);
    let mut replay = s.clone();
    let by_score = TeamBuild {
        scores: [(RESERVE, jade_score(3., 1.))].into(),
        ..Default::default()
    };
    install_jade(&mut s, JADE, 1, by_score).unwrap();
    assert!(install_jade(&mut s, JADE, 1, TeamBuild::default()).is_err());
    let mut team = TeamBuild::default();
    team.scores.insert(
        FRONT,
        AllyScore {
            damage_carry: 1.,
            max_skill_tag_weight: 3.,
            ..Default::default()
        },
    );
    install_jade(&mut replay, JADE, 1, team).unwrap();
    for (scene, front, other) in [(&s, 10., 55.), (&replay, 60., 5.)] {
        let r = simulate(scene, 7).unwrap();
        close(state(&r, FRONT).speed, front);
        close(state(&r, RESERVE).speed, other);
    }
}

#[test]
fn full_energy_cast_and_basic_do_not_ask_the_player_for_an_action() {
    let mut s = party(2);
    s.allies[0].initial_energy = 140.;
    s.max_actions = 2;
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    let mut battle = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = battle.advance().unwrap() {
        assert!(d.legal.is_empty(), "unexpected manual action {d:?}");
        let id = d.id;
        battle.submit(id, None).unwrap();
    }
    let r = battle.into_result().unwrap();
    close(state(&r, JADE).energy, 20.);
    close(
        state(&r, UnitId(2)).hp + state(&r, UnitId(3)).hp,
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
        install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
        let r = simulate(&s, 42).unwrap();
        let count = if rank == 0 { 4. } else { 3. };
        close(
            state(&r, UnitId(2)).hp,
            100_000. - count * 3. - (count * 16. + follow) * power(1, rank),
        );
        close(state(&r, JADE).energy, if rank == 0 { 0. } else { 30. });
    }
}

#[test]
fn ultimate_buffs_exactly_two_attacks_and_they_do_not_charge_themselves() {
    let mut s = collector_attack(4);
    s.allies[0].initial_energy = 140.;
    s.allies[1].stats.speed = 1000.;
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    // 终结技命中四人，之后只有收债人补充充能，追击自身被 InPursuedAttack 排除。
    let mut expected = 100_000. - 80. * power(1, 0);
    for i in 1..=3 {
        s.max_actions = 3 * i;
        let r = simulate(&s, 99).unwrap();
        let jade = state(&r, JADE);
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
        close(state(&r, UnitId(2)).hp, expected);
    }
}

#[test]
fn sixth_eidolon_gives_jade_the_contract_but_does_not_double_count_her_attack() {
    let mut s = party(2);
    s.mechanics.currency_wars[0].eidolons = 6;
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    let r = simulate(&s, 5).unwrap();
    let jade = state(&r, JADE);
    close(jade.hp, 1000.);
    close(jade.dynamic_values[&"jade.charge".into()], 3.);
    close(state(&r, FRONT).hp, 1000.);
    // 三、五魂各提供独立增幅，六魂提供量子穿透。
    close(
        state(&r, UnitId(2)).hp,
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
    install_jade(&mut front, JADE, 1, TeamBuild::default()).unwrap();
    assert!(front.allies[0]
        .actions
        .iter()
        .any(|a| a.kind == ActionKind::Skill));
    s.mechanics.ally_positions = vec![
        BattlePosition::Line { row: Back, slot: 0 },
        BattlePosition::Support,
    ];
    assert!(install_jade(&mut s, JADE, 1, TeamBuild::default()).is_err());
}

#[test]
fn catalog_strength_and_correction_apply_once() {
    for (stars, strength, base) in [(1, 200., 32.), (2, 320., 40.), (3, 2000., 320.)] {
        let mut s = party(1);
        s.mechanics.currency_wars[0].eidolons = 1;
        install_jade(&mut s, JADE, stars, TeamBuild::default()).unwrap();
        close(s.mechanics.currency_wars[0].strength(), strength);
        let r = simulate(&s, 7).unwrap();
        close(
            state(&r, UnitId(2)).hp,
            100_000. - base * strength / 100. * 1.8,
        );
    }
}

#[test]
fn v48_auto_ultimate_follows_buff_and_precedes_heal() {
    for (priority, jade_first) in [(10, false), (40, true)] {
        let mut s = party(1);
        let mut ult = action("other.ultimate", vec![damage(1., Target::AllEnemies)]);
        ult.kind = ActionKind::Ultimate;
        ult.energy_cost = 100.;
        s.allies[1].actions.push(ult);
        s.allies[1].initial_energy = 100.;
        s.allies[0].initial_energy = 140.;
        s.mechanics.ultimate_priority.insert(FRONT, priority);
        s.mechanics.larger_priority_first = false;
        install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, JADE).energy, if jade_first { 0. } else { 140. });
        close(state(&r, FRONT).energy, if jade_first { 100. } else { 0. });
    }
}

#[test]
fn manual_ultimate_can_be_declined_without_skipping_the_automatic_one() {
    let (front_id, jade_id) = (UnitId(0), UnitId(1));
    let mut s = quantum_scene(vec![(unit(front_id, 10.), Front), (jade(jade_id), Back)], 1);
    let mut ult = action("manual", vec![damage(1., Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.;
    s.allies[0].actions.push(ult);
    s.allies[0].initial_energy = 100.;
    s.allies[1].initial_energy = 140.;
    install_jade(&mut s, jade_id, 1, TeamBuild::default()).unwrap();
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
    close(state(r, jade_id).energy, 0.);
    close(state(r, front_id).energy, 100.);
    close(state(r, UnitId(2)).hp, 100_000. - 80. * power(1, 0));
}

#[test]
fn pawn_threshold_and_cap_follow_the_number_of_resolved_follow_ups() {
    let mut s = collector_attack(4);
    s.allies[1].stats.speed = 1000.;
    // 排除翡翠自然回合和满能插入，隔离追击链。
    s.allies[0].stats.speed = 1.;

    s.mechanics.currency_wars[0].eidolons = 2;
    s.max_av = 3000.;
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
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
        let jade = state(&r, JADE);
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
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    let baseline = simulate(&s, 42).unwrap();
    // 同一角色携带的外来无属性效果。它仍享受队伍独立乘区。
    s.allies[0].actions[0]
        .effects
        .push(damage(100., Target::AllEnemies));
    let r = simulate(&s, 42).unwrap();
    close(
        state(&baseline, UnitId(2)).hp - state(&r, UnitId(2)).hp,
        100. * power(1, 6) * 1.06,
    );
}

#[test]
fn defeated_collector_is_replaced_on_the_next_turn() {
    let mut s = party_with_reserve();
    s.allies[1].initial_hp = 10.;
    s.mechanics.currency_wars[0].eidolons = 6;
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 300.;
    foe.actions = vec![action("kill", vec![damage(20., Target::EnemyLowestHp)])];
    let team = TeamBuild {
        scores: [(FRONT, jade_score(6., 1.))].into(),
        ..Default::default()
    };
    install_jade(&mut s, JADE, 1, team).unwrap();
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, FRONT).alive);
    close(state(&r, RESERVE).speed, 5.);
    assert!(!state(&r, JADE)
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/e6")));
    s.max_actions = 2;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, RESERVE).speed, 55.);
    assert!(state(&r, JADE)
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/e6")));
}

#[test]
fn fourth_eidolon_ignore_defense_expires_on_the_third_turn_end() {
    let mut s = party(1);
    s.allies[0].initial_energy = 140.;
    s.mechanics.currency_wars[0].eidolons = 4;
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    // 翡翠自然回合在 62.5、125、187.5 AV。其间还有收债人回合。
    s.max_actions = 20;
    for av in [1., 63., 126., 187., 188.] {
        s.max_av = av;
        let r = simulate(&s, 3).unwrap();
        assert_eq!(
            state(&r, JADE)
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
    let mut s = party_with_reserve();
    s.allies[RESERVE.index()].initial_hp = 10.;
    let scores = [
        (
            FRONT,
            AllyScore {
                max_skill_tag_weight: 6.,
                damage_carry: 0.,
                ..Default::default()
            },
        ),
        (
            RESERVE,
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
        JADE,
        1,
        TeamBuild {
            scores,
            ..Default::default()
        },
    )
    .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, RESERVE).speed, 55.);
    close(state(&r, FRONT).speed, 10.);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 300.;
    foe.actions = vec![action("kill", vec![damage(20., Target::EnemyLowestHp)])];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, RESERVE).alive);
    close(state(&r, FRONT).speed, 60.);
}

#[test]
fn collector_charge_is_spent_only_by_a_follow_up_that_executes() {
    let mut s = collector_attack(1);
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    s.max_actions = 8;
    s.mechanics
        .dynamic_values
        .get_mut(&JADE)
        .unwrap()
        .insert("jade.charge".into(), 7.);
    s.waves[0][0].stats.speed = 400.;
    s.waves[0][0].actions = vec![action("wait", vec![])];
    // 收债人的攻击先将追击排队，再封锁追击。敌人空过后解除限制。
    super::block_follow_until(&mut s, JADE, BattleEvent::ActionEnd, Some(FRONT), UnitId(2));
    for (av, actions, charge, damage) in [
        (24., 1, 8., 3. + 16. * power(1, 0)),
        (26., 3, 0., 3. + (16. + 60. * 1.05) * power(1, 0)),
    ] {
        s.max_av = av;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, actions);
        close(
            state(&r, JADE).dynamic_values[&"jade.charge".into()],
            charge,
        );
        close(state(&r, UnitId(2)).hp, 100000. - damage);
    }
    // 满两组时，每次实际出手分别消费八点，保留溢出。
    let mut s = party(1);
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    s.mechanics
        .dynamic_values
        .get_mut(&JADE)
        .unwrap()
        .insert("jade.charge".into(), 17.);
    s.max_actions = 4;
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, JADE).dynamic_values[&"jade.charge".into()], 1.);
}

#[test]
fn named_charge_survives_key_conversion_without_leaking_to_the_collector() {
    for stars in 1..=3 {
        let mut s = collector_attack(3);
        install_jade(&mut s, JADE, stars, TeamBuild::default()).unwrap();
        s.mechanics
            .dynamic_values
            .get_mut(&JADE)
            .unwrap()
            .insert("jade.charge".into(), 4.);
        s.mechanics
            .dynamic_values
            .entry(FRONT)
            .or_default()
            .insert("jade.charge".into(), 19.);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, JADE).dynamic_values[&"jade.charge".into()], 7.);
        close(state(&r, FRONT).dynamic_values[&"jade.charge".into()], 19.);
        close(state(&r, FRONT).hp, 980.);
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
            vec![(unit(JADE, 110.), Front), (unit(UnitId(1), 100.), Front)],
            3,
        );
        s.ally_skill_points.initial = 3;
        s.allies[1].actions = vec![action("hit", vec![damage(2., Target::AllEnemies)])];
        s.max_actions = 2;
        for u in &s.allies {
            s.mechanics.base_attack.insert(u.id, u.stats.attack);
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
        }
        s.install_lineup_with_fixed_allies(
            &[super::build_at(JADE, id, Some(0.))],
            TeamBuild::default(),
        )
        .unwrap();
        let mut a = BattleSession::new(&s, 42).unwrap();
        let _ = super::next_decision(&mut a);
        let b = a.fork().unwrap();
        let signed = super::play_steps(&s, a, &[(0, Skill, Some(UnitId(1))), (1, Basic, None)]);
        let unsigned = super::play_steps(&s, b, &[(0, Basic, Some(UnitId(2))), (1, Basic, None)]);
        close(state(&signed, UnitId(1)).speed, 130.);
        close(state(&signed, UnitId(1)).hp, 980.);
        close(state(&unsigned, UnitId(1)).speed, 100.);
        close(state(&unsigned, UnitId(1)).hp, 1000.);
        close(
            state(&signed, JADE).dynamic_values[&"jade.charge".into()],
            3.,
        );
        close(
            state(&unsigned, JADE).dynamic_values[&"jade.charge".into()],
            2.,
        );
    }
}

fn scoring_party(row: BattleRow, eidolons: u8, team: TeamBuild) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (jade(JADE), row),
            (unit(FRONT, 10.), Front),
            (unit(RESERVE, 5.), Front),
        ],
        1,
    );
    s.ally_skill_points.initial = 3;
    // 攻击力不参与 SourceMaxSkillTagWeight 同分比较。
    s.allies[1].stats.attack = 900.;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    let mut build = super::build_at(JADE, 131402, Some(0.));
    build.eidolons = eidolons;
    s.install_lineup_with_fixed_allies(&[build], team).unwrap();
    s
}

fn jade_score(tag: f64, damage_carry: f64) -> AllyScore {
    AllyScore {
        max_skill_tag_weight: tag,
        damage_carry,
        ..Default::default()
    }
}

#[test]
fn front_and_back_contracts_compare_independent_random_bonuses() {
    for row in [Front, Back] {
        for (gap, expected) in [(0., 90..165), (0.05, 12..57), (0.11, 0..1)] {
            // 低输出组基础分为 0.1 + 标签 × 590 / 600。
            // 分差 0.05 时，较低分胜出的概率约为 (1 - 0.5)^2 / 2。
            let s = scoring_party(
                row,
                0,
                TeamBuild {
                    scores: [
                        (FRONT, jade_score(0., 0.)),
                        (RESERVE, jade_score(gap * 600. / 590., 0.)),
                    ]
                    .into(),
                    ..Default::default()
                },
            );
            let mut first = 0;
            for seed in 0..256 {
                let r = simulate(&s, seed).unwrap();
                let front = state(&r, FRONT).speed > 10.;
                assert_ne!(front, state(&r, RESERVE).speed > 5.);
                first += usize::from(front);
            }
            assert!(
                expected.contains(&first),
                "{row:?}, gap {gap}, first {first}"
            );
        }
    }
}

#[test]
fn self_penalty_and_e6_fixed_score_do_not_limit_manual_contracts() {
    for eid in [0, 6] {
        let s = scoring_party(
            Front,
            eid,
            TeamBuild {
                scores: [
                    (JADE, jade_score(6., 1.)),
                    (FRONT, jade_score(0., 0.)),
                    (RESERVE, jade_score(0., 0.)),
                ]
                .into(),
                ..Default::default()
            },
        );
        // 零魂本人约 0.6 分，高于两名队友的上限。六魂本人固定 0.01 分。
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            state(&r, FRONT).speed > 10. || state(&r, RESERVE).speed > 5.,
            eid == 6
        );
        let other = super::play(&s, &[(0, ActionKind::Skill, Some(RESERVE))]);
        close(state(&other, RESERVE).speed, 35.);
        let own = super::play(&s, &[(0, ActionKind::Skill, Some(JADE))]);
        close(state(&own, FRONT).speed, 10.);
        close(state(&own, RESERVE).speed, 5.);
    }
}

#[test]
fn contract_precheck_reserves_points_only_when_required() {
    use AutoTag::*;
    for (tag, points, hp, signed) in [
        (HealingSkill, 1, 499., false),
        (HealingSkill, 1, 500., true),
        (HealingSkill, 2, 100., true),
        (AlwaysNeedsPoint, 1, 1000., false),
        (AlwaysNeedsPoint, 2, 1000., true),
        (AdvancedReserve, 6, 1000., false),
        (AdvancedReserve, 7, 1000., true),
    ] {
        let mut s = scoring_party(Front, 0, TeamBuild::default());
        s.ally_skill_points.maximum = 7;
        s.ally_skill_points.initial = points;
        s.allies[2].initial_hp = hp;
        s.mechanics
            .auto_profiles
            .entry(FRONT)
            .or_default()
            .tags
            .insert(tag);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            r.ally_skill_points,
            if signed { points - 1 } else { points + 1 },
            "{tag:?} {points} {hp}"
        );
        let manual = super::play(&s, &[(0, ActionKind::Skill, Some(RESERVE))]);
        assert_eq!(manual.ally_skill_points, points - 1);
        close(state(&manual, RESERVE).speed, 35.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_checks_the_reachable_contract_scores_and_skips_manual_draws() {
    use super::replay_skill_target as run;
    let s = scoring_party(
        Front,
        0,
        TeamBuild {
            scores: [(FRONT, jade_score(0., 0.)), (RESERVE, jade_score(0.05, 0.))].into(),
            ..Default::default()
        },
    );
    run(&s, None, Some(1)).unwrap();
    run(&s, None, Some(2)).unwrap();
    assert!(run(&s, None, Some(0)).is_err());
    assert!(run(&s, None, None).is_err());
    run(&s, Some(0), None).unwrap();
    let clear = scoring_party(
        Front,
        0,
        TeamBuild {
            scores: [(FRONT, jade_score(2., 1.))].into(),
            ..Default::default()
        },
    );
    run(&clear, None, None).unwrap();
    assert!(run(&clear, None, Some(1)).is_err());
}

#[test]
fn an_active_matrix_releases_the_last_skill_point_for_jade() {
    for technique in [false, true] {
        let mut s = quantum_scene(vec![(jade(JADE), Front), (unit(FRONT, 10.), Front)], 1);
        s.ally_skill_points.initial = 1;
        let mut fu_xuan = super::build_at(FRONT, 120802, Some(0.));
        fu_xuan.technique = technique;
        s.install_lineup(
            &[super::build_at(JADE, 131402, Some(0.)), fu_xuan],
            TeamBuild::default(),
        )
        .unwrap();
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, if technique { 0 } else { 2 });
        close(state(&r, FRONT).speed, if technique { 40. } else { 10. });
    }
}

#[test]
fn automatic_blast_can_prefer_quantum_weakness_over_lower_hp() {
    let mut s = party(4);
    s.waves[0][1].initial_hp = 90000.;
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(4), vec![battle_core::elements::Element::Quantum]);
    install_jade(&mut s, JADE, 1, TeamBuild::default()).unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 100000.);
    close(state(&r, UnitId(3)).hp, 90000. - 16. * power(1, 0));
    close(state(&r, UnitId(4)).hp, 100000. - 32. * power(1, 0));
    close(state(&r, UnitId(5)).hp, 100000. - 16. * power(1, 0));
}

#[test]
fn automatic_front_basic_hits_a_center_while_manual_can_target_the_edge() {
    let mut s = quantum_scene(
        vec![(unit(JADE, 110.), Front), (unit(UnitId(1), 1.), Front)],
        3,
    );
    s.ally_skill_points.initial = 0;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s.install_lineup_with_fixed_allies(
        &[super::build_at(JADE, 131402, Some(0.))],
        TeamBuild::default(),
    )
    .unwrap();
    let auto = simulate(&s, 42).unwrap();
    let manual = super::play(&s, &[(0, ActionKind::Basic, Some(UnitId(2)))]);
    close(super::enemy_loss(&auto, 0), 3.);
    close(super::enemy_loss(&auto, 1), 9.);
    close(super::enemy_loss(&auto, 2), 3.);
    close(super::enemy_loss(&manual, 0), 9.);
    close(super::enemy_loss(&manual, 2), 0.);
}

#[test]
fn front_and_back_apply_the_collector_band_only_to_jades_score() {
    for row in [Front, Back] {
        for carry in [2., 11., 20., 40., 50., 60., 80., 100., 200.] {
            let t = TeamBuild {
                scores: [
                    (FRONT, jade_score(1., carry)),
                    (RESERVE, jade_score(6., 0.5)),
                ]
                .into(),
                ..Default::default()
            };
            let s = scoring_party(row, 0, t);
            let r = simulate(&s, 47).unwrap();
            assert!(state(&r, FRONT).speed > 10.);
            close(state(&r, RESERVE).speed, 5.);
        }
    }
}
