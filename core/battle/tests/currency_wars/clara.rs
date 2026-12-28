//! 克拉拉。攻击力 10，关闭暴击与幸运一击。三个敌人中仅中间敌人行动。
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use BattleRow::{Back, Front};
fn build(id: u32) -> CharacterBuild {
    super::build_at(UnitId(0), id, Some(0.))
}
fn scene(b: CharacterBuild, row: BattleRow) -> Scenario {
    configured(b, row, &[])
}
fn configured(b: CharacterBuild, row: BattleRow, upgrades: &[u32]) -> Scenario {
    let mut s = super::quantum_scene(
        vec![(unit(UnitId(0), 100.), row), (unit(UnitId(1), 1.), Front)],
        3,
    );
    if b.id == 1107 {
        s.mechanics.currency_wars.clear();
    }
    let mut team = TeamBuild::default();
    team.svarog.enhancements = upgrades.to_vec();
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    s
}
fn cast_skill(s: &Scenario, row: BattleRow) -> BattleResult {
    if row == Front {
        manual_skill(s)
    } else {
        super::play(s, &[])
    }
}
fn manual_skill(s: &Scenario) -> BattleResult {
    super::play(s, &[(0, ActionKind::Skill, None)])
}
fn slot(slot: usize) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot { row: Front, slot },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(10., Target::ContextTarget)],
    }
}
fn attack(s: &mut Scenario, effects: Vec<Effect>) {
    let f = &mut s.waves[0][1];
    f.stats.speed = 200.;
    f.actions = vec![action("incoming", effects)];
    s.max_actions = 50;
    s.max_av = 60.;
}
fn losses(r: &BattleResult, expected: [f64; 3]) {
    for (i, x) in expected.into_iter().enumerate() {
        close(state(r, UnitId(2 + i)).hp, 100000. - x);
    }
}
#[test]
fn base_basic_and_skill_use_distinct_targets_and_skill_points() {
    let mut s = scene(build(1107), Front);
    let r = simulate(&s, 42).unwrap();
    close(
        (0..3).map(|i| 100000. - state(&r, UnitId(2 + i)).hp).sum(),
        10.,
    );
    assert_eq!(r.ally_skill_points, 1);
    close(state(&r, UnitId(0)).energy, 20.);
    s.ally_skill_points.initial = 1;
    let r = manual_skill(&s);
    losses(&r, [12.; 3]);
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, UnitId(0)).energy, 30.);
}
#[test]
fn aoe_with_three_hits_triggers_one_counter_at_the_actual_attacker() {
    let mut s = scene(build(1107), Front);
    attack(&mut s, vec![damage(10., Target::AllEnemies); 3]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 973.);
    close(state(&r, UnitId(1)).hp, 970.);
    assert_eq!(r.actions, 2);
    losses(&r, [0., 16., 0.]);
}
#[test]
fn only_enhanced_counter_protects_an_ally_and_splashes() {
    for full in [false, true] {
        let mut b = build(1107);
        if full {
            b.initial_energy = Some(110.);
        }
        let mut s = scene(b, Front);
        attack(&mut s, vec![slot(1)]);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 990.);
        close(state(&r, UnitId(0)).hp, 1000.);
        losses(&r, if full { [16., 32., 16.] } else { [0.; 3] });
    }
}
#[test]
fn enhanced_counter_spends_one_charge_per_attack_and_resumes_personal_counters() {
    let mut b = build(1107);
    b.initial_energy = Some(110.);
    let mut s = scene(b, Front);
    attack(
        &mut s,
        vec![
            Effect::AttackInstance {
                effects: vec![damage(10., Target::AllEnemies); 2]
            };
            3
        ],
    );
    let r = simulate(&s, 42).unwrap();
    losses(&r, [32., 80., 32.]);
}
#[test]
fn skill_repeats_marked_damage_only_with_first_eidolon() {
    for rank in [0, 1] {
        let mut b = build(1107);
        b.eidolons = rank;
        let mut s = scene(b, Front);
        attack(&mut s, vec![damage(1., Target::AllEnemies)]);
        s.waves[0][1].stats.speed = 110.;
        s.waves[0][1].actions[0].energy_cost = 1.;
        s.waves[0][1].initial_energy = 1.;
        s.waves[0][1].actions.push(idle());
        s.ally_skill_points.initial = 4;
        s.max_av = 201.;
        losses(
            &simulate(&s, 42).unwrap(),
            [24., if rank == 1 { 64. } else { 52. }, 24.],
        );
    }
}
#[test]
fn front_skill_fires_four_salvos_at_each_star() {
    for (stars, power, ratio) in [(1, 2., 0.8), (2, 3.2, 1.), (3, 20., 8.)] {
        let mut b = build(110702);
        b.stars = stars;
        let mut s = scene(b, Front);
        s.ally_skill_points.initial = 1;
        losses(&manual_skill(&s), [10. * 4. * ratio * power * 3.25; 3]);
    }
}

