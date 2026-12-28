//! 4.8 强化藿藿与 S2 后台。藿藿生命上限 1000，其他队员按用例调整。
use super::enemy_loss as loss;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const ALLY_A: UnitId = UnitId(0);
const ALLY_B: UnitId = UnitId(1);
const ALLY_C: UnitId = UnitId(2);
const HUOHUO: UnitId = UnitId(3);
fn build(id: u32) -> CharacterBuild {
    super::build_at(HUOHUO, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(ALLY_A, 1.), Front),
            (unit(ALLY_B, 1.), Front),
            (unit(ALLY_C, 1.), Front),
            (unit(HUOHUO, 100.), row),
        ],
        n,
    );
    super::add_elements(&mut s, &[Element::Wind]);
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s.ally_skill_points.initial = 3;
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1217 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn scene(b: CharacterBuild, row: BattleRow, n: usize) -> Scenario {
    install(raw(row, n), b)
}
fn strike(s: &mut Scenario, speed: f64) {
    s.allies[0].stats.speed = speed;
    s.allies[0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
}

#[test]
fn basic_targets_one_enemy_and_uses_hp_in_both_front_forms() {
    for (id, stars, power) in [
        (1217, 1, 1.),
        (121702, 1, 2.),
        (121702, 2, 2.8),
        (121702, 3, 8.),
    ] {
        let mut b = build(id);
        b.stars = stars;
        let s = scene(b, Front, 2);
        let r = play(&s, &[(3, Basic, Some(UnitId(5)))]);
        close(loss(&r, 0), 0.);
        close(loss(&r, 1), 500. * power);
        close(state(&r, HUOHUO).energy, 20.);
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn enhanced_skill_heals_selected_ally_and_positions_on_both_sides() {
    for (rank, main, near) in [
        (0, 880., 704.),
        (
            5,
            968. * (1. + 0.8 * 29. / 30.),
            774.4 * (1. + 0.8 * 29. / 30.),
        ),
    ] {
        let mut b = build(1217);
        b.eidolons = rank;
        let mut s = raw(Front, 1);
        for u in &mut s.allies[..3] {
            u.stats.max_hp = 3000.;
            u.initial_hp = 100.;
        }
        s.allies[3].initial_hp = 300.;
        let s = install(s, b);
        let r = play(&s, &[(3, Skill, Some(ALLY_B))]);
        close(state(&r, ALLY_A).hp, 100. + near);
        close(state(&r, ALLY_B).hp, 100. + main);
        close(state(&r, ALLY_C).hp, 100. + near);
        close(state(&r, HUOHUO).hp, 300.);
        close(state(&r, HUOHUO).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
    }
}

#[test]
fn ultimate_uses_each_recipients_energy_cap_and_excludes_caster() {
    for (rank, ratio) in [(0, 0.20), (3, 0.21)] {
        let mut b = build(1217);
        b.initial_energy = Some(140.);
        b.eidolons = rank;
        let mut s = raw(Front, 1);
        for (u, cap) in s.allies.iter_mut().zip([100., 159., 160.]) {
            u.max_energy = cap;
        }
        let s = install(s, b);
        let r = play(&s, &[(3, Ultimate, None)]);
        for (id, cap) in [(ALLY_A, 100.), (ALLY_B, 159.), (ALLY_C, 160.)] {
            close(state(&r, id).energy, cap * ratio);
        }
        close(state(&r, HUOHUO).energy, 5.);
        close(r.elapsed_av, 0.);
    }
}

#[test]
fn attack_trace_starts_at_160_and_applies_to_ally_attack_only() {
    for (max_energy, expected) in [(159., 14.), (160., 16.4), (220., 16.4)] {
        let mut b = build(1217);
        b.initial_energy = Some(140.);
        b.traces.b2 = true;
        let mut s = raw(Front, 1);
        s.allies[0].stats.speed = 200.;
        s.allies[0].max_energy = max_energy;
        s.allies[0].actions = vec![action(
            "strike",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                hits: 1,
                can_crit: false,
                target: Target::AllEnemies,
            }],
        )];
        s.max_actions = 2;
        let r = play(&install(s, b), &[(3, Ultimate, None), (0, Basic, None)]);
        close(loss(&r, 0), expected);
    }
}

#[test]
fn opening_provision_heals_actor_then_lowest_then_remaining_half_hp_allies() {
    let mut b = build(1217);
    b.traces.b1 = true;
    let mut s = raw(Front, 1);
    s.allies[0].stats.speed = 200.;
    s.allies[0].initial_hp = 600.;
    s.allies[1].initial_hp = 100.;
    s.allies[2].initial_hp = 500.;
    let r = simulate(&install(s, b), 42).unwrap();
    close(state(&r, ALLY_A).hp, 765.);
    close(state(&r, ALLY_B).hp, 430.);
    close(state(&r, ALLY_C).hp, 665.);
    close(state(&r, HUOHUO).energy, 30.);
}

#[test]
fn an_inactive_zero_speed_backliner_has_no_inferred_speed_base() {
    let mut s = raw(Back, 1);
    s.allies[3].stats.speed = 0.;
    s.mechanics.inactive_turns.insert(HUOHUO);
    s.mechanics.base_speed.remove(&HUOHUO);
    let mut b = build(121702);
    b.eidolons = 1;
    b.initial_energy = Some(140.);
    // 零速仍能插入终结技。显式白值按后台倍率换算，错误输入交由引擎拒绝。
    for base in [None, Some(90.), Some(0.)] {
        let mut s = s.clone();
        if let Some(value) = base {
            s.mechanics.base_speed.insert(HUOHUO, value);
        }
        let s = install(s, b.clone());
        assert_eq!(
            s.mechanics.base_speed.get(&HUOHUO).copied(),
            base.map(|v| v * 1.6)
        );
        if base == Some(0.) {
            assert!(simulate(&s, 42).unwrap_err().contains("base_speed"));
            continue;
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, HUOHUO).speed, 0.);
        close(state(&r, ALLY_B).energy, 20.);
    }
}

#[test]
fn back_heal_scales_by_star_and_excludes_the_back_row() {
    for (stars, heal) in [(1, 165.), (2, 247.5), (3, 330.)] {
        let mut b = build(121702);
        b.stars = stars;
        let mut s = raw(Back, 1);
        s.allies[0].stats.speed = 400.;
        for u in &mut s.allies {
            u.initial_hp = 500.;
        }
        let r = simulate(&install(s, b), 42).unwrap();
        for id in [ALLY_A, ALLY_B, ALLY_C] {
            close(state(&r, id).hp, 500. + heal);
        }
        close(state(&r, HUOHUO).hp, 500.);
        close(state(&r, HUOHUO).energy, 3.);
    }
}

#[test]
fn spirit_burn_finds_highest_current_hp_and_adjacent_enemies_without_an_attack() {
    for (stars, bonus) in [(1, 8.), (2, 12.), (3, 16.)] {
        let mut b = build(121702);
        b.stars = stars;
        let mut s = raw(Back, 4);
        s.waves[0][1].stats.max_hp = 200000.;
        s.waves[0][1].initial_hp = 105000.;
        s.waves[0][3].stats.max_hp = 300000.;
        strike(&mut s, 130.);
        let mut s = install(s, b);
        let before = simulate(&s, 42).unwrap();
        close(state(&before, HUOHUO).energy, 33.);
        for i in 0..4 {
            close(loss(&before, i), if i == 1 { -5000. } else { 0. });
        }
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        for i in 0..4 {
            close(
                loss(&r, i) - loss(&before, i),
                100. + if i < 3 { bonus } else { 0. },
            );
        }
    }
}

#[test]
fn spirit_burn_stacks_at_three_and_uses_trait_height() {
    for (threshold, height, layers) in [(0, 2, 0), (2, 1, 2), (6, 1, 7)] {
        let mut b = build(121702);
        b.extra_height = height;
        let mut s = raw(Back, 1);
        strike(&mut s, 35.);
        s.install_lineup_with_fixed_allies(
            &[b],
            TeamBuild {
                trait_status: vec![LineupTrait {
                    id: Some(100902),
                    members: threshold,
                    active_threshold: threshold,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        s.max_actions = 5;
        let r = simulate(&s, 42).unwrap();
        close(loss(&r, 0), 100. + 3. * (8. + 4. * f64::from(layers)));
    }
}

#[test]
fn back_ultimate_restores_other_allies_energy_and_attack() {
    for (stars, expected) in [(1, 16.), (2, 18.), (3, 22.)] {
        let mut b = build(121702);
        b.initial_energy = Some(140.);
        b.stars = stars;
        let mut s = raw(Back, 1);
        s.allies[0].stats.speed = 400.;
        s.allies[0].max_energy = 150.;
        s.allies[0].actions = vec![action(
            "strike",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                hits: 1,
                can_crit: false,
                target: Target::AllEnemies,
            }],
        )];
        s.max_actions = 2;
        let r = simulate(&install(s, b), 42).unwrap();
        close(loss(&r, 0), expected);
        close(state(&r, ALLY_A).energy, 30.);
        close(state(&r, ALLY_B).energy, 20.);
        close(state(&r, HUOHUO).energy, 8.);
    }
}

#[test]
fn automatic_forms_replay_all_ranks_and_stars() {
    for (id, row) in [(1217, Front), (121702, Front), (121702, Back)] {
        for stars in 1..=if id == 1217 { 1 } else { 3 } {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(HUOHUO, id);
                b.eidolons = rank;
                b.stars = stars;
                let mut s = raw(row, 3);
                strike(&mut s, 135.);
                s.allies[1].initial_hp = 340.;
                s.max_actions = 20;
                for f in &mut s.waves[0] {
                    f.stats.speed = 90.;
                    f.actions = vec![action("hit", vec![damage(70., Target::AllEnemies)])];
                }
                let s = install(s, b);
                let r = simulate(&s, 42).unwrap();
                assert!(r.actions >= 10);
                assert!(state(&r, ALLY_B).hp > 0.);
                assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 42).unwrap()));
            }
        }
    }
}

