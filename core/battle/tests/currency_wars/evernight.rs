//! 长夜月的忆灵、忆质、前后台形态和重召时序。
use super::{add_elements, build_at, elation_scene, play, target_loss, verify_replay};
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const OWNER: UnitId = UnitId(0);
const FRIEND: UnitId = UnitId(1);
const ENEMY: UnitId = UnitId(2);
const BASE: u32 = 1413;
const S2: u32 = 141302;

fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(OWNER, id, Some(0.));
    b.levels.memosprite_skill = 6;
    b.levels.memosprite_talent = 6;
    b
}
fn raw(id: u32, row: BattleRow) -> Scenario {
    let mut s = elation_scene(
        vec![(unit(OWNER, 200.), row), (unit(FRIEND, 5.), Front)],
        2,
        id == BASE,
    );
    add_elements(&mut s, &[Element::Ice]);
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn evey(s: &Scenario) -> UnitId {
    assert_eq!(s.mechanics.memosprites.len(), 1);
    s.mechanics.memosprites[0].unit.id
}
#[test]
fn form_selects_the_right_energy_and_sprite_speed() {
    for (id, row, speed) in [(BASE, Front, 160.), (S2, Front, 160.), (S2, Back, 160.)] {
        let mut s = raw(id, row);
        s.allies[0].stats.speed = 125.;
        s.mechanics.base_speed.insert(OWNER, 125.);
        let s = install(s, build(id));
        if row == Front {
            close(s.allies[0].max_energy, 240.);
        }
        let sprite = &s.mechanics.memosprites[0].unit;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, evey(&s)).max_hp, s.allies[0].stats.max_hp * 0.5);
        close(sprite.stats.speed, if row == Back { 200. } else { speed });
    }
}
#[test]
fn every_rank_and_star_replays_from_the_same_prepared_state() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for stars in 1..=if id == BASE { 1 } else { 4 } {
            for rank in 0..=6 {
                let mut b = build(id);
                b.stars = stars;
                b.eidolons = rank;
                b.technique = row == Front;
                b.traces = Traces {
                    b1: true,
                    b2: true,
                    b3: true,
                };
                let mut s = install(raw(id, row), b);
                s.max_actions = 14;
                s.max_av = 1900.;
                verify_replay(&s, 59);
            }
        }
    }
}

fn memoria(r: &BattleResult) -> f64 {
    state(r, OWNER).dynamic_values[&"evernight.memoria".into()]
}

fn damage(r: &BattleResult) -> f64 {
    target_loss(r, ENEMY) + target_loss(r, UnitId(3))
}

#[test]
fn evey_opens_before_the_owners_first_input_and_uses_its_own_hp() {
    let s = install(raw(BASE, Front), build(BASE));
    let r = simulate(&s, 42).unwrap();
    let sprite = state(&r, evey(&s));
    assert!(sprite.alive);
    close(sprite.max_hp, 500.);
    close(damage(&r), 500. * 0.5 * 1.5);
    close(memoria(&r), 1.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn basic_scales_with_hp_including_the_sprite_aura() {
    for (level, rank, ratio) in [(1, 0, 0.25), (6, 0, 0.5), (6, 3, 0.55)] {
        let mut b = build(BASE);
        b.eidolons = rank;
        b.levels.basic = level;
        let mut s = install(raw(BASE, Front), b);
        let before = simulate(&s, 42).unwrap();
        s.max_actions = 2;
        let r = play(&s, &[(0, Basic, Some(ENEMY))]);
        close(
            damage(&r) - damage(&before),
            1000. * ratio * if rank == 3 { 1.55 } else { 1.5 },
        );
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn skill_pays_current_hp_with_an_empty_sp_pool_and_recovers_existing_evey() {
    let mut s = raw(BASE, Front);
    s.ally_skill_points.initial = 0;
    s.allies[0].initial_hp = 600.;
    let mut s = install(s, build(BASE));
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, None)]);
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, OWNER).hp, 540.);
    close(state(&r, evey(&s)).hp, 500.);
    close(memoria(&r), 1. + 2. + 2.);
    close(damage(&r), 375.);
}

#[test]
fn second_eidolon_adds_two_per_gain_including_distinct_hp_and_skill_events() {
    let mut b = build(BASE);
    b.eidolons = 2;
    let mut s = install(raw(BASE, Front), b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, None)]);
    close(memoria(&r), 3. + 4. + 4.);
}