#[test]
fn back_missiles_are_automatic_and_sp_free_at_all_stars() {
    for (stars, speed, power, ratio) in
        [(1, 160., 2., 1.6), (2, 200., 3.2, 2.), (3, 240., 20., 16.)]
    {
        let mut b = build(110702);
        b.stars = stars;
        let s = scene(b, Back);
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 10000. / speed);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, UnitId(0)).energy, 30.);
        losses(&r, [10. * 4. * ratio * power * 3.25; 3]);
    }
}
#[test]
fn one_ally_attack_instance_consumes_one_of_three_front_or_four_back_charges() {
    for (row, count, damage_per_counter) in [(Front, 3., 390.), (Back, 4., 1560.)] {
        let mut b = build(110702);
        b.initial_energy = Some(110.);
        let mut s = scene(b, row);
        let index = if row == Front { 1 } else { 0 };
        attack(
            &mut s,
            vec![
                Effect::AttackInstance {
                    effects: vec![slot(index), slot(index)]
                };
                5
            ],
        );
        let r = simulate(&s, 42).unwrap();
        let sum = count * damage_per_counter;
        losses(&r, [sum / 2., sum, sum / 2.]);
    }
}
#[test]
fn back_without_ultimate_cannot_counter_and_rank_four_protects_the_front() {
    for rank in [0, 3, 4, 5] {
        let mut b = build(110702);
        b.eidolons = rank;
        let mut s = scene(b, Back);
        attack(&mut s, vec![damage(10., Target::AllEnemies)]);
        let r = simulate(&s, 42).unwrap();
        losses(&r, [0.; 3]);
        close(state(&r, UnitId(1)).hp, if rank >= 4 { 991. } else { 990. });
    }
}
#[test]
fn back_sixth_eidolon_adds_two_counters() {
    for (rank, charges) in [(5, 4), (6, 6)] {
        let mut b = build(110702);
        b.eidolons = rank;
        b.initial_energy = Some(110.);
        let mut s = scene(b, Back);
        attack(
            &mut s,
            vec![
                Effect::AttackInstance {
                    effects: vec![damage(1., Target::AllEnemies)]
                };
                7
            ],
        );
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2 + charges);
    }
}
#[test]
fn technique_increases_taunt_relative_to_the_starting_weight() {
    let mut b = build(1107);
    b.technique = true;
    let mut s = scene(b, Front);
    attack(&mut s, vec![damage(1., Target::EnemyRandomTaunt)]);
    s.allies[0].stats.taunt = 2.;
    s.allies[1].stats.taunt = 10.;
    let mut reference = scene(build(1107), Front);
    attack(&mut reference, vec![damage(1., Target::EnemyRandomTaunt)]);
    reference.allies[0].stats.taunt = 12.;
    reference.allies[1].stats.taunt = 10.;
    let mut hits = 0;
    for seed in 0..64 {
        let hit = |s: &Scenario| state(&simulate(s, seed).unwrap(), UnitId(0)).hp < 1000.;
        assert_eq!(hit(&s), hit(&reference));
        hits += usize::from(hit(&s));
    }
    assert!((1..64).contains(&hits));
}
#[test]
fn killing_a_boss_bar_with_a_counter_does_not_defeat_the_attacker() {
    let mut s = scene(build(1107), Front);
    attack(&mut s, vec![damage(1., Target::AllEnemies)]);
    s.waves[0][1].initial_hp = 10.;
    s.mechanics.enemy_phases.insert(
        UnitId(3),
        vec![EnemyPhase {
            max_hp: 3000.,
            ..Default::default()
        }],
    );
    let r = simulate(&s, 42).unwrap();
    let boss = state(&r, UnitId(3));
    assert_eq!(boss.phase, 2);
    close(boss.hp, 3000.);
    assert_eq!(r.actions, 2);
}