fn attacked(stars: u8, amount: f64, actions: u32) -> BattleResult {
    let mut b = build(121702);
    b.stars = stars;
    let mut s = raw(Back, 1);
    s.waves[0][0].stats.speed = 600.;
    s.waves[0][0].actions = vec![action("slam", vec![damage(amount, Target::AllEnemies)])];
    s.max_actions = actions;
    s.max_av = 20.;
    simulate(&install(s, b), 42).unwrap()
}

#[test]
fn charm_checks_exact_thirty_percent_and_heals_each_front_ally_once() {
    for (amount, hp) in [(699., 301.), (700., 790.), (800., 760.)] {
        let r = attacked(1, amount, 4);
        for id in [ALLY_A, ALLY_B, ALLY_C] {
            close(state(&r, id).hp, hp);
        }
        close(state(&r, HUOHUO).hp, 1000. - amount);
    }
}

#[test]
fn charms_save_a_whole_team_but_eventually_run_out() {
    for stars in 1..=3 {
        let mut b = build(121702);
        b.stars = stars;
        let mut s = raw(Back, 1);
        s.waves[0][0].stats.speed = 1000.;
        s.waves[0][0].actions = vec![action("lethal", vec![damage(1500., Target::AllEnemies)])];
        let mut s = install(s, b);
        s.max_actions = 12;
        let count = if stars == 3 { 2. } else { 1. };
        s.max_av = 10. * count + 1.;
        let r = simulate(&s, 42).unwrap();
        for id in [ALLY_A, ALLY_B, ALLY_C] {
            assert!(state(&r, id).alive);
            let expected = [700., 800., 900.][usize::from(stars - 1)];
            assert!((state(&r, id).hp - expected).abs() <= 1.);
        }
        s.max_av += 10.;
        let r = simulate(&s, 42).unwrap();
        for id in [ALLY_A, ALLY_B, ALLY_C] {
            assert!(!state(&r, id).alive);
        }
    }
}