#[test]
fn front_technique_starts_with_one_more_memoria_without_paying_hp() {
    let mut b = build(BASE);
    b.technique = true;
    let s = install(raw(BASE, Front), b);
    let r = simulate(&s, 42).unwrap();
    close(memoria(&r), 2.);
    close(state(&r, OWNER).hp, 1000.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn back_turn_consumes_both_health_pools_and_heals_only_the_front() {
    for (stars, rate) in [(1, 0.8), (2, 1.2), (3, 1.6), (4, 2.)] {
        let mut s = raw(S2, Back);
        s.allies[1].stats.max_hp = 3000.;
        s.allies[1].initial_hp = 100.;
        let mut b = build(S2);
        b.stars = stars;
        let mut s = install(s, b);
        s.max_av = 10000. / s.mechanics.memosprites[0].unit.stats.speed + 0.01;
        s.max_actions = 12;
        let r = simulate(&s, 42).unwrap();
        close(memoria(&r), 8.);
        close(state(&r, OWNER).hp, 500.);
        close(state(&r, evey(&s)).hp, 250.);
        close(state(&r, FRIEND).hp, 100. + rate * 750.);
    }
}

#[test]
fn opening_ultimate_enables_darkest_riddle_without_a_turn_start_charge_loss() {
    let mut b = build(BASE);
    b.initial_energy = Some(240.);
    let mut s = install(raw(BASE, Front), b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, None)]);
    let u = state(&r, OWNER);
    assert!(u.modifiers.iter().any(|m| m.id == "evernight.darkest"));
    assert!(u
        .modifiers
        .iter()
        .any(|m| m.id == "evernight.charge" && m.stacks == 2));
    assert!(target_loss(&r, ENEMY) >= 1500.);
    assert!(target_loss(&r, UnitId(3)) >= 1500.);
}

fn stacks(r: &BattleResult, owner: UnitId, key: &str) -> u32 {
    state(r, owner)
        .modifiers
        .iter()
        .find(|m| m.id == key)
        .map_or(0, |m| m.stacks)
}

#[test]
fn chimera_strength_and_personal_condition_apply_only_to_participating_units() {
    for row in [Front, Back] {
        let scenario = |reverse: bool, active: bool| {
            let mut s = elation_scene(
                vec![
                    (unit(OWNER, 100.), row),
                    (unit(FRIEND, 90.), Back),
                    (unit(ENEMY, 50.), Front),
                ],
                1,
                false,
            );
            add_elements(&mut s, &[Element::Ice, Element::Wind]);
            let mut team = vec![build_at(FRIEND, 140502, Some(0.))];
            if active {
                team.push(build(S2));
            }
            if reverse {
                team.reverse();
            }
            let t = TeamBuild {
                evernight_chimera_stars: 1,
                anaxa_chimera_stars: 2,
                ..Default::default()
            };
            s.install_lineup_with_fixed_allies(&team, t).unwrap();
            s
        };
        for active in [false, true] {
            let s = scenario(false, active);
            let p = &s.mechanics.currency_wars;
            assert!(s.mechanics.roster_only.contains(&1));
            for value in [
                p[1].basic_bonus,
                p[1].skill_bonus,
                p[1].front.bonus,
                p[1].back.bonus,
                p[1].damage_bonus,
            ] {
                close(value, 0.);
            }
            close(p[2].basic_bonus, 0.32);
            close(p[2].skill_bonus, 0.32);
            close(p[2].front.bonus, 0.2);
            close(p[2].back.bonus, 0.2);
            close(p[2].damage_bonus, if active { 0.08 } else { 0. });
            assert_eq!(
                format!("{p:?}"),
                format!("{:?}", scenario(true, active).mechanics.currency_wars)
            );
        }
    }
}

#[test]
fn invalid_chimera_rolls_back_both_modifiers_and_allows_retry() {
    let mut s = raw(S2, Front);
    let t = TeamBuild {
        anaxa_chimera_stars: 3,
        evernight_chimera_stars: 4,
        ..Default::default()
    };
    super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(&[build(S2)], t)
    });
    let s = install(s, build(S2));
    close(s.mechanics.currency_wars[1].basic_bonus, 0.);
    close(s.mechanics.currency_wars[1].skill_bonus, 0.);
}