#[test]
fn unknown_or_repeated_unique_modifications_do_not_leave_a_partial_kit() {
    for upgrades in [vec![1234], vec![1001, 1001], vec![5001, 5001]] {
        let mut s = super::quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 1);
        let before = format!("{s:?}");
        let mut team = TeamBuild::default();
        team.svarog.enhancements = upgrades;
        assert!(s
            .install_lineup_with_fixed_allies(&[build(110702)], team)
            .is_err());
        assert_eq!(before, format!("{s:?}"));
    }
}
#[test]
fn modifications_do_not_leak_into_base_clara() {
    let mut s = configured(build(1107), Front, &[1001, 2001, 3001, 4001]);
    s.ally_skill_points.initial = 1;
    let r = manual_skill(&s);
    losses(&r, [12.; 3]);
    close(r.elapsed_av, 100.);
}
#[test]
fn each_repeatable_upgrade_increases_both_strength_and_personal_damage() {
    for row in [Front, Back] {
        let mut s = configured(build(110702), row, &[4001, 4001]);
        let p = &s.mechanics.currency_wars[0];
        close(p.damage_bonus, 0.12);
        close(p.front.bonus, 0.2);
        close(p.back.bonus, 0.2);
        s.ally_skill_points.initial = 1;
        let r = cast_skill(&s, row);
        losses(&r, [if row == Front { 208. } else { 416. } * 1.2 * 1.12; 3]);
    }
}
fn count_damage(s: &mut Scenario) {
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(1)),
        subject: Some(EventId::Unit(UnitId(0))),
        event: BattleEvent::DamageResolved,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    });
}
#[test]
fn missile_levels_replace_the_previous_salvo_size() {
    for row in [Front, Back] {
        for (count, shots) in [(0, 4), (1, 10), (2, 16), (3, 28)] {
            let mut s = configured(build(110702), row, &[2001, 2002, 2003][..count]);
            count_damage(&mut s);
            s.ally_skill_points.initial = 1;
            let r = cast_skill(&s, row);
            close(state(&r, UnitId(1)).energy, f64::from(3 * shots));
        }
    }
}
#[test]
fn extra_counter_energy_and_counter_bonus_apply_without_changing_the_number_of_hits() {
    let run = |mods: &[u32]| {
        let mut s = configured(build(110702), Front, mods);
        attack(&mut s, vec![damage(5., Target::AllEnemies)]);
        simulate(&s, 42).unwrap()
    };
    let plain = run(&[]);
    let boosted = run(&[1001, 1002, 1006]);
    close(
        state(&boosted, UnitId(0)).energy - state(&plain, UnitId(0)).energy,
        6.,
    );
    losses(&plain, [0., 195., 0.]);
    losses(&boosted, [0., 195. * 1.18 * 1.8, 0.]);
}
#[test]
fn snap_advances_front_and_creates_a_clock_only_at_level_two() {
    for (mods, speed) in [
        (vec![3001], None),
        (vec![3001, 3002], Some(160.)),
        (vec![3001, 3002, 3008], Some(208.)),
    ] {
        let mut s = configured(build(110702), Front, &mods);
        s.allies[0].stats.speed = 400.;
        s.ally_skill_points.initial = 1;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 22.);
        assert_eq!(r.summon_axes.len(), usize::from(speed.is_some()));
        if let Some(speed) = speed {
            close(r.summon_axes[0].speed, speed);
        }
    }
}
#[cfg(feature = "diagnostics")]
#[test]
fn saved_party_replays_without_access_to_modification_choices() {
    for row in [Front, Back] {
        let s = configured(build(110702), row, &[1001, 2001, 3001, 3002, 4001]);
        let data = serde_json::to_vec(&s).unwrap();
        let copy = battle_core::diagnostics::ScenarioFile::from_slice(&data).unwrap();
        let run = |scene| serde_json::to_value(simulate(scene, 42).unwrap()).unwrap();
        assert_eq!(run(&s), run(&copy.battle));
    }
}

#[test]
fn extra_skill_after_ultimate_or_snap_fires_without_a_primary_or_sp() {
    for row in [Front, Back] {
        for from_snap in [false, true] {
            let mut b = build(110702);
            if !from_snap {
                b.initial_energy = Some(110.);
            }
            let mut s = configured(b, row, if from_snap { &[3001, 2006] } else { &[2004] });
            count_damage(&mut s);
            s.max_actions = 10;
            s.max_av = 1.;
            let r = simulate(&s, 42).unwrap();
            close(state(&r, UnitId(1)).energy, 12.);
            assert_eq!(r.ally_skill_points, 0);
            assert_eq!(r.actions, if from_snap { 1 } else { 2 });
        }
    }
}
#[test]
fn elite_upgrade_is_per_target_and_includes_multi_phase_bosses() {
    for row in [Front, Back] {
        let mut s = configured(build(110702), row, &[1004]);
        s.mechanics.elite_enemies.insert(UnitId(3));
        s.mechanics.enemy_phases.insert(
            UnitId(4),
            vec![EnemyPhase {
                max_hp: 3000.,
                ..Default::default()
            }],
        );
        s.ally_skill_points.initial = 1;
        let r = cast_skill(&s, row);
        let damage = if row == Front { 208. } else { 416. } * 1.06;
        losses(&r, [damage, damage * 1.6, damage * 1.6]);
    }
}