#[test]
fn death_revokes_speed_from_restrained_allies() {
    let mut b = build(121702);
    b.eidolons = 1;
    b.traces.b1 = true;
    let mut s = scene(b, Front, 1);
    s.allies[0].initial_hp = 1.;
    let mut lock = s.register_restraint().unwrap();
    if let Effect::AddModifier { target, .. } = &mut lock {
        *target = Target::EnemyLowestHp;
    }
    s.waves[0][0].stats.speed = 400.;
    s.waves[0][0].actions = vec![action(
        "lethal",
        vec![lock, damage(2000., Target::AllEnemies)],
    )];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, HUOHUO).alive);
    let ally = state(&r, ALLY_A);
    assert!(ally.alive);
    assert!(ally.modifiers.iter().any(|m| m.id == "cw/status/restraint"));
    assert!(!ally.modifiers.iter().any(|m| m.id == "huohuo.speed"));
}

#[test]
fn front_second_rank_saves_exactly_two_allies_while_provision_is_active() {
    let mut b = build(1217);
    b.eidolons = 2;
    b.traces.b1 = true;
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 400.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(2000., Target::AllEnemies)])];
    s.max_actions = 6;
    s.max_av = 30.;
    let r = simulate(&install(s, b), 42).unwrap();
    let survivors: Vec<_> = r.units.iter().filter(|u| u.ally && u.alive).collect();
    assert_eq!(survivors.len(), 2);
    for u in survivors {
        close(u.hp, 500.);
        assert!(!u.modifiers.iter().any(|m| m.id == "huohuo.speed"));
    }
}

