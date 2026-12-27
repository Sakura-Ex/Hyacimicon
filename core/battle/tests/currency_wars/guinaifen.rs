//! 051 桂乃芬。以攻击力 10、零抗性和无暴击区分直接伤害、灼烧和吞火。
use super::{add_elements, build_at, enemy_loss as loss, play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const G: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const F: UnitId = UnitId(2);
const BASE: u32 = 1210;
const S2: u32 = 121002;

fn build(id: u32) -> CharacterBuild {
    build_at(G, id, Some(0.))
}

fn scene(b: CharacterBuild, row: BattleRow, n: usize, actions: u32) -> Scenario {
    let mut s = quantum_scene(vec![(unit(G, 100.), row), (unit(A, 1.), Front)], n);
    add_elements(&mut s, &[Element::Fire]);
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    s.max_actions = actions;
    s.max_av = 2000.;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

fn layers(r: &BattleResult, id: UnitId, ticks: u32) -> u32 {
    state(r, id)
        .modifiers
        .iter()
        .filter(|m| m.source == EventId::Unit(G) && m.remaining_ticks == Some(ticks))
        .map(|m| m.stacks)
        .sum()
}

#[test]
fn untraced_basic_only_hits_the_selected_enemy() {
    let r = play(
        &scene(build(BASE), Front, 2, 1),
        &[(0, Basic, Some(UnitId(3)))],
    );
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 10.);
    assert_eq!(layers(&r, UnitId(3), 2), 0);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, G).energy, 20.);
}

#[test]
fn skill_burns_the_chosen_center_and_only_its_neighbors() {
    let r = play(
        &scene(build(BASE), Front, 4, 1),
        &[(0, Skill, Some(UnitId(3)))],
    );
    for (i, amount) in [4., 12., 4., 0.].into_iter().enumerate() {
        close(loss(&r, i), amount);
        assert_eq!(layers(&r, UnitId(2 + i), 2), u32::from(i < 3));
    }
    assert_eq!(r.ally_skill_points, 2);
    close(state(&r, G).energy, 30.);
}

#[test]
fn ultimate_detonates_only_burned_enemies_without_spending_duration() {
    let mut b = build(BASE);
    b.initial_energy = Some(90.);
    let r = play(
        &scene(b, Front, 3, 2),
        &[(0, Skill, Some(F)), (0, Ultimate, None)],
    );
    for (i, first) in [12., 4., 0.].into_iter().enumerate() {
        close(
            loss(&r, i),
            first + 12. + if i < 2 { 21.8208 * 0.92 * 1.07 } else { 0. },
        );
        assert_eq!(layers(&r, UnitId(2 + i), 2), u32::from(i < 2));
        assert_eq!(layers(&r, UnitId(2 + i), 3), u32::from(i < 2));
    }
}

#[test]
fn natural_burn_applies_firekiss_before_damage_and_refunds_at_e4() {
    for rank in [0, 4] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let mut s = scene(b, Front, 1, 2);
        s.waves[0][0].stats.speed = 75.;
        let r = play(&s, &[(0, Skill, Some(F))]);
        close(state(&r, G).energy, if rank == 0 { 30. } else { 32. });
        assert_eq!(layers(&r, F, 1), 1);
        if rank == 0 {
            close(loss(&r, 0), 12. + 1.07 * 21.8208);
        }
    }
}

#[test]
fn opening_advance_and_four_technique_hits_are_independent() {
    for advance in [false, true] {
        let mut b = build(BASE);
        b.traces.b2 = advance;
        b.technique = true;
        let r = play(&scene(b, Front, 1, 1), &[(0, Basic, Some(F))]);
        close(r.elapsed_av, if advance { 75. } else { 100. });
        assert_eq!(layers(&r, F, 3), 3);
    }
}

#[test]
fn sixth_rank_adds_a_fourth_firekiss_stack() {
    let mut b = build(BASE);
    b.eidolons = 6;
    b.technique = true;
    let r = play(&scene(b, Front, 1, 1), &[(0, Basic, Some(F))]);
    assert_eq!(layers(&r, F, 3), 4);
}