#[test]
fn cleanse_roll_precedes_the_first_hit_and_removes_only_the_latest_debuff() {
    let mut b = build(1107);
    b.traces.b1 = true;
    let mut s = scene(b, Front);
    let old = timed_status(
        &mut s,
        "old",
        StatusKind::Debuff,
        3,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let latest = timed_status(
        &mut s,
        "latest",
        StatusKind::Debuff,
        3,
        &[battle_core::modifiers::Property::Vulnerability],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::BattleStart,
        owner: EventId::Unit(UnitId(0)),
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![old, latest],
    });
    attack(&mut s, vec![damage(10., Target::AllEnemies); 3]);
    let mut cleansed = 0;
    for seed in 0..32 {
        let r = simulate(&s, seed).unwrap();
        let c = state(&r, UnitId(0));
        assert!(
            c.modifiers.iter().any(|m| m.id == "cw/status/old"),
            "seed {seed}: {c:?}"
        );
        if c.modifiers.iter().any(|m| m.id == "cw/status/latest") {
            close(c.hp, 946.);
        } else {
            cleansed += 1;
            close(c.hp, 973.);
        }
    }
    assert!((1..32).contains(&cleansed));
}
#[test]
fn ultimate_attack_boost_and_counter_trace_apply_to_the_enhanced_hit() {
    let mut b = build(1107);
    b.eidolons = 2;
    b.traces.b3 = true;
    b.initial_energy = Some(110.);
    let mut s = scene(b, Front);
    attack(&mut s, vec![damage(10., Target::AllEnemies)]);
    let r = simulate(&s, 42).unwrap();
    losses(&r, [16. * 1.3 * 1.3, 32. * 1.3 * 1.3, 16. * 1.3 * 1.3]);
    close(state(&r, UnitId(0)).hp, 1000. - 10. * 0.9 * 0.75);
}
#[test]
fn fourth_eidolon_reduces_subsequent_attacks_until_claras_next_turn() {
    let mut b = build(1107);
    b.eidolons = 4;
    let mut s = scene(b, Front);
    attack(
        &mut s,
        vec![
            Effect::AttackInstance {
                effects: vec![damage(10., Target::AllEnemies)]
            };
            2
        ],
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 1000. - 9. - 9. * 0.7);
    close(state(&r, UnitId(1)).hp, 980.);
}
#[test]
fn sixth_eidolon_can_counter_an_ally_attack_without_ultimate() {
    let mut b = build(1107);
    b.eidolons = 6;
    let mut s = scene(b, Front);
    attack(&mut s, vec![slot(1)]);
    let mut n = 0;
    for seed in 0..32 {
        let r = simulate(&s, seed).unwrap();
        let f = state(&r, UnitId(3));
        assert!(f.modifiers.iter().any(|m| m.id == "clara.mark"));
        if r.actions == 2 {
            n += 1;
            losses(&r, [0., 17.6, 0.]);
        } else {
            losses(&r, [0.; 3]);
        }
    }
    assert!((1..32).contains(&n));
}
#[test]
fn ultra_upgrades_missile_and_counter_modules_on_both_rows() {
    for row in [Front, Back] {
        let mut s = configured(build(110702), row, &[2001, 5001]);
        s.ally_skill_points.initial = 1;
        count_damage(&mut s);
        let r = cast_skill(&s, row);
        close(state(&r, UnitId(1)).energy, 48.);
        let mut b = build(110702);
        b.initial_energy = Some(110.);
        let mut s = configured(b, row, &[1001, 1006, 5001]);
        attack(&mut s, vec![damage(1., Target::AllEnemies)]);
        let r = simulate(&s, 42).unwrap();
        let total = 390. * 1.18 * if row == Front { 5. } else { 8. };
        losses(&r, [total / 2., total, total / 2.]);
    }
}