#[test]
fn back_provision_dispels_six_debuffs_across_team_and_stops() {
    let mut s = raw(Back, 1);
    let effects = (0..3)
        .map(|i| {
            timed_status(
                &mut s,
                &format!("curse{i}"),
                StatusKind::Debuff,
                10,
                &[],
                None,
                Target::AllEnemies,
            )
            .unwrap()
        })
        .collect();
    s.waves[0][0].stats.speed = 600.;
    s.waves[0][0].actions = vec![action("curse", effects)];
    for (u, speed) in s.allies.iter_mut().zip([500., 480., 460.]) {
        u.stats.speed = speed;
        u.initial_hp = 400.;
    }
    s.max_actions = 4;
    let r = simulate(&install(s, build(121702)), 42).unwrap();
    let remaining: usize = [ALLY_A, ALLY_B, ALLY_C]
        .into_iter()
        .map(|id| {
            state(&r, id)
                .modifiers
                .iter()
                .filter(|m| m.id.contains("curse"))
                .count()
        })
        .sum();
    assert_eq!(remaining, 3);
}

#[test]
fn spirit_burn_adds_true_damage_only_on_marked_hits_and_never_triggers_itself() {
    let mut s = raw(Back, 1);
    s.allies[0].stats.speed = 130.;
    s.allies[0].actions = vec![action(
        "two_hits",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(50., Target::AllEnemies),
                damage(150., Target::AllEnemies),
            ],
        }],
    )];
    s.waves[0][0].stats.damage_reduction = 0.5;
    s.max_actions = 2;
    let r = simulate(&install(s, build(121702)), 42).unwrap();
    close(loss(&r, 0), 108.);
}

