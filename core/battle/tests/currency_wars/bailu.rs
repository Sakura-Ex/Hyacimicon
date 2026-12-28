//! 白露。治疗者生命 1000、攻击 10，关闭暴击与幸运一击。
use super::{add_elements, build_at, enemy_loss, play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const BASE: u32 = 1211;
const S2: u32 = 121102;
fn build(id: u32) -> CharacterBuild {
    build_at(UnitId(0), id, Some(0.))
}
fn raw(row: BattleRow) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(UnitId(0), 100.), row),
            (unit(UnitId(1), 1.), Front),
            (unit(UnitId(2), 1.), Front),
        ],
        3,
    );
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    add_elements(&mut s, &[Element::Thunder, Element::Physical]);
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn hit(slot: usize, amount: f64) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot { row: Front, slot },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(amount, Target::ContextTarget)],
    }
}
fn incoming(s: &mut Scenario, hits: Vec<Effect>, count: usize) {
    let f = &mut s.waves[0][1];
    f.stats.speed = 1000.;
    f.actions = vec![action("incoming", hits)];
    s.max_actions = 50;
    s.max_av = 10. * count as f64 + 1.;
}
#[test]
fn front_basic_and_bouncing_skill_keep_separate_costs_and_targets() {
    for id in [BASE, S2] {
        let mut s = raw(Front);
        for u in &mut s.allies {
            u.initial_hp = 1.;
        }
        let s = install(s, build(id));
        let mut fight = BattleSession::new(&s, 42).unwrap();
        let _ = super::next_decision(&mut fight);
        let other = fight.fork().unwrap();
        let basic = super::play_steps(&s, fight, &[(0, Basic, Some(UnitId(5)))]);
        let skill = super::play_steps(&s, other, &[(0, Skill, Some(UnitId(1)))]);
        close(enemy_loss(&basic, 0), 0.);
        close(enemy_loss(&basic, 2), if id == BASE { 10. } else { 20. });
        close(state(&basic, UnitId(0)).energy, 20.);
        close(state(&skill, UnitId(0)).energy, 30.);
        assert_eq!(basic.ally_skill_points, 4);
        assert_eq!(skill.ally_skill_points, 2);
        assert!(state(&skill, UnitId(1)).hp >= 430.);
        let healed = [UnitId(1), UnitId(0), UnitId(2)]
            .into_iter()
            .map(|id| state(&skill, id).hp - 1.)
            .sum::<f64>();
        // 同一人连中三次时会溢出，另有单人用例检查三段总量。
        assert!(healed >= 999.);
        assert!(healed <= 429. * (1. + 0.85 + 0.85 * 0.85) + 1e-6);
    }
}
#[test]
fn bounces_can_repeat_and_decay_multiplicatively() {
    let mut s = quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 1);
    add_elements(&mut s, &[Element::Thunder]);
    s.ally_skill_points.initial = 3;
    s.allies[0].stats.max_hp = 5000.;
    s.allies[0].initial_hp = 100.;
    let r = play(&install(s, build(BASE)), &[(0, Skill, Some(UnitId(0)))]);
    close(
        state(&r, UnitId(0)).hp,
        100. + 897. * (1. + 0.85 + 0.85 * 0.85),
    );
}
#[test]
fn invigoration_counts_attacks_not_damage_packets_and_respects_traces() {
    for (extra, reduce) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut b = build(BASE);
        b.technique = true;
        b.traces.b2 = extra;
        b.traces.b3 = reduce;
        let mut s = raw(Front);
        s.allies[1].initial_hp = 400.;
        incoming(&mut s, vec![hit(1, 50.); 2], 3);
        let r = simulate(&install(s, b), 42).unwrap();
        let reduction = if reduce { 0.1 } else { 0. };
        let charges = if extra { 3. } else { 2. };
        close(
            state(&r, UnitId(1)).hp,
            400. - 300. + charges * (198. + 100. * reduction),
        );
        close(state(&r, UnitId(2)).hp, 1000.);
    }
}
#[test]
fn ultimate_heals_the_team_and_grants_invigoration_without_technique() {
    for rank in [0, 2, 5] {
        let mut s = raw(Front);
        for u in &mut s.allies {
            u.initial_hp = 100.;
        }
        let mut b = build(BASE);
        b.eidolons = rank;
        b.initial_energy = Some(100.);
        let r = play(&install(s, b), &[(0, Ultimate, None)]);
        for id in [UnitId(1), UnitId(0), UnitId(2)] {
            close(
                state(&r, id).hp,
                100. + if rank >= 5 { 544.5 } else { 495. },
            );
        }
        close(state(&r, UnitId(0)).energy, 5.);
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn lethal_rescue_is_shared_across_the_team_and_e6_adds_one_use() {
    for rank in [0, 5, 6] {
        let mut s = raw(Front);
        let mut b = build(BASE);
        b.eidolons = rank;
        incoming(&mut s, vec![hit(1, 2000.), hit(2, 2000.)], 1);
        let r = simulate(&install(s, b), 42).unwrap();
        let mut hp = [state(&r, UnitId(1)).hp, state(&r, UnitId(2)).hp];
        hp.sort_by(f64::total_cmp);
        let heal = if rank == 0 { 660. } else { 726. };
        close(hp[1], heal);
        close(hp[0], if rank == 6 { heal } else { 0. });
        close(state(&r, UnitId(0)).hp, 1000.);
    }
}
#[test]
fn bailu_cannot_rescue_herself() {
    let mut s = raw(Front);
    incoming(&mut s, vec![hit(0, 2000.)], 1);
    let r = simulate(&install(s, build(BASE)), 42).unwrap();
    close(state(&r, UnitId(0)).hp, 0.);
}
#[test]
fn invigoration_expiry_grants_energy_only_at_full_health_with_e1() {
    for (rank, hp, gain) in [(0, 1000., 0.), (1, 999., 0.), (1, 1000., 8.)] {
        let mut b = build(BASE);
        b.technique = true;
        b.eidolons = rank;
        let mut s = raw(Front);
        s.allies[1].initial_hp = hp;
        s.allies[1].stats.speed = 500.;
        s.allies[1].actions = vec![idle()];
        s.max_actions = 10;
        s.max_av = 41.;
        let r = simulate(&install(s, b), 42).unwrap();
        close(state(&r, UnitId(1)).energy, gain);
        close(state(&r, UnitId(2)).energy, 0.);
    }
}

#[test]
fn back_bounces_only_on_front_and_scales_with_each_star() {
    for (stars, speed, first) in [
        (1, 160., 480.),
        (2, 200., 720.),
        (3, 240., 960.),
        (4, 280., 1200.),
    ] {
        let mut s = raw(Back);
        s.allies[0].initial_hp = 100.;
        for u in &mut s.allies[1..] {
            u.stats.max_hp = 10000.;
            u.initial_hp = 100.;
        }
        let mut b = build(S2);
        b.stars = stars;
        let mut baseline = s.clone();
        baseline.max_av = 1.;
        let start = simulate(&install(baseline, b.clone()), 42).unwrap();
        let r = play(&install(s, b), &[]);
        close(r.elapsed_av, 10000. / speed);
        close(state(&r, UnitId(0)).hp, 100.);
        assert_eq!(r.ally_skill_points, 3);
        let total = [UnitId(1), UnitId(2)]
            .into_iter()
            .map(|id| state(&r, id).hp - state(&start, id).hp)
            .sum::<f64>();
        close(total, first * (1. + 0.85 + 0.85 * 0.85));
    }
}
#[test]
fn back_invigoration_is_permanent_and_heals_once_per_attack() {
    for (stars, bonus, heal) in [
        (1, 0.12, 240.),
        (2, 0.15, 360.),
        (3, 0.18, 480.),
        (4, 0.21, 600.),
    ] {
        let mut s = raw(Back);
        let mut b = build(S2);
        b.stars = stars;
        s.allies[1].stats.max_hp = 10000.;
        s.allies[1].initial_hp = 10000.;
        incoming(&mut s, vec![hit(0, 500.); 2], 3);
        let r = simulate(&install(s, b), 42).unwrap();
        close(state(&r, UnitId(1)).max_hp, 10000. * (1. + bonus));
        close(
            state(&r, UnitId(1)).hp,
            10000. - 3. * (1000. * (1. - bonus) - heal),
        );
        close(state(&r, UnitId(0)).max_hp, 1000.);
    }
}
#[test]
fn back_rescue_budget_is_per_battle_and_includes_e6() {
    for (stars, rank, uses) in [(1, 0, 1), (2, 6, 2), (3, 0, 2), (4, 6, 3)] {
        for hits in [uses, uses + 1] {
            let mut s = raw(Back);
            let mut b = build(S2);
            b.stars = stars;
            b.eidolons = rank;
            incoming(&mut s, vec![hit(0, 3000.)], hits);
            s.waves[0][1].stats.speed = 2000.;
            s.max_av = 5. * hits as f64 + 1.;
            let r = simulate(&install(s, b), 42).unwrap();
            assert_eq!(
                state(&r, UnitId(1)).hp > 0.,
                hits <= uses,
                "{stars} {rank} {hits}"
            );
            close(state(&r, UnitId(2)).hp, 1000.);
        }
    }
}
#[test]
fn back_full_health_energy_cooldown_belongs_to_each_front_recipient() {
    for (turns, expected) in [(1, 8.), (3, 8.), (4, 16.)] {
        let mut s = raw(Back);
        let mut b = build(S2);
        b.eidolons = 1;
        for u in &mut s.allies[1..] {
            u.stats.speed = 1000.;
            u.actions = vec![idle()];
        }
        // 用一次低伤群攻让生息补满生命，再从下一个自然回合检查冷却。
        s.waves[0][0].stats.speed = 2000.;
        s.waves[0][0].actions = vec![action("fill", vec![damage(1., Target::AllEnemies)])];
        s.waves[0][0].actions[0].energy_cost = 1.;
        s.waves[0][0].initial_energy = 1.;
        s.waves[0][0].actions.push(idle());
        s.max_actions = 4 * turns;
        let r = simulate(&install(s, b), 42).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            close(state(&r, id).energy, expected);
        }
        close(state(&r, UnitId(0)).energy, 0.);
    }
}
#[test]
fn back_second_eidolon_boosts_reactive_healing() {
    let mut s = raw(Back);
    incoming(&mut s, vec![hit(0, 600.)], 1);
    let a = simulate(&install(s.clone(), build(S2)), 42).unwrap();
    let mut b = build(S2);
    b.eidolons = 2;
    let r = simulate(&install(s, b), 42).unwrap();
    close(
        state(&r, UnitId(1)).hp - state(&a, UnitId(1)).hp,
        240. * 0.15,
    );
}
#[test]
fn fifth_star_rolls_back_the_entire_team() {
    let mut s = raw(Back);
    let mut b = build(S2);
    b.stars = 5;
    super::rejected_install(&mut s, |s| {
        s.install_lineup_with_fixed_allies(
            &[build_at(UnitId(2), 110702, Some(0.)), b],
            TeamBuild::default(),
        )
    });
}
fn together(reverse: bool, rank: u8) -> Scenario {
    let mut s = raw(Back);
    let mut b = build(S2);
    b.eidolons = rank;
    let mut c = build_at(UnitId(2), 110702, Some(110.));
    c.eidolons = rank;
    let mut party = [b, c];
    if reverse {
        party.reverse();
    }
    s.install_lineup_with_fixed_allies(&party, TeamBuild::default())
        .unwrap();
    incoming(&mut s, vec![damage(200., Target::AllEnemies); 2], 1);
    s
}
#[test]
fn mixed_aoe_grants_one_heal_per_recipient_and_one_enhanced_counter_per_attack() {
    for rank in 0..=6 {
        let s = together(false, rank);
        let reverse = together(true, rank);
        let r = play(&s, &[(2, Ultimate, None)]);
        let other = play(&reverse, &[(2, Ultimate, None)]);
        for id in [
            UnitId(1),
            UnitId(0),
            UnitId(2),
            UnitId(3),
            UnitId(4),
            UnitId(5),
        ] {
            close(state(&r, id).hp, state(&other, id).hp);
            close(state(&r, id).energy, state(&other, id).energy);
        }
        let heal = if rank >= 2 { 276. } else { 240. };
        close(state(&r, UnitId(1)).hp, 1000. - 352. + heal);
        close(
            state(&r, UnitId(2)).dynamic_values[&"clara.charge".into()],
            if rank == 6 { 3. } else { 2. },
        );
        assert!(enemy_loss(&r, 1) > enemy_loss(&r, 0));
        assert!(enemy_loss(&r, 0) > 0.);
    }
}

#[test]
fn sharing_two_traits_grants_one_bonus_and_follows_the_member_not_the_headcount() {
    for (shared, other) in [(UnitId(1), UnitId(2)), (UnitId(2), UnitId(1))] {
        let mut s = raw(Back);
        let mut input = TeamBuild::default();
        for id in [UnitId(0), shared] {
            input.member_traits.insert(id, vec![100702, 200402]);
        }
        input.member_traits.insert(other, vec![200802]);
        s.install_lineup_with_fixed_allies(&[build(S2)], input)
            .unwrap();
        for (i, id) in [(1, UnitId(1)), (2, UnitId(2))] {
            let expected = if shared == id { 0.6 } else { 0. };
            close(
                s.mechanics.currency_wars[i].damage_bonus
                    - s.mechanics.currency_wars[if i == 1 { 2 } else { 1 }].damage_bonus,
                2. * expected - 0.6,
            );
        }
    }
}

#[test]
fn control_on_the_healer_prevents_lethal_rescue() {
    let mut s = raw(Front);
    let lock = restrict_turn(&mut s, "lock", Permission::Action, Target::AllEnemies, None);
    incoming(&mut s, vec![lock, hit(1, 3000.)], 1);
    let r = simulate(&install(s, build(BASE)), 42).unwrap();
    close(state(&r, UnitId(1)).hp, 0.);
}
#[test]
fn auto_skill_prefers_the_injured_ally_but_keeps_a_basic_at_full_health() {
    for hp in [10., 1000.] {
        let mut s = raw(Front);
        s.allies[1].initial_hp = hp;
        let r = simulate(&install(s, build(BASE)), 42).unwrap();
        if hp < 1000. {
            assert!(state(&r, UnitId(1)).hp >= 439.);
            assert_eq!(r.ally_skill_points, 2);
        } else {
            assert_eq!(r.ally_skill_points, 4);
        }
    }
}
#[test]
fn full_health_overheal_trace_raises_only_healed_targets_max_hp() {
    for enabled in [false, true] {
        let mut b = build(BASE);
        b.traces.b1 = enabled;
        let r = play(&install(raw(Front), b), &[(0, Skill, Some(UnitId(1)))]);
        close(
            state(&r, UnitId(1)).max_hp,
            if enabled { 1100. } else { 1000. },
        );
        for id in [UnitId(0), UnitId(2)] {
            assert!(state(&r, id).max_hp <= 1100.);
        }
    }
}
#[test]
fn fourth_eidolon_stacks_once_for_each_bounce_up_to_three() {
    for rank in [3, 4] {
        let mut s = quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 1);
        add_elements(&mut s, &[Element::Thunder]);
        s.ally_skill_points.initial = 3;
        let mut b = build(BASE);
        b.eidolons = rank;
        s.max_actions = 3;
        let r = play(
            &install(s, b),
            &[
                (0, Skill, Some(UnitId(0))),
                (0, Skill, Some(UnitId(0))),
                (0, Basic, Some(UnitId(1))),
            ],
        );
        close(enemy_loss(&r, 0), if rank == 4 { 13. } else { 10. });
    }
}
#[test]
fn invigoration_energy_on_exhaustion_is_neither_early_nor_duplicated() {
    for n in [1, 2, 3] {
        let mut b = build(BASE);
        b.technique = true;
        b.eidolons = 1;
        let mut s = raw(Front);
        incoming(&mut s, vec![hit(1, 10.)], n);
        let mut plain = b.clone();
        plain.eidolons = 0;
        let without = simulate(&install(s.clone(), plain), 42).unwrap();
        let r = simulate(&install(s, b), 42).unwrap();
        close(
            state(&r, UnitId(1)).energy - state(&without, UnitId(1)).energy,
            if n == 1 { 0. } else { 8. },
        );
    }
}