#[test]
fn beetle_spends_one_charge_for_a_whole_attack_and_protects_one_front_character() {
    let mut s = configured(build(110702), Back, &[3001, 3005]);
    attack(
        &mut s,
        vec![
            Effect::AttackInstance {
                effects: vec![damage(20., Target::AllEnemies); 3]
            };
            2
        ],
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 940.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"svarog.beetle.charge".into()],
        0.,
    );
    assert!(r.summon_axes.iter().any(|a| a.speed == 160.));
    close(s.mechanics.currency_wars[0].damage_bonus, 0.12);
}
#[test]
fn hound_acts_before_its_natural_turn_at_half_health() {
    let mut s = configured(build(110702), Back, &[3001, 3006]);
    attack(&mut s, vec![damage(500., Target::AllEnemies)]);
    s.waves[0][1].stats.speed = 400.;
    s.max_av = 26.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 700.);
    // 合成的全体攻击同时命中后台，战犬仅治疗前台。
    close(state(&r, UnitId(0)).hp, 500.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"svarog.hound.charge".into()],
        0.,
    );

    let hound = s
        .mechanics
        .traditional_summons
        .iter()
        .find(|summon| summon.action.id == "svarog.hound")
        .unwrap();
    assert_eq!(hound.owner, UnitId(0));
    let mut listeners = s.mechanics.triggers.iter_mut().filter(|t| {
        t.owner == EventId::Axis(hound.id.clone()) && t.event == BattleEvent::FrontCharacterHpLost
    });
    let listener = listeners.next().unwrap();
    assert!(listeners.next().is_none());
    assert_eq!(listener.uses, 0);
    assert!(listener.expires_on.is_none());
    // 战斗开始时让猎犬的拉条监听到期。克拉拉的开场充能仍然执行。
    listener.expires_on = Some(BattleEvent::BattleStart);
    listener.duration = 1;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 500.);
    assert!(state(&r, UnitId(0)).dynamic_values[&"svarog.hound.charge".into()] > 0.);
}
#[test]
fn hands_detonate_once_each_using_enemy_max_hp_without_clara_bonuses() {
    for (av, loss) in [(1., 5000.), (51., 10000.), (101., 10000.)] {
        let mut s = configured(build(110702), Front, &[3007]);
        s.allies[0].stats.speed = 1.;
        s.max_actions = 20;
        s.max_av = av;
        let r = simulate(&s, 42).unwrap();
        close(
            (0..3).map(|i| 100000. - state(&r, UnitId(2 + i)).hp).sum(),
            loss,
        );
    }
}
#[test]
fn emergency_snap_cleanses_front_and_requests_just_one_more_free_skill() {
    let mut s = configured(build(110702), Back, &[3001, 3009, 2006]);
    let stun = restrict_turn(&mut s, "held", Permission::Action, Target::SelfUnit, None);
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(1)),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![stun],
    });
    attack(
        &mut s,
        vec![
            damage(710., Target::AllEnemies),
            damage(1., Target::AllEnemies),
        ],
    );
    s.waves[0][1].stats.speed = 400.;
    s.max_av = 26.;
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("/held")));
    close(state(&r, UnitId(0)).energy, 60.);
}

#[test]
fn counter_shadows_splash_from_each_neighbor_back_to_the_center() {
    for row in [Front, Back] {
        let mut b = build(110702);
        b.initial_energy = Some(110.);
        let mut s = configured(b, row, &[1001, 1002, 1003]);
        attack(&mut s, vec![damage(1., Target::AllEnemies)]);
        let r = simulate(&s, 42).unwrap();
        let factor = 10. * 2. * 3.25 * 1.18 * if row == Front { 2.2 } else { 5.2 };
        losses(&r, [6. * factor, 10.5 * factor, 6. * factor]);
    }
}
#[test]
fn lucky_counter_grows_once_per_counter_and_not_per_victim() {
    for row in [Front, Back] {
        let mut b = build(110702);
        b.initial_energy = Some(110.);
        let mut s = configured(b, row, &[1005]);
        s.mechanics.currency_wars[0].lucky_hit_rate = 1.;
        attack(
            &mut s,
            vec![
                Effect::AttackInstance {
                    effects: vec![damage(1., Target::AllEnemies)]
                };
                2
            ],
        );
        let r = simulate(&s, 42).unwrap();
        let sum = if row == Front { 390. } else { 1560. } * 1.06 * (2.02 + 2.04);
        losses(&r, [sum / 2., sum, sum / 2.]);
    }
}
#[test]
fn missiles_apply_defense_reduction_once_per_cast_up_to_the_cap() {
    for row in [Front, Back] {
        let mut s = configured(build(110702), row, &[2005]);
        s.ally_skill_points.initial = 5;
        for (actions, stacks) in [(1, 1), (2, 2), (4, 3)] {
            s.max_actions = actions;
            let r = simulate(&s, 42).unwrap();
            for id in [UnitId(2), UnitId(3), UnitId(4)] {
                let f = state(&r, id);
                assert_eq!(
                    f.modifiers
                        .iter()
                        .find(|m| m.id.ends_with(".defense"))
                        .unwrap()
                        .stacks,
                    stacks
                );
            }
        }
    }
}
#[test]
fn snap_summon_recasts_the_owners_skill_on_its_own_turn() {
    for row in [Front, Back] {
        let mut s = configured(build(110702), row, &[3001, 3002, 2006]);
        s.allies[0].stats.speed = 10.;
        s.max_actions = 10;
        s.max_av = 63.;
        count_damage(&mut s);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).energy, 24.);
        assert_eq!(r.ally_skill_points, 0);
        close(state(&r, UnitId(0)).energy, 60.);
    }
}
#[test]
fn repeated_snap_recharges_beetle_only_twice() {
    let mut s = configured(build(110702), Back, &[3001, 3005]);
    s.allies[0].stats.speed = 10.;
    s.max_actions = 20;
    s.max_av = 255.;
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, UnitId(0)).dynamic_values[&"svarog.beetle.charge".into()],
        3.,
    );
}