#[test]
fn spirit_burn_reduces_the_marked_enemys_damage() {
    let mut s = raw(Back, 1);
    s.waves[0][0].stats.speed = 130.;
    s.waves[0][0].actions = vec![action("hit", vec![damage(100., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = simulate(&install(s, build(121702)), 42).unwrap();
    close(state(&r, ALLY_A).hp, 904.);
}

#[test]
fn killing_a_holder_moves_burn_to_the_healthiest_unmarked_enemy() {
    let mut s = raw(Back, 5);
    for (i, u) in s.waves[0].iter_mut().enumerate() {
        u.initial_hp = [2000., 3000., 4000., 5000., 6000.][i];
    }
    s.allies[0].stats.speed = 130.;
    s.allies[0].actions = vec![action("kill", vec![damage(7000., Target::AbilityTarget)])];
    s.max_actions = 2;
    let s = install(s, build(121702));
    let r = play(&s, &[(0, Basic, Some(UnitId(8)))]);
    assert!(!state(&r, UnitId(8)).alive);
    for (i, layers) in [0, 0, 1, 1].into_iter().enumerate() {
        let n: u32 = state(&r, s.waves[0][i].id)
            .modifiers
            .iter()
            .filter(|m| m.source == EventId::Unit(HUOHUO))
            .map(|m| m.stacks)
            .sum();
        assert_eq!(n, layers);
    }
}

#[test]
fn heal_trace_grants_one_energy_per_recipient_including_repeated_heals() {
    let mut b = build(1217);
    b.traces.b1 = true;
    b.traces.b3 = true;
    let mut s = raw(Front, 1);
    s.allies[0].stats.speed = 200.;
    s.allies[0].initial_hp = 100.;
    let r = simulate(&install(s, b), 42).unwrap();
    close(state(&r, ALLY_A).hp, 595.);
    close(state(&r, HUOHUO).energy, 33.);
}

#[test]
fn back_second_rank_heals_under_the_old_debuff_before_cleansing_it() {
    use battle_core::{
        expression::Expression, mechanics::attributes::Attribute, modifiers::Property,
    };
    let mut b = build(121702);
    b.eidolons = 2;
    let mut s = install(raw(Back, 1), b);
    s.mechanics
        .dynamic_values
        .get_mut(&HUOHUO)
        .unwrap()
        .insert("huohuo.back.charms".into(), 0.);
    s.allies[0].initial_hp = 200.;
    let weak = timed_status(
        &mut s,
        "reduced",
        StatusKind::Debuff,
        3,
        &[Property::Bonus(Attribute::IncomingHealingBonus)],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    let Effect::AddModifier { id, .. } = &weak else {
        panic!("missing status")
    };
    s.mechanics
        .modifier_definitions
        .get_mut(id)
        .unwrap()
        .properties[0]
        .value = Expression::Constant { value: -0.5 };
    s.waves[0][0].stats.speed = 500.;
    s.waves[0][0].actions = vec![action(
        "lethal",
        vec![weak, damage(2000., Target::EnemyLowestHp)],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY_A).hp, 250.);
    assert!(!state(&r, ALLY_A)
        .modifiers
        .iter()
        .any(|m| m.id.ends_with("reduced")));
    close(
        state(&r, HUOHUO).dynamic_values[&"huohuo.back.revives".into()],
        1.,
    );
}

#[test]
fn back_ultimate_replenishes_charms_before_two_separate_revives() {
    let mut b = build(121702);
    b.eidolons = 2;
    b.initial_energy = Some(140.);
    let mut s = raw(Back, 1);
    s.waves[0][0].stats.speed = 1000.;
    s.waves[0][0].actions = vec![action("hit", vec![damage(2000., Target::AllEnemies)])];
    let mut s = install(s, b);
    s.max_actions = 12;
    for (t, count) in [(11., 3), (21., 3), (31., 2), (41., 0)] {
        s.max_av = t;
        let r = simulate(&s, 42).unwrap();
        let alive = [ALLY_A, ALLY_B, ALLY_C]
            .into_iter()
            .filter(|&id| state(&r, id).alive)
            .count();
        assert_eq!(alive, count, "t={t}");
    }
}

#[test]
fn back_healing_respects_front_blade_conversion_in_either_install_order() {
    let mut blade = build(120502);
    blade.owner = ALLY_B;
    let mut members = [blade, build(121702)];
    for _ in 0..2 {
        let mut s = raw(Back, 1);
        s.allies[0].stats.speed = 400.;
        s.allies[0].initial_hp = 500.;
        s.install_lineup_with_fixed_allies(&members, TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ALLY_A).hp, 665.);
        close(state(&r, ALLY_B).hp, 917.5);
        members.reverse();
    }
}

#[test]
fn technique_reduces_enemy_attack_for_two_turns() {
    let mut b = build(1217);
    b.technique = true;
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 400.;
    s.waves[0][0].actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.,
            flat: 0.,
            hits: 1,
            can_crit: false,
            target: Target::AllEnemies,
        }],
    )];
    s.max_actions = 3;
    let r = simulate(&install(s, b), 42).unwrap();
    close(state(&r, ALLY_A).hp, 975.);
}