#[test]
fn ultimate_extends_existing_invigoration_by_one_recipient_turn() {
    for technique in [false, true] {
        let mut b = build(BASE);
        b.technique = technique;
        b.initial_energy = Some(100.);
        let mut s = raw(Front);
        s.allies[1].stats.speed = 500.;
        s.allies[1].actions = vec![idle()];
        incoming(&mut s, vec![hit(1, 300.)], 1);
        s.waves[0][1].stats.speed = 200.;
        s.max_av = 51.;
        let r = play(
            &install(s, b),
            &[(0, Ultimate, None), (1, Basic, None), (1, Basic, None)],
        );
        close(state(&r, UnitId(1)).hp, if technique { 898. } else { 700. });
    }
}

#[test]
fn extending_invigoration_preserves_consumed_hits_and_the_original_snapshot() {
    let mut b = build(BASE);
    b.technique = true;
    b.eidolons = 2;
    let mut s = raw(Front);
    incoming(&mut s, vec![hit(1, 300.)], 3);
    s.allies[2].stats.speed = 640.;
    s.allies[2].actions = vec![action(
        "supply",
        vec![Effect::Energy {
            amount: 100.,
            target: Target::AllAllies,
        }],
    )];
    let r = play(&install(s, b), &[(2, Basic, None), (0, Ultimate, None)]);
    // 第一次受击消耗一次。群疗补满后只剩一次，二魂不追溯旧生息。
    close(state(&r, UnitId(1)).hp, 1000. - 600. + 198.);
}