#[test]
fn beetle_protects_the_lower_health_ally_even_if_an_area_attack_visits_clara_first() {
    for grouped in [false, true] {
        let mut s = configured(build(110702), Front, &[3005]);
        s.allies[1].initial_hp = 400.;
        let hit = if grouped {
            Effect::WithTargets {
                selection: TargetSelection::new(TargetSide::Opposing),
                effects: vec![damage(100., Target::ContextTarget)],
            }
        } else {
            damage(100., Target::AllEnemies)
        };
        attack(&mut s, vec![hit]);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 400.);
        close(state(&r, UnitId(0)).hp, 910.);
    }
}
#[test]
fn marked_missiles_double_damage_only_against_the_attacker() {
    for row in [Front, Back] {
        let mut b = build(110702);
        b.initial_energy = Some(110.);
        let mut s = configured(b, row, &[2001]);
        attack(&mut s, vec![damage(1., Target::AllEnemies)]);
        s.ally_skill_points.initial = 1;
        s.waves[0][1].stats.speed = 190.;
        let before = simulate(&s, 42).unwrap();
        s.max_av = 101.;
        let after = simulate(&s, 42).unwrap();
        let per = if row == Front { 8. } else { 16. } * 10. * 2. * 3.25 * 1.06;
        for (id, k) in [(UnitId(2), 1.), (UnitId(3), 2.), (UnitId(4), 1.)] {
            close(state(&before, id).hp - state(&after, id).hp, per * k);
            assert!(!state(&after, id)
                .modifiers
                .iter()
                .any(|m| m.id == "clara.mark"));
        }
    }
}
#[test]
fn physical_missiles_reduce_only_matching_weakness() {
    use battle_core::elements::Element;
    for row in [Front, Back] {
        let mut b = build(110702);
        b.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        let mut s = scene(b, row);
        s.ally_skill_points.initial = 1;
        for (i, f) in s.waves[0].iter_mut().enumerate() {
            f.stats.toughness_broken = false;
            s.mechanics.toughness.insert(f.id, 50.);
            s.mechanics.max_toughness.insert(f.id, 50.);
            s.mechanics.natural_weaknesses.insert(
                f.id,
                vec![if i == 1 {
                    Element::Wind
                } else {
                    Element::Physical
                }],
            );
        }
        let r = cast_skill(&s, row);
        for (id, hp) in [(UnitId(2), 40.), (UnitId(3), 50.), (UnitId(4), 40.)] {
            close(state(&r, id).toughness, hp);
        }
    }
}