#[test]
fn auto_centers_healing_between_two_injured_allies_even_with_a_different_carry() {
    let mut s = raw(Front, 1);
    s.mechanics.currency_wars.clear();
    for i in [0, 2] {
        s.allies[i].stats.max_hp = 3000.;
        s.allies[i].initial_hp = 300.;
    }
    let mut team = TeamBuild::default();
    team.scores.insert(
        ALLY_C,
        AllyScore {
            carry_weight: 1.,
            ..Default::default()
        },
    );
    s.install_lineup_with_fixed_allies(&[build(1217)], team)
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    for i in [ALLY_A, ALLY_C] {
        close(state(&r, i).hp, 1004.);
    }
}

#[test]
fn back_burn_prefers_an_elite_over_a_healthier_normal_enemy() {
    let mut s = scene(build(121702), Back, 4);
    s.mechanics.elite_enemies.insert(UnitId(7));
    s.waves[0][3].initial_hp = 50000.;
    let r = simulate(&s, 42).unwrap();
    for i in 4..8 {
        assert_eq!(
            state(&r, UnitId(i))
                .modifiers
                .iter()
                .any(|m| m.id == "huohuo.back.spirit_burn"),
            i >= 6
        );
    }
}

#[test]
fn active_provision_saves_a_skill_point_on_auto_but_allows_manual_refresh() {
    let mut b = build(1217);
    b.traces.b1 = true;
    let mut s = scene(b, Front, 1);
    for (points, left) in [(1, 2), (2, 3), (3, 2)] {
        s.ally_skill_points.initial = points;
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
    }
    let r = play(&s, &[(3, Skill, Some(ALLY_B))]);
    assert_eq!(r.ally_skill_points, 2);
    close(
        state(&r, HUOHUO).dynamic_values[&"huohuo.divine_turns".into()],
        3.,
    );
    s.ally_skill_points.initial = 1;
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    // 第二次行动时禳命已经失效，重新施放战技。
    assert_eq!(r.ally_skill_points, 1);
}

#[test]
fn a_charm_is_still_available_when_an_action_end_heal_removes_the_need() {
    let mut s = raw(Back, 1);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 600.;
    foe.actions = vec![action("hit", vec![damage(750., Target::AllEnemies)])];
    s.max_av = 17.;
    s.max_actions = 5;
    let mut s = install(s, build(121702));
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(4).into()),
        ..Trigger::new(
            ALLY_A,
            BattleEvent::ActionEnd,
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.1,
                flat: 0.,
                target: Target::AllAllies,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY_A).hp, 350.);
    close(
        state(&r, HUOHUO).dynamic_values[&"huohuo.back.charms".into()],
        1.,
    );
}

#[test]
fn a_charm_protects_one_complete_action_and_is_spent_before_the_next() {
    for (stars, actions, expected, remaining) in [
        (1, 1, true, 0.),
        (3, 1, true, 1.),
        (1, 2, false, 0.),
        (3, 2, true, 0.),
    ] {
        let mut b = build(121702);
        b.stars = stars;
        let mut s = raw(Back, 1);
        let attack = Effect::AttackInstance {
            effects: vec![damage(1500., Target::AllEnemies)],
        };
        s.waves[0][0].stats.speed = 600.;
        let hits = if actions == 1 {
            vec![attack.clone(), attack]
        } else {
            vec![attack]
        };
        s.waves[0][0].actions = vec![action("attack", hits)];
        s.max_actions = actions;
        let r = simulate(&install(s, b), 42).unwrap();
        close(
            state(&r, HUOHUO).dynamic_values[&"huohuo.back.charms".into()],
            remaining,
        );
        for id in [ALLY_A, ALLY_B, ALLY_C] {
            assert_eq!(state(&r, id).alive, expected);
        }
    }
}