#[test]
fn one_attack_applies_one_mark_per_enemy_even_after_repeated_bounces() {
    for row in [Front, Back] {
        for stars in 1..=4 {
            let mut b = build(S2);
            b.stars = stars;
            let s = scene(b, row, 1, 1);
            let r = if row == Front {
                play(&s, &[(0, Skill, Some(F))])
            } else {
                simulate(&s, 42).unwrap()
            };
            assert_eq!(layers(&r, F, 3), 1);
            let i = usize::from(stars - 1);
            let atk = 10. * [1.4, 1.6, 1.9, 2.2][i];
            let hits = f64::from(stars + 2);
            let factor = [1., 1.25, 1.8, 2.8][i];
            close(
                loss(&r, 0),
                atk * factor
                    * 5.
                    * [1., 1.6, 2.2, 2.8][i]
                    * if row == Front {
                        1.6 + 0.4 * hits
                    } else {
                        2.4 + 1.2 * hits
                    },
            );
        }
    }
}

#[test]
fn fixed_seed_replays_each_rank_and_star_without_mutating_the_scene() {
    for row in [Front, Back] {
        for stars in 1..=4 {
            for rank in 0..=6 {
                let mut b = build(S2);
                b.stars = stars;
                b.eidolons = rank;
                let s = scene(b, row, 4, 12);
                let r = simulate(&s, 37).unwrap();
                assert_eq!(r.actions, 12);
                assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 37).unwrap()));
            }
        }
    }
}

#[test]
fn second_rank_checks_each_targets_existing_burn_before_refresh() {
    let mut b = build(BASE);
    b.eidolons = 2;
    b.initial_energy = Some(60.);
    let r = play(
        &scene(b, Front, 3, 3),
        &[
            (0, Skill, Some(F)),
            (0, Skill, Some(UnitId(4))),
            (0, Ultimate, None),
        ],
    );
    // 两次扩散只有中间一人被重复灼烧。两侧的首次灼烧保持原倍率。
    for (i, direct, bonus) in [(0, 24., 0.), (1, 20., 4.), (2, 24., 0.)] {
        close(loss(&r, i), direct + (21.8208 + bonus) * 0.92 * 1.07);
    }
}

#[test]
fn foreign_burn_counts_for_firekiss_but_not_for_fourth_rank_energy() {
    use battle_core::modifiers::Property;
    let mut b = build(BASE);
    b.eidolons = 4;
    b.initial_energy = Some(120.);
    let mut s = scene(b, Front, 1, 1);
    for element in [Element::Fire, Element::Thunder] {
        add_elements(&mut s, &[element]);
        let key = if element == Element::Fire {
            "peer_fire"
        } else {
            "peer_thunder"
        };
        let status = timed_status(
            &mut s,
            key,
            StatusKind::Debuff,
            2,
            &[Property::Dot(element)],
            None,
            Target::AllEnemies,
        )
        .unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut(&format!("cw/status/{key}"))
            .unwrap()
            .lifetime
            .as_mut()
            .unwrap()
            .event = BattleEvent::NormalTurnStartEnd;
        s.mechanics
            .triggers
            .push(Trigger::new(A, BattleEvent::BattleStart, vec![status]));
    }
    let r = play(&s, &[(0, Ultimate, None)]);
    close(loss(&r, 0), 12. + 10. * 0.92 * 1.07);
    close(state(&r, G).energy, 5.);
    assert_eq!(layers(&r, F, 3), 1);
}