#[test]
fn cleanse_removes_only_the_latest_source_of_the_same_debuff() {
    let mut b = build(1107);
    b.traces.b1 = true;
    let mut s = scene(b, Front);
    let debuff = timed_status(
        &mut s,
        "shared",
        StatusKind::Debuff,
        3,
        &[battle_core::modifiers::Property::Vulnerability],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    for source in [UnitId(2), UnitId(4)] {
        s.mechanics.triggers.push(Trigger {
            event: BattleEvent::BattleStart,
            owner: source.into(),
            subject: None,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![debuff.clone()],
        });
    }
    attack(&mut s, vec![damage(10., Target::AllEnemies)]);
    let mut removed = 0;
    for seed in 0..32 {
        let r = simulate(&s, seed).unwrap();
        let c = state(&r, UnitId(0));
        let sources = |id: UnitId| {
            state(&r, id)
                .modifiers
                .iter()
                .filter(|m| m.id == "cw/status/shared")
                .map(|m| m.source.clone())
                .collect::<Vec<_>>()
        };
        let all = [UnitId(2), UnitId(4)].map(EventId::Unit);
        assert_eq!(sources(UnitId(1)), all);
        let remaining = sources(UnitId(0));
        assert!(
            remaining == all[..1] || remaining == all,
            "seed {seed}: {remaining:?}"
        );
        if remaining.len() == 1 {
            removed += 1;
            close(c.hp, 982.);
        } else {
            close(c.hp, 973.);
        }
    }
    assert!((1..32).contains(&removed));
}

#[test]
fn second_trace_resists_control_but_does_not_change_the_allies_resistance() {
    let mut b = build(1107);
    b.traces.b2 = true;
    let mut s = scene(b, Front);
    let lock = restrict_turn(
        &mut s,
        "lock",
        Permission::Action,
        Target::AllEnemies,
        Some(Chance::Base(1.)),
    );
    attack(&mut s, vec![lock]);
    let mut resisted = 0;
    for seed in 0..32 {
        let r = simulate(&s, seed).unwrap();
        let locked = |id| {
            state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id.ends_with("/lock"))
        };
        assert!(locked(UnitId(1)));
        resisted += usize::from(!locked(UnitId(0)));
    }
    assert!((1..32).contains(&resisted));
}
#[test]
fn manual_basic_can_choose_a_non_default_enemy_even_with_skill_points() {
    use battle_core::engine::{BattleSession, BattleStep};
    for id in [1107, 110702] {
        let mut b = build(id);
        b.eidolons = 3;
        let mut s = scene(b, Front);
        s.ally_skill_points.initial = 1;
        let mut session = BattleSession::new(&s, 42).unwrap();
        let mut used = false;
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            let decision = d.id;
            let pick = d
                .legal
                .iter()
                .find(|op| {
                    op.actor == 0 && s.allies[0].actions[op.action].kind == ActionKind::Basic
                })
                .cloned();
            if let Some(op) = pick {
                assert!(d
                    .legal
                    .iter()
                    .any(|op| op.actor == 0
                        && s.allies[0].actions[op.action].kind == ActionKind::Skill));
                session.submit_targeted(decision, op, UnitId(4)).unwrap();
                used = true;
            } else {
                session.submit(decision, None).unwrap();
            }
        }
        assert!(used);
        let r = session.into_result().unwrap();
        assert_eq!(r.ally_skill_points, 2);
        losses(&r, [0., 0., if id == 1107 { 11. } else { 11. * 2. * 3.55 }]);
    }
}

#[test]
fn late_hit_on_clara_counters_once_and_does_not_leak_to_the_next_enemy() {
    for (first, tail) in [(0, true), (1, true), (1, false)] {
        let mut s = scene(build(1107), Front);
        let mut hits = vec![slot(first), Effect::AttackFinish, slot(0)];
        if tail {
            hits.push(Effect::AttackFinish);
        }
        attack(&mut s, hits);
        s.waves[0][2].stats.speed = 190.;
        s.waves[0][2].actions = vec![action("ally_only", vec![slot(1)])];
        let r = simulate(&s, 42).unwrap();
        losses(&r, [0., 16., 0.]);
        assert_eq!(r.actions, 3);
    }
}

#[test]
fn emergency_snap_listens_on_each_front_recipient_and_leaves_the_back_row_alone() {
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 1.), Front),
            (unit(UnitId(1), 100.), Back),
            (unit(UnitId(2), 1.), Front),
            (unit(UnitId(3), 90.), Back),
        ],
        3,
    );
    let mut team = TeamBuild::default();
    team.svarog.enhancements = vec![3001, 3009, 2006];
    s.install_lineup_with_fixed_allies(
        &[
            super::build_at(UnitId(1), 110702, Some(0.)),
            CharacterBuild::new(UnitId(3), 140202),
        ],
        team,
    )
    .unwrap();
    let listeners: Vec<_> = s
        .mechanics
        .triggers
        .iter()
        .filter(|t| t.event == BattleEvent::HpLost && t.subject.as_ref() == Some(&t.owner))
        .map(|t| t.owner.clone())
        .collect();
    assert_eq!(
        listeners,
        [EventId::Unit(UnitId(0)), EventId::Unit(UnitId(2))]
    );
    attack(&mut s, vec![damage(710., Target::AllEnemies)]);
    s.waves[0][1].stats.speed = 400.;
    s.max_av = 26.;
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(1)).energy, 60.);
}