#[test]
fn automatic_reserves_the_last_point_for_a_demanding_ally() {
    for form in [BASE, S2] {
        for points in [1, 2] {
            let mut s = raw(Front);
            s.ally_skill_points.initial = points;
            s.allies[1].initial_hp = 200.;
            s.mechanics
                .auto_profiles
                .entry(UnitId(2))
                .or_default()
                .tags
                .insert(AutoTag::AlwaysNeedsPoint);
            let s = install(s, build(form));
            assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], 40);
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, if points == 1 { 2 } else { 1 });
            assert_eq!(state(&r, UnitId(1)).hp > 200., points == 2);
        }
    }
}

#[test]
fn basic_finishes_a_target_exactly_at_the_second_level_damage_threshold() {
    // 相邻两个可表示的生命值分别触发击倒与存活。普攻倍率沿用截距加等级乘积的计算顺序。
    for (id, attack) in [(BASE, 10.), (S2, 20.)] {
        let damage = attack * (0.4_f64 + 0.1 * 2.);
        for (life, killed) in [
            (damage, true),
            (f64::from_bits(damage.to_bits() + 1), false),
        ] {
            let mut b = build(id);
            b.levels.basic = 2;
            let mut s = raw(Front);
            let victim = s.waves[0][0].id;
            s.waves[0][0].initial_hp = life;
            let result = play(&install(s, b), &[(0, Basic, Some(victim))]);
            let target = state(&result, victim);
            assert_eq!(target.hp, life - damage);
            assert_eq!(target.hp == 0., killed);
        }
    }
}