#[test]
fn third_back_turn_follows_up_before_the_next_normal_turn_and_recovers_both() {
    let mut s = install(raw(S2, Back), build(S2));
    s.max_actions = 12;
    let interval = 10000. / s.mechanics.memosprites[0].unit.stats.speed;
    s.max_av = interval * 2. + 0.01;
    let before = simulate(&s, 59).unwrap();
    close(memoria(&before), 16.);
    close(state(&before, OWNER).hp, 1.);
    close(state(&before, evey(&s)).hp, 1.);
    s.max_av = interval * 3. + 0.01;
    let r = simulate(&s, 59).unwrap();
    assert_eq!(r.actions, before.actions + 2);
    close(state(&r, OWNER).hp, 1000.);
    close(state(&r, evey(&s)).hp, 500.);
    close(memoria(&r), 0.);
    assert_eq!(stacks(&r, OWNER, "evernight.darkest"), 1);
    assert_eq!(stacks(&r, ENEMY, "evernight.vulnerability"), 1);
    assert!(state(&r, evey(&s)).alive);
}

#[test]
fn healing_stops_when_the_two_costs_hit_their_minimum() {
    let mut s = raw(S2, Back);
    s.allies[1].stats.max_hp = 5000.;
    s.allies[1].initial_hp = 10.;
    let mut s = install(s, build(S2));
    s.max_av = 2. * 10000. / s.mechanics.memosprites[0].unit.stats.speed + 0.01;
    s.max_actions = 10;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, FRIEND).hp, 10. + 0.8 * (999. + 499.));
}

#[test]
fn evey_uses_the_full_balance_then_exits_and_can_be_summoned_again() {
    use battle_core::{decision::DecisionPoint, engine::BattleStep};
    for (n, balance, charges, present) in [
        (3, 17., 2, true),
        (4, 2., 1, false),
        (5, 18., 1, true),
        (6, 2., 0, false),
        (7, 6., 0, true),
    ] {
        let mut b = build(BASE);
        b.initial_energy = Some(240.);
        let mut s = install(raw(BASE, Front), b);
        s.max_actions = n;
        let mut session = BattleSession::new(&s, 42).unwrap();
        let mut opened = false;
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            let id = d.id;
            let op = d
                .legal
                .iter()
                .find(|op| {
                    if op.actor != 0 {
                        return true;
                    }
                    matches!(s.allies[0].actions[op.action].kind, Skill | Ultimate)
                })
                .cloned();
            if d.point == DecisionPoint::Insert && (opened || op.is_none()) {
                session.submit(id, None).unwrap();
            } else {
                if d.point == DecisionPoint::Insert {
                    opened = true;
                }
                session.submit(id, Some(op.unwrap())).unwrap();
            }
        }
        let r = session.into_result().unwrap();
        close(memoria(&r), balance);
        assert_eq!(stacks(&r, OWNER, "evernight.charge"), charges);
        // 场上没有其他召唤者。历次长夜的实例都保留在结果中，只有最后一次召唤可能存活。
        let sprites: Vec<_> = r
            .units
            .iter()
            .filter(|u| u.ally && u.id != OWNER && u.id != FRIEND)
            .collect();
        assert_eq!(sprites.len(), (n as usize - 1) / 2);
        assert_eq!(sprites[0].id, evey(&s));
        assert_eq!(
            sprites.iter().filter(|u| u.alive).count(),
            usize::from(present)
        );
        let current = sprites.last().unwrap();
        assert_eq!(current.alive, present);
        if n >= 5 {
            assert_ne!(current.id, evey(&s));
            assert!(!sprites[0].alive);
        }
        assert_eq!(stacks(&r, OWNER, "evernight.present"), u32::from(present));
        assert_eq!(stacks(&r, OWNER, "evernight.darkest"), u32::from(n < 7));
        assert_eq!(
            stacks(&r, ENEMY, "evernight.vulnerability"),
            u32::from(n < 7)
        );
        if n >= 4 {
            assert!(damage(&r) > 5000.);
        }
        if present {
            close(current.max_hp, 500.);
        }
    }
}

#[test]
fn rerolling_a_party_with_cyrene_keeps_each_summon_owned_by_its_caster() {
    for season in [false, true] {
        let setup = |reverse: bool| {
            let mut s = raw(if season { S2 } else { BASE }, Front);
            let mut c = build_at(FRIEND, if season { 141502 } else { 1415 }, None);
            c.levels.memosprite_skill = 6;
            c.levels.memosprite_talent = 6;
            let mut roster = [c, build(if season { S2 } else { BASE })];
            if reverse {
                roster.reverse()
            }
            s.install_lineup(&roster, TeamBuild::default()).unwrap();
            s.max_av = 750.;
            s.max_actions = 30;
            s
        };
        let first = setup(false);
        let second = setup(true);
        assert_eq!(first.mechanics.memosprites.len(), 2);
        let left = simulate(&first, 57).unwrap();
        let right = simulate(&second, 57).unwrap();
        close(memoria(&left), memoria(&right));
        close(damage(&left), damage(&right));
        assert_eq!(left.actions, right.actions);
        verify_replay(&first, 59);
    }
}