#[test]
fn front_basic_can_apply_two_marks_and_never_exceeds_five() {
    use battle_core::modifiers::Property;
    let mut b = build(S2);
    b.traces.b1 = true;
    for count in 1..=3 {
        let mut s = scene(b.clone(), Front, 1, count);
        let hit = timed_status(
            &mut s,
            "guinaifen_hit",
            StatusKind::Buff,
            6,
            &[Property::EffectHit],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.mechanics
            .triggers
            .push(Trigger::new(A, BattleEvent::BattleStart, vec![hit]));
        let r = play(&s, &vec![(0, Basic, Some(F)); count as usize]);
        assert_eq!(layers(&r, F, 3), (count * 2).min(5));
    }
}

#[test]
fn back_firekiss_starts_after_the_first_tick_and_e2_adds_sixty_points() {
    for rank in [0, 2] {
        let mut b = build(S2);
        b.eidolons = rank;
        let mut s = scene(b, Back, 1, 2);
        s.waves[0][0].stats.speed = 120.;
        let r = simulate(&s, 42).unwrap();
        let burn = if rank == 0 { 4.8 } else { 5.4 };
        close(loss(&r, 0), 14. * 5. * (2.4 + 3. * 1.2 + burn));
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn sharing_one_burn_does_not_pay_fourth_rank_twice() {
    let mut b = build(BASE);
    b.eidolons = 4;
    let mut s = scene(b, Front, 2, 2);
    s.waves[0][0].stats.speed = 75.;
    let mut link = damage_mark(&mut s, "link", 0.);
    let Effect::AddModifier { target, .. } = &mut link else {
        unreachable!()
    };
    *target = Target::AllEnemies;
    s.mechanics.team_damage_shares.insert("link".into(), None);
    s.mechanics
        .triggers
        .push(Trigger::new(A, BattleEvent::BattleStart, vec![link]));
    let r = play(&s, &[(0, Skill, Some(F))]);
    // 分摊按各自易伤结算。第二个敌人尚未自然跳伤，只有首敌持有吞火。
    let direct = (13.2 + 4.4) / 2.;
    let dot = 24.00324 / 2.;
    close(loss(&r, 0), direct + dot * 1.07);
    close(loss(&r, 1), direct + dot);
    close(state(&r, G).energy, 32.);
}

#[test]
fn second_rank_refresh_uses_first_attack_panel_and_current_burn_ratio() {
    use battle_core::modifiers::Property;
    let mut b = build(BASE);
    b.initial_energy = Some(60.);
    b.eidolons = 2;
    let mut s = scene(b, Front, 1, 3);
    let boost = timed_status(
        &mut s,
        "late_buff",
        StatusKind::Buff,
        3,
        &[Property::AttackAddedRatio],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let mut once = Trigger::new(G, BattleEvent::AfterAttack, vec![boost]);
    once.uses = 1;
    s.mechanics.triggers.push(once);
    let r = play(
        &s,
        &[
            (0, Skill, Some(F)),
            (0, Skill, Some(F)),
            (0, Ultimate, None),
        ],
    );
    close(loss(&r, 0), 12. + 24. + 24. + (21.8208 + 4.) * 0.92 * 1.07);
}

#[test]
fn mixed_team_replays_with_the_same_owners_in_either_install_order() {
    for row in [Front, Back] {
        let mut s = quantum_scene(
            vec![
                (unit(G, 100.), row),
                (unit(A, 110.), Front),
                (unit(UnitId(2), 105.), Front),
            ],
            3,
        );
        add_elements(
            &mut s,
            &[
                Element::Fire,
                Element::Ice,
                Element::Imaginary,
                Element::Physical,
                Element::Thunder,
                Element::Wind,
            ],
        );
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e9;
            foe.initial_hp = foe.stats.max_hp;
        }
        s.max_actions = 25;
        s.max_av = 2000.;
        s.ally_skill_points.initial = 3;
        let mut builds = [
            build(S2),
            build_at(A, 151002, Some(0.)),
            build_at(UnitId(2), 121202, Some(0.)),
        ];
        let mut reversed = s.clone();
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        builds.reverse();
        reversed
            .install_lineup(&builds, TeamBuild::default())
            .unwrap();
        for seed in [8, 42, 1210] {
            let r = simulate(&s, seed).unwrap();
            assert_eq!(r.actions, 25);
            assert_eq!(
                format!("{r:?}"),
                format!("{:?}", simulate(&reversed, seed).unwrap())
            );
        }
    }
}

#[test]
fn low_health_elite_can_tie_the_skill_before_weakness_targeting() {
    for id in [BASE, S2] {
        for (points, left) in [(1, 2), (2, 3), (3, 2)] {
            let mut s = scene(build(id), Front, 1, 1);
            s.ally_skill_points.initial = points;
            s.mechanics.elite_enemies.insert(F);
            s.mechanics
                .natural_weaknesses
                .insert(F, vec![Element::Quantum]);
            let foe = &mut s.waves[0][0];
            foe.initial_hp = foe.stats.max_hp * 0.1;
            foe.stats.toughness_broken = false;
            assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
        }
    }
}