#[test]
fn back_charm_rechecks_after_a_self_cost_and_phase_change() {
    for hp in [1., 100000.] {
        let mut s = raw(Back, 1);
        strike(&mut s, 600.);
        s.allies[0].actions[0].effects.push(Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.75 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        });
        s.max_av = 20.;
        s.max_actions = 8;
        super::phase_first_enemy(&mut s, hp, false);
        let r = simulate(&install(s, build(121702)), 42).unwrap();
        close(state(&r, ALLY_A).hp, 775.);
        close(
            state(&r, HUOHUO).dynamic_values[&"huohuo.back.charms".into()],
            0.,
        );
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn charm_accepts_unselectable_characters_and_living_unselectable_enemies() {
    for (hide_ally, hide_enemy) in [(true, false), (false, true), (true, true)] {
        let mut s = raw(Back, 1);
        s.allies[0].stats.speed = 500.;
        let mut effects = vec![];
        if hide_enemy {
            effects.push(restrict_turn(
                &mut s,
                "hide_foe",
                Permission::Target,
                Target::AllEnemies,
                None,
            ));
        }
        if hide_ally {
            effects.push(
                timed_status(
                    &mut s,
                    "hide_a",
                    StatusKind::Control,
                    2,
                    &[battle_core::modifiers::Property::Restrict(
                        Permission::Target,
                    )],
                    None,
                    Target::SelfUnit,
                )
                .unwrap(),
            );
        }
        effects.push(Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.7 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        });
        s.allies[0].actions = vec![action("pay", effects)];
        s.max_av = 21.;
        s.max_actions = 5;
        let r = simulate(&install(s, build(121702)), 42).unwrap();
        close(state(&r, ALLY_A).hp, 790.);
        close(
            state(&r, HUOHUO).dynamic_values[&"huohuo.back.charms".into()],
            0.,
        );
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn refreshing_provision_in_a_fork_keeps_the_original_duration_and_points() {
    use battle_core::engine::BattleSession;
    let mut b = build(1217);
    b.traces.b1 = true;
    let s = scene(b, Front, 1);
    let mut original = BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut original);
    let branch = original.fork().unwrap();
    let refreshed = super::play_steps(&s, branch, &[(3, Skill, Some(ALLY_B))]);
    let unchanged = super::play_steps(&s, original, &[(3, Basic, Some(UnitId(4)))]);
    for (result, turns, points) in [(&refreshed, 3., 2), (&unchanged, 1., 4)] {
        let values = &state(result, HUOHUO).dynamic_values;
        close(values[&"huohuo.divine_turns".into()], turns);
        assert_eq!(result.ally_skill_points, points);
    }
}

#[test]
fn back_turn_heal_reaches_a_living_front_ally_who_cannot_be_targeted() {
    let mut s = raw(Back, 1);
    s.allies[0].stats.speed = 400.;
    s.allies[1].initial_hp = 500.;
    let hidden = timed_status(
        &mut s,
        "hide_b",
        StatusKind::Control,
        2,
        &[battle_core::modifiers::Property::Restrict(
            Permission::Target,
        )],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(ALLY_B, BattleEvent::BattleStart, vec![hidden]));
    let r = simulate(&install(s, build(121702)), 42).unwrap();
    close(state(&r, ALLY_B).hp, 665.);
}

#[test]
fn ultimate_buffs_the_garmentmaker_but_restores_shared_energy_once() {
    for reverse in [false, true] {
        let mut s = raw(Front, 1);
        super::add_elements(&mut s, &[Element::Thunder]);
        s.mechanics.currency_wars.clear();
        let mut aglaea = CharacterBuild::new(ALLY_A, 1402);
        aglaea.technique = true;
        aglaea.initial_energy = Some(0.);
        let mut h = build(1217);
        h.initial_energy = Some(140.);
        let mut team = [aglaea, h];
        if reverse {
            team.reverse();
        }
        s.install_lineup_with_fixed_allies(&team, TeamBuild::default())
            .unwrap();
        let mut session = battle_core::engine::BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        let initial = super::observed(&d, ALLY_A).energy;
        let r = super::play_steps(&s, session, &[(3, Ultimate, None)]);
        close(state(&r, ALLY_A).energy, initial + 350. * 0.2);
        for id in [ALLY_A, UnitId(5)] {
            assert!(state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id == "huohuo.attack"));
        }
    }
}