#[test]
fn snap_summon_cannot_take_over_a_future_enemys_id() {
    let mut s = super::quantum_scene(
        vec![(unit(UnitId(0), 100.), Back), (unit(UnitId(1), 1.), Front)],
        1,
    );
    let next = unit(UnitId(3), 1.);
    s.mechanics
        .element_profiles
        .insert(next.id, s.mechanics.element_profiles[&UnitId(2)].clone());
    s.waves.push(vec![next]);
    let mut team = TeamBuild::default();
    team.svarog.enhancements = vec![3001, 3002];
    let install =
        |s: &mut Scenario| s.install_lineup_with_fixed_allies(&[build(110702)], team.clone());

    // 单位与召唤轴分属两种身份。未来波次不能复用当前敌人的身份，响指也不能覆盖已有召唤轴。
    s.waves[1][0].id = UnitId(2);
    assert_eq!(
        super::rejected_install(&mut s, install),
        "unit IDs follow scenario order: expected 3, got 2 in wave 2 slot 0"
    );
    s.waves[1][0].id = UnitId(3);
    let snap_id = format!("svarog/{}", UnitId(0));
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: snap_id.clone(),
        owner: UnitId(1),
        speed: 1.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("existing", vec![])
        },
    });
    assert_eq!(
        super::rejected_install(&mut s, install),
        format!("invalid or duplicate traditional summon ID: {snap_id:?}")
    );
    s.mechanics.traditional_summons.pop().unwrap();
    install(&mut s).unwrap();
    let snap = s
        .mechanics
        .traditional_summons
        .iter()
        .find(|summon| summon.id == snap_id)
        .unwrap();
    assert_eq!(snap.owner, UnitId(0));
    assert_eq!(s.waves[1][0].id, UnitId(3));
    simulate(&s, 42).unwrap();
}

#[test]
fn manual_forks_keep_counter_charges_and_missile_targets_independent_at_every_rank() {
    use battle_core::engine::BattleSession;
    use ActionKind::{Basic, Ultimate};
    for id in [1107, 110702] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.initial_energy = Some(110.);
            let mut s = scene(b, Front);
            s.max_actions = 2;
            let mut session = BattleSession::new(&s, 42).unwrap();
            let _ = super::next_decision(&mut session);
            let fork = session.fork().unwrap();
            let left = super::play_steps(
                &s,
                session,
                &[(0, Ultimate, None), (0, Basic, Some(UnitId(2)))],
            );
            let right = super::play_steps(
                &s,
                fork,
                &[(0, Ultimate, None), (0, Basic, Some(UnitId(4)))],
            );
            for r in [&left, &right] {
                close(
                    state(r, UnitId(0)).dynamic_values[&"clara.charge".into()],
                    if id == 1107 { 2. } else { 3. } + if rank == 6 { 1. } else { 0. },
                );
                assert_eq!(r.ally_skill_points, 1);
            }
            close(state(&left, UnitId(2)).hp, state(&right, UnitId(4)).hp);
            close(state(&left, UnitId(4)).hp, 100000.);
            close(state(&right, UnitId(2)).hp, 100000.);
            assert!(state(&left, UnitId(2)).hp < 100000.);
        }
    }
}

#[test]
fn only_currency_wars_retargets_a_counter_when_the_attacker_dies() {
    for id in [1107, 110702] {
        let mut s = scene(build(id), Front);
        attack(&mut s, vec![slot(0), damage(200000., Target::SelfUnit)]);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).hp, 0.);
        let affected = [UnitId(2), UnitId(4)]
            .into_iter()
            .filter(|&id| state(&r, id).hp < 100000.)
            .count();
        assert_eq!(affected, usize::from(id == 110702));
    }
}

#[test]
fn auto_reserves_points_only_for_paid_skills_and_orders_ultimates_by_form() {
    for (id, row, priority) in [(1107, Front, 10), (110702, Front, 10), (110702, Back, 20)] {
        let mut s = scene(build(id), row);
        s.ally_skill_points.initial = 3;
        assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], priority);
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AdvancedReserve);
        let result = simulate(&s, 42).unwrap();
        assert_eq!(result.ally_skill_points, if row == Front { 4 } else { 3 });
        assert!(state(&result, UnitId(0)).energy > 0.);
    }
}

#[test]
fn auto_compares_unmarked_and_marked_attacks_at_the_last_skill_point() {
    for id in [1107, 110702] {
        for (sp, marked, after) in [(1, false, 2), (1, true, 0), (3, false, 2)] {
            let mut s = scene(build(id), Front);
            s.ally_skill_points.initial = sp;
            if marked {
                attack(&mut s, vec![slot(0)]);
                s.waves[0][1].stats.speed = 110.;
                s.max_av = 101.;
            }
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, after, "{id} {sp} {marked}");
        }
    }
}

#[test]
fn unused_enhanced_charges_expire_after_the_owners_two_turns() {
    for id in [1107, 110702] {
        let mut b = build(id);
        b.initial_energy = Some(110.);
        let mut s = scene(b, Front);
        s.max_actions = 10;
        s.max_av = 201.;
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, UnitId(0)).dynamic_values[&"clara.charge".into()],
            0.,
        );
    }
}