#[test]
fn boothill_supplies_break_effect_to_evey_exactly_once() {
    let run = |count, gauge| {
        let mut s = raw(S2, Front);
        add_elements(&mut s, &[Element::Physical, Element::Ice]);
        for foe in &mut s.waves[0] {
            foe.stats.toughness_broken = false;
            s.mechanics.toughness.insert(foe.id, gauge);
            s.mechanics.max_toughness.insert(foe.id, 20.);
            s.mechanics
                .natural_weaknesses
                .insert(foe.id, vec![Element::Ice]);
        }
        let mut owner = build(S2);
        owner.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        let team = TeamBuild {
            boothill_pocket: count,
            ..Default::default()
        };
        s.install_lineup(&[owner, build_at(FRIEND, 131502, Some(0.))], team)
            .unwrap();
        s.max_actions = 1;
        damage(&simulate(&s, 42).unwrap())
    };
    // 两场只有韧性不同。单独取出击破伤害，排除长夜本身的技能倍率。
    for (pockets, expected) in [(0, 125.), (1, 131.25), (10, 187.5), (20, 250.)] {
        close(run(pockets, 10.) - run(pockets, 20.), expected);
    }
}

#[test]
fn unmarked_evey_prefers_two_neighbors_even_if_the_leftmost_enemy_is_wounded() {
    for id in [BASE, S2] {
        let mut s = elation_scene(
            vec![(unit(OWNER, 200.), Front), (unit(FRIEND, 5.), Front)],
            3,
            id == BASE,
        );
        add_elements(&mut s, &[Element::Ice]);
        s.waves[0][0].initial_hp *= 0.1;
        let s = install(s, build(id));
        let r = simulate(&s, 42).unwrap();
        let loss = |i: usize| {
            let foe = &s.waves[0][i];
            foe.initial_hp - state(&r, foe.id).hp
        };
        close(loss(0), 0.);
        assert!(loss(1) > 0.);
        close(loss(2), 0.);
    }
}

#[test]
fn evey_counts_only_live_neighbors_around_a_vacated_slot() {
    for id in [BASE, S2] {
        let mut s = elation_scene(
            vec![(unit(OWNER, 200.), Front), (unit(FRIEND, 5.), Front)],
            4,
            id == BASE,
        );
        add_elements(&mut s, &[Element::Ice]);
        s.waves[0][1].initial_hp = 1.;
        s.mechanics.register_trigger(Trigger::new(
            FRIEND,
            BattleEvent::BattleStart,
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 10.,
                hits: 1,
                can_crit: false,
                target: Target::EnemyLowestHp,
            }],
        ));
        let s = install(s, build(id));
        let r = simulate(&s, 42).unwrap();
        assert!(!state(&r, UnitId(3)).alive);
        close(target_loss(&r, ENEMY), 0.);
        assert!(target_loss(&r, UnitId(4)) > 0.);
        close(target_loss(&r, UnitId(5)), 0.);
    }
}

#[test]
fn eveys_burst_uses_enemy_rank_even_when_another_enemy_has_patron() {
    for (id, cipher) in [(BASE, 1406), (S2, 140602)] {
        for (patron, elite) in [(ENEMY, UnitId(3)), (UnitId(3), ENEMY)] {
            let mut s = raw(id, Front);
            s.waves[0][patron.index() - ENEMY.index()].stats.max_hp = 120000.;
            s.mechanics.elite_enemies.insert(elite);
            s.max_av = 900.;
            let mut b = build(id);
            b.eidolons = 2;
            s.install_lineup(
                &[b, build_at(FRIEND, cipher, Some(0.))],
                TeamBuild::default(),
            )
            .unwrap();
            s.max_actions = 5;
            let before = simulate(&s, 42).unwrap();
            assert!(state(&before, patron)
                .modifiers
                .iter()
                .any(|m| m.id == "cipher/patron"));
            assert!(target_loss(&before, patron) > target_loss(&before, elite));
            s.max_actions = 6;
            let after = simulate(&s, 42).unwrap();
            let delta = |i| state(&before, i).hp - state(&after, i).hp;
            assert!(delta(patron) > 0.);
            close(delta(elite), 2. * delta(patron));
        }
    }
}