#[test]
fn generated_rules_bind_healer_and_ultimate_in_all_forms() {
    for (id, row) in [(1217, Front), (121702, Front), (121702, Back)] {
        let s = scene(build(id), row, 1);
        let profile = &s.mechanics.auto_profiles[&HUOHUO];
        assert!(profile.tags.contains(&AutoTag::HealingSkill));
        assert!(profile.wait_for_opening_buff);
        assert_eq!(s.mechanics.ultimate_priority[&HUOHUO], 70);
        if row == Front {
            assert!(profile.checked_skills.contains("huohuo.skill"));
            assert_eq!(
                s.mechanics.break_blast_targets[&HUOHUO]["huohuo.basic"].weights,
                [25, 50, 0]
            );
        } else {
            assert!(profile.checked_skills.is_empty());
            assert_eq!(
                s.mechanics.break_blast_targets[&HUOHUO]["huohuo.back.skill"].weights,
                [10, 10, 0]
            );
        }
    }
}

#[test]
fn back_skill_uses_buff_curve_then_current_hp_on_a_tie() {
    for n in [0, 1, 5, 6] {
        let mut s = raw(Back, 4);
        s.waves[0][0].initial_hp = 50000.;
        // 敌人先加增益，下一次行动晚于速度 160 的后台藿藿。
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][3].initial_hp = 90000.;
        for i in [1, 2] {
            s.waves[0][i].initial_hp = 10000.;
        }
        let effects = (0..n)
            .map(|i| {
                timed_status(
                    &mut s,
                    &format!("buff{i}"),
                    StatusKind::Buff,
                    10,
                    &[],
                    None,
                    Target::SelfUnit,
                )
                .unwrap()
            })
            .collect();
        s.waves[0][0].actions = vec![action("buff", effects)];
        s.max_actions = 2;
        let r = simulate(&install(s, build(121702)), 42).unwrap();
        for i in 4..8 {
            assert_eq!(
                state(&r, UnitId(i))
                    .modifiers
                    .iter()
                    .any(|m| m.id == "huohuo.back.spirit_burn"),
                if n == 0 { i >= 6 } else { i < 6 },
                "{n} buffs, slot {i}"
            );
        }
    }
}

#[test]
fn huohuo_healing_tag_changes_jades_last_point_decision_in_all_forms() {
    for (id, row) in [(1217, Front), (121702, Front), (121702, Back)] {
        for (hp, remaining) in [(499., 2), (500., 0)] {
            let mut s = raw(row, 1);
            if id == 1217 {
                s.mechanics.currency_wars.clear();
            }
            s.allies[0].stats.speed = 300.;
            s.mechanics.base_speed.insert(ALLY_A, 300.);
            // 后台藿藿在翡翠回合开始时先治疗 165，比较选招时的 499 和 500。
            s.allies[1].initial_hp = hp - if row == Back { 165. } else { 0. };
            s.ally_skill_points.initial = 1;
            let jade = super::build_at(ALLY_A, if id == 1217 { 1314 } else { 131402 }, Some(0.));
            s.install_lineup_with_fixed_allies(&[jade, build(id)], TeamBuild::default())
                .unwrap();
            let r = simulate(&s, 42).unwrap();
            close(state(&r, ALLY_B).hp, hp);
            assert_eq!(r.ally_skill_points, remaining, "{id} {row:?} {hp}");
        }
    }
}

#[test]
fn ultimate_energy_and_attack_follow_the_same_effective_level() {
    for (rank, level, energy, attack) in [
        (2, 1, 15., 12.4),
        (3, 1, 16., 12.72),
        (2, 6, 17.5, 13.2),
        (3, 6, 18.75, 13.6),
        (3, 10, 21., 14.32),
    ] {
        let mut b = build(1217);
        b.eidolons = rank;
        b.levels.ultimate = level;
        b.initial_energy = Some(140.);
        let mut s = raw(Front, 1);
        s.allies[0].stats.speed = 200.;
        s.allies[0].max_energy = 100.;
        s.allies[0].actions = vec![action(
            "strike",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                hits: 1,
                can_crit: false,
                target: Target::AllEnemies,
            }],
        )];
        s.max_actions = 2;
        let r = play(&install(s, b), &[(3, Ultimate, None), (0, Basic, None)]);
        close(state(&r, ALLY_A).energy, energy);
        close(loss(&r, 0), attack);
    }
}