#[test]
fn second_eidolon_starts_after_the_ultimate_and_boosts_the_next_heal() {
    let owner = UnitId(0);
    for id in [BASE, S2] {
        for (rank, bonus) in [(1, 1.), (2, 1.15)] {
            let mut s = quantum_scene(vec![(unit(owner, 100.), Front)], 1);
            add_elements(&mut s, &[Element::Thunder]);
            s.ally_skill_points.initial = 3;
            s.allies[0].stats.max_hp = 5000.;
            s.allies[0].initial_hp = 100.;
            let mut b = build(id);
            b.initial_energy = Some(100.);
            b.eidolons = rank;
            let mut scene = install(s, b);
            let first = play(&scene, &[(0, Ultimate, None)]);
            let unit = state(&first, owner);
            close(unit.hp, 100. + 1035.);
            let healing = unit.modifiers.iter().find(|m| m.id == "bailu.healing");
            assert_eq!(healing.is_some(), rank == 2);
            if let Some(m) = healing {
                assert_eq!(m.remaining_ticks, Some(2));
            }
            // 单人队伍让三段治疗落在同一人身上，避免随机弹射和溢出。
            scene.max_actions = 2;
            let next = play(&scene, &[(0, Ultimate, None), (0, Skill, Some(owner))]);
            close(
                state(&next, owner).hp - unit.hp,
                897. * (1. + 0.85 + 0.85 * 0.85) * bonus,
            );
        }
    }
}
