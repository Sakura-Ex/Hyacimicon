//! 4.8 缇宝。固定生命、关闭暴击和幸运一击，以手算结果检查时序。
use super::play;
use super::target_loss as loss;
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::{Back, Front};

const TRIBBIE: UnitId = UnitId(0);

fn build(id: u32) -> CharacterBuild {
    super::build_at(TRIBBIE, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(TRIBBIE, 100.), row),
            (unit(UnitId(1), 90.), Front),
            (unit(UnitId(2), 1.), Front),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    s.allies[1].actions = vec![action("double", vec![damage(10., Target::AllEnemies); 2])];
    for u in &s.waves[0] {
        s.mechanics
            .natural_weaknesses
            .insert(u.id, vec![Element::Quantum]);
    }
    s
}
fn scene(b: CharacterBuild, row: BattleRow, n: usize) -> Scenario {
    let mut s = raw(row, n);
    if b.id == 1403 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn ult(rank: u8, n: usize) -> Scenario {
    let mut b = build(1403);
    b.initial_energy = Some(120.);
    b.eidolons = rank;
    scene(b, Front, n)
}
const U: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Ultimate, None);
const A: (usize, ActionKind, Option<UnitId>) = (1, ActionKind::Basic, None);
const S: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Skill, None);
fn give_ult(s: &mut Scenario, i: usize) {
    let mut u = action("assist", vec![damage(10., Target::AllEnemies)]);
    u.kind = ActionKind::Ultimate;
    u.energy_cost = 50.;
    s.allies[i].initial_energy = 100.;
    s.allies[i].actions.push(u);
}
#[test]
fn basic_is_a_chosen_hp_blast() {
    let s = scene(build(1403), Front, 4);
    let r = play(&s, &[(0, ActionKind::Basic, Some(UnitId(5)))]);
    for (f, d) in [
        (UnitId(3), 0.),
        (UnitId(4), 150.),
        (UnitId(5), 300.),
        (UnitId(6), 150.),
    ] {
        close(loss(&r, f), d);
    }
    close(state(&r, TRIBBIE).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn skill_pays_once_and_grants_team_penetration() {
    let mut s = scene(build(1403), Front, 1);
    s.max_actions = 2;
    let r = play(&s, &[S, A]);
    close(loss(&r, UnitId(3)), 24.8);
    close(state(&r, TRIBBIE).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn technique_grants_numinosity_before_first_basic() {
    let mut b = build(1403);
    b.technique = true;
    let s = scene(b, Front, 1);
    let r = play(&s, &[(0, ActionKind::Basic, Some(UnitId(3)))]);
    close(loss(&r, UnitId(3)), 372.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn ultimate_opens_zone_before_its_own_damage_and_concentrates_on_one_enemy() {
    let mut s = ult(0, 3);
    s.waves[0][0].initial_hp -= 10.;
    s.waves[0][2].initial_hp -= 20.;
    let r = play(&s, &[U]);
    close(loss(&r, UnitId(3)), 400.);
    close(loss(&r, UnitId(5)), 410.);
    close(loss(&r, UnitId(4)), 390. + 3. * 156.);
    close(state(&r, TRIBBIE).energy, 5.);
}
#[test]
fn second_eidolon_adds_one_instance_and_amplifies_all_instances() {
    for (e, additional) in [(0, 120.), (2, 2. * 120. * 1.2)] {
        let r = play(&ult(e, 1), &[U]);
        let base = (300. + additional) * 1.3;
        close(loss(&r, UnitId(3)), if e == 0 { base } else { base * 1.24 });
    }
}
#[test]
fn trace_three_counts_unique_targets_instead_of_hits() {
    let mut b = build(1403);
    b.traces.b3 = true;
    let mut s = scene(b, Front, 3);
    s.max_actions = 2;
    let r = play(&s, &[S, A]);
    close(state(&r, TRIBBIE).energy, 30. + 30. + 3. * 1.5);
}
#[test]
fn trace_two_scales_with_the_whole_party() {
    let mut b = build(1403);
    b.traces.b2 = true;
    b.initial_energy = Some(120.);
    let s = scene(b, Front, 1);
    let r = play(&s, &[U]);
    close(state(&r, TRIBBIE).max_hp, 1270.);
}
#[test]
fn trace_two_uses_participant_hp_without_renumbering_the_roster() {
    let mut s = raw(Front, 1);
    s.allies[1].actions.clear();
    s.mechanics.currency_wars[1].row = Back;
    let mut b = build(140302);
    b.traces.b2 = true;
    b.initial_energy = Some(120.);
    s.install_lineup_with_fixed_allies(
        &[b, CharacterBuild::new(UnitId(1), 140202)],
        TeamBuild::default(),
    )
    .unwrap();
    assert_eq!(
        s.roster().map(|(i, u)| (i, u.id)).collect::<Vec<_>>(),
        [(0, TRIBBIE), (1, UnitId(1)), (2, UnitId(2))]
    );
    assert_eq!(s.participants().map(|(i, _)| i).collect::<Vec<_>>(), [0, 2]);
    assert!(!s.is_participant(3));
    assert!(s.add_light_speed_propeller(UnitId(1)).is_err());
    s.add_light_speed_propeller(UnitId(2)).unwrap();
    let r = play(&s, &[U]);
    // 缇宝与 b 各有 1000 生命，不参战的队友不计入 9% 转化。
    close(state(&r, TRIBBIE).max_hp, 1180.);
}

#[test]
fn two_allies_have_distinct_follow_up_allowances() {
    let mut b = build(1403);
    b.traces.b1 = true;
    let mut s = scene(b, Front, 1);
    give_ult(&mut s, 1);
    give_ult(&mut s, 2);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (1, ActionKind::Ultimate, None),
            (2, ActionKind::Ultimate, None),
        ],
    );
    close(loss(&r, UnitId(3)), 20. + 180. + 180. * 1.72);
    close(state(&r, TRIBBIE).energy, 10.);
}
#[test]
fn same_ally_cannot_trigger_twice_until_tribbie_uses_ultimate() {
    let mut s = ult(0, 1);
    give_ult(&mut s, 1);
    s.max_actions = 3;
    let a = (1, ActionKind::Ultimate, None);
    let r = play(&s, &[a, a]);
    close(loss(&r, UnitId(3)), 200.);
    s.max_actions = 5;
    let r = play(&s, &[a, U, a]);
    // 连续插入终结技先于已入队的两次追击结算。
    close(loss(&r, UnitId(3)), 10. + 546. + 169. + 2. * 390.);
    close(state(&r, TRIBBIE).energy, 15.);
}

fn war(stars: u8, row: BattleRow, n: usize) -> Scenario {
    let mut b = build(140302);
    b.stars = stars;
    scene(b, row, n)
}
#[test]
fn front_skill_uses_star_penetration_and_manual_sp() {
    for (stars, p) in [(1, 0.24), (2, 0.30), (3, 0.45)] {
        let mut s = war(stars, Front, 1);
        s.max_actions = 2;
        assert!(!s.mechanics.automatic_allies.contains(&TRIBBIE));
        let r = play(&s, &[S, A]);
        close(loss(&r, UnitId(3)), 20. * (1. + p));
        assert_eq!(r.ally_skill_points, 2);
    }
}
#[test]
fn backline_opens_for_free_and_charges_per_front_attack_and_distinct_victim() {
    for n in [1, 3] {
        let mut s = war(1, Back, n);
        s.max_actions = 2;
        assert!(s.mechanics.automatic_allies.contains(&TRIBBIE));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, TRIBBIE).energy, 30. + 2. + n as f64);
        assert_eq!(r.ally_skill_points, 3);
        close(loss(&r, UnitId(3)), 24.8);
    }
}
#[test]
fn opening_skill_and_fourth_eidolon_include_a_temporarily_untargetable_frontliner() {
    let mut s = raw(Back, 1);
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics.register_trigger_at(
        -90,
        Trigger::new(UnitId(1), BattleEvent::BattleStart, vec![hide]),
    );
    let mut b = build(140302);
    b.eidolons = 4;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    let effects = &state(&r, UnitId(1)).modifiers;
    for id in ["cw/status/hide", "tribbie.team", "tribbie.e4"] {
        assert!(effects.iter().any(|m| m.id == id), "{id} {effects:?}");
    }
}

#[test]
fn revelation_gives_phainon_one_coreflame_for_the_whole_team_skill() {
    let mut s = raw(Front, 1);
    s.mechanics.currency_wars.clear();
    s.allies[1].actions.clear();
    super::add_elements(&mut s, &[Element::Physical]);
    let p = super::build_at(UnitId(1), 1408, Some(0.));
    s.install_lineup_with_fixed_allies(&[build(1403), p], TeamBuild::default())
        .unwrap();
    let r = play(&s, &[S]);
    assert_eq!(state(&r, UnitId(1)).ultimate_resource, Some(1.));
}

#[test]
fn backline_opening_fills_the_last_thirty_energy_and_automatically_casts() {
    for (stars, strength, pen, hit, extra) in [
        (1, 1.75, 0.24, 0.3, 0.12),
        (2, 2.45, 0.30, 0.375, 0.15),
        (3, 4., 0.45, 0.54, 0.216),
    ] {
        let mut b = build(140302);
        b.stars = stars;
        b.initial_energy = None;
        let mut s = scene(b, Back, 1);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 0.);
        close(state(&r, TRIBBIE).energy, 5.);
        close(
            loss(&r, UnitId(3)),
            1000. * (hit + extra) * strength * 1.5 * (1. + pen) * 1.3,
        );
    }
}

#[test]
fn trace_two_updates_when_an_ally_gains_max_hp_during_zone() {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
    };
    let mut b = build(1403);
    b.traces.b2 = true;
    b.initial_energy = Some(120.);
    let mut s = scene(b, Front, 1);
    s.max_actions = 3;
    s.mechanics.modifier_definitions.insert(
        "more".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::MaxHpFlat,
                value: Expression::Constant { value: 500. },
            }],
        },
    );
    s.allies[1].actions[0].effects = vec![Effect::AddModifier {
        id: "more".into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1. },
    }];
    let r = play(&s, &[U, S, A]);
    close(state(&r, UnitId(1)).max_hp, 1500.);
    close(state(&r, TRIBBIE).max_hp, 1315.);
}

#[test]
fn zone_only_selects_among_attacked_targets() {
    let mut s = ult(0, 2);
    s.waves[0][0].initial_hp = 50000.;
    s.max_actions = 3;
    s.allies[1].actions[0].effects = vec![damage(10., Target::AbilityTarget); 2];
    let r = play(&s, &[U, S, (1, ActionKind::Basic, Some(UnitId(3)))]);
    close(loss(&r, UnitId(4)), 390. + 2. * 156.);
    close(
        50000. - state(&r, UnitId(3)).hp,
        390. + (20. + 120.) * 1.24 * 1.3,
    );
}

#[test]
fn rocket_parts_reject_legacy_values_on_either_row_and_leave_the_template_intact() {
    for row in [Front, Back] {
        let mut s = raw(row, 1);
        s.mechanics
            .dynamic_values
            .entry(TRIBBIE)
            .or_default()
            .insert("tribbie.parts".into(), 7.);
        let error = super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(&[build(140302)], TeamBuild::default())
        });
        assert!(error.contains("tribbie.parts"), "{error}");
    }
}

#[test]
fn the_triggering_ultimate_completes_the_fifth_rocket_before_follow_up() {
    let mut s = war(1, Front, 1);
    give_ult(&mut s, 1);
    // 第一动先由缇宝普攻取得第九枚，再由队友的终结技凑齐第十枚。
    s.allies[1].initial_energy = 0.;
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == ActionKind::Basic)
        .unwrap()
        .effects
        .push(Effect::Energy {
            target: Target::AllAllies,
            amount: 50.,
        });
    let steps = [
        (0, ActionKind::Basic, Some(UnitId(3))),
        (1, ActionKind::Ultimate, None),
    ];
    let first = play(&s, &steps[..1]);
    close(
        state(&first, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
        9.,
    );
    s.max_actions = 3;
    let r = play(&s, &steps);
    close(
        loss(&r, UnitId(3)) - loss(&first, UnitId(3)),
        10. + 1000. * 1.75 * 1.5 * (0.18 + 5. * 0.09),
    );
    close(
        state(&r, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
        1.,
    );
}

#[test]
fn a_lethal_rocket_does_not_redirect_later_missiles() {
    let fire = |fragile: Option<usize>| {
        let mut s = war(1, Front, 2);
        give_ult(&mut s, 1);
        s.max_actions = 2;
        if let Some(i) = fragile {
            // 终结技 10 + 追击群攻 472.5 后还活着，第一枚火箭就会击杀。
            s.waves[0][i].initial_hp = 483.;
        }
        play(&s, &[(1, ActionKind::Ultimate, None)])
    };
    let reference = fire(None);
    let hits = [loss(&reference, UnitId(3)), loss(&reference, UnitId(4))];
    // 四枚火箭中至少两枚飞向同一名敌人。
    let fragile = usize::from(hits[1] > hits[0]);
    let survivor = 1 - fragile;
    let r = fire(Some(fragile));
    assert!(!state(&r, UnitId(3 + fragile)).alive);
    close(loss(&r, UnitId(3 + survivor)), hits[survivor]);
    close(
        state(&r, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
        1.,
    );
}

#[test]
fn rockets_use_opening_parts_and_spend_them_on_first_follow_up() {
    for (stars, strength, ratio, parts) in
        [(1, 1.75, 0.18, 8), (2, 2.45, 0.225, 12), (3, 4., 0.324, 16)]
    {
        let mut s = war(stars, Front, 1);
        give_ult(&mut s, 1);
        s.max_actions = 2;
        let r = play(&s, &[(1, ActionKind::Ultimate, None)]);
        close(
            loss(&r, UnitId(3)),
            10. + 1000. * ratio * strength * 1.5 * (1. + f64::from(parts / 2) * 0.5),
        );
    }
}

#[test]
fn extra_height_increases_the_teams_lucky_hit_damage() {
    for (threshold, height, layers) in [(0, 2, 0), (2, 0, 1), (2, 2, 3), (5, 1, 5), (6, 1, 7)] {
        let mut b = build(140302);
        b.extra_height = height;
        let mut s = raw(Front, 1);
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
        s.mechanics.currency_wars[1].lucky_hit_rate = 1.;
        for effect in &mut s.allies[1].actions[0].effects {
            if let Effect::Damage { can_crit, .. } = effect {
                *can_crit = true;
            }
        }
        s.max_actions = 2;
        let r = play(&s, &[S, A]);
        close(
            loss(&r, UnitId(3)),
            20. * 1.24 * (2. + 0.15 + 0.15 * f64::from(layers)),
        );
    }
}

#[test]
fn sixth_eidolon_triggers_follow_up_on_own_ultimate() {
    let mut s = ult(6, 1);
    s.max_actions = 2;
    let r = play(&s, &[U]);
    close(r.elapsed_av, 0.);
    close(state(&r, TRIBBIE).energy, 10.);
}

#[test]
fn next_wave_is_selected_if_the_triggering_ultimate_kills_every_enemy() {
    let mut s = scene(build(1403), Front, 1);
    give_ult(&mut s, 1);
    let mut next = s.waves[0][0].clone();
    next.id = UnitId(4);
    s.mechanics
        .element_profiles
        .insert(UnitId(4), s.mechanics.element_profiles[&UnitId(3)].clone());
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 5.;
    s.max_actions = 2;
    let r = play(&s, &[(1, ActionKind::Ultimate, None)]);
    close(loss(&r, UnitId(4)), 180.);
}

#[test]
fn zone_follows_the_party_to_new_enemies() {
    let mut s = ult(0, 1);
    let mut next = s.waves[0][0].clone();
    next.id = UnitId(4);
    s.mechanics
        .element_profiles
        .insert(UnitId(4), s.mechanics.element_profiles[&UnitId(3)].clone());
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 5.;
    s.max_actions = 3;
    let r = play(&s, &[U, S, A]);
    close(loss(&r, UnitId(4)), (20. + 120.) * 1.24 * 1.3);
}

#[test]
fn auto_reserves_the_last_point_without_blocking_the_free_opening() {
    for (id, row) in [(1403, Front), (140302, Front), (140302, Back)] {
        let mut s = scene(build(id), row, 1);
        s.ally_skill_points.initial = 1;
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, if row == Front { 2 } else { 1 });
        let p = &s.mechanics.auto_profiles[&TRIBBIE];
        assert_eq!(p.checked_skills.is_empty(), row == Back);
        assert!(p.wait_for_opening_buff);
    }
}

#[test]
fn auto_maintains_three_turn_skill_but_manual_can_refresh() {
    let mut s = scene(build(1403), Front, 1);
    s.allies[1].stats.speed = 1.;
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 3);
    close(state(&r, TRIBBIE).energy, 100.);
    close(loss(&r, UnitId(3)), 2. * 300. * 1.24);
    s.max_actions = 2;
    let r = play(&s, &[S, S]);
    assert_eq!(r.ally_skill_points, 1);
    close(state(&r, TRIBBIE).energy, 60.);
}

#[test]
fn zone_ends_at_second_tribbie_turn_start() {
    let mut s = ult(0, 1);
    s.max_actions = 5;
    let r = play(&s, &[U, S, A, S, A]);
    close(
        loss(&r, UnitId(3)),
        546. + (20. + 120.) * 1.24 * 1.3 + 20. * 1.24,
    );
}

#[test]
fn first_eidolon_concentrates_the_whole_attacks_damage_including_overkill() {
    let mut s = ult(1, 2);
    s.waves[0][1].initial_hp = 1.;
    let r = play(&s, &[U]);
    close(loss(&r, UnitId(3)), 390. + 312. + (390. * 2. + 312.) * 0.24);
}

#[test]
fn backline_never_takes_a_natural_turn() {
    let mut s = war(1, Back, 1);
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 3. * 10000. / 90.);
    close(state(&r, TRIBBIE).energy, 39.);
}

#[test]
fn natural_ultimate_cost_and_unlocks_require_a_full_bar() {
    let mut b = build(1403);
    b.initial_energy = Some(119.);
    let s = scene(b, Front, 1);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected manual choice")
    };
    assert!(d
        .legal
        .iter()
        .all(|op| s.allies[op.actor].actions[op.action].kind != ActionKind::Ultimate));
}

#[test]
fn backline_rockets_spend_all_parts_then_credit_the_follow_up_once() {
    let mut s = war(1, Back, 1);
    give_ult(&mut s, 1);
    s.allies[1].initial_energy = 50.;
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, UnitId(3)), 10. + 5. * 180. * 1.75 * 1.5 * 1.24);
    close(state(&r, TRIBBIE).energy, 38.);
    close(
        state(&r, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
        1.,
    );
}
#[test]
fn sixth_eidolon_spends_the_ultimate_replenishment_before_earning_one_part() {
    for (stars, cap) in [(1, 18.), (2, 24.), (3, 30.)] {
        let mut b = build(140302);
        b.eidolons = 6;
        b.stars = stars;
        b.initial_energy = Some(120.);
        let mut s = scene(b, Front, 1);
        let first = play(&s, &[U]);
        close(
            state(&first, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
            cap,
        );
        s.max_actions = 2;
        let r = play(&s, &[U]);
        close(
            state(&r, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
            1.,
        );
        assert!(loss(&r, UnitId(3)) > loss(&first, UnitId(3)));
    }
}

#[test]
fn ultimate_caps_parts_before_a_teammate_triggers_rockets() {
    for (stars, cap) in [(1, 18.), (2, 24.), (3, 30.)] {
        let mut b = build(140302);
        b.stars = stars;
        b.initial_energy = Some(120.);
        let s = scene(b, Front, 1);
        let r = play(&s, &[U]);
        close(
            state(&r, TRIBBIE).dynamic_values[&"tribbie.parts".into()],
            cap,
        );
    }
}

#[test]
fn trace_three_excludes_tribbie_herself() {
    let mut b = build(1403);
    b.traces.b3 = true;
    let s = scene(b, Front, 3);
    let r = play(&s, &[(0, ActionKind::Basic, Some(UnitId(4)))]);
    close(state(&r, TRIBBIE).energy, 50.);
}

#[test]
fn backline_rank_three_and_five_add_independent_team_and_personal_bonuses() {
    for rank in [3, 5] {
        let mut b = build(140302);
        b.eidolons = rank;
        let s = scene(b, Back, 1);
        let count = if rank == 3 { 1. } else { 2. };
        close(
            s.mechanics.currency_wars[0].independent_multiplier,
            1. + count * 0.07,
        );
        close(
            s.mechanics.currency_wars[1].independent_multiplier,
            1. + count * 0.02,
        );
    }
}

#[test]
fn front_ignores_backline_ultimate_for_follow_up_quota() {
    let mut s = raw(Front, 1);
    s.allies[1].actions.clear();
    s.mechanics.currency_wars[1].row = Back;
    give_ult(&mut s, 1);
    s.install_lineup_with_fixed_allies(&[build(140302)], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(1, ActionKind::Ultimate, None), S]);
    close(loss(&r, UnitId(3)), 10.);
    close(state(&r, TRIBBIE).energy, 30.);
}

#[test]
fn fourth_eidolon_defense_ignore_tracks_the_skill_variant() {
    // 一级攻击者的防御常数为210。前台S2替换神启没有本体四魂子状态。
    for (id, row, ignore, independent) in [
        (1403, Front, 0.18, 1.),
        (140302, Front, 0., 1.),
        (140302, Back, 0.18, 1.02),
    ] {
        let mut b = build(id);
        b.eidolons = 4;
        let mut s = scene(b, row, 1);
        s.waves[0][0].stats.defense = 210.;
        s.max_actions = 2;
        let r = if row == Back {
            simulate(&s, 42).unwrap()
        } else {
            play(&s, &[S, A])
        };
        close(
            loss(&r, UnitId(3)),
            20. * 1.24 * independent / (2. - ignore),
        );
    }
}

#[test]
fn sixth_eidolon_amplifies_the_follow_up_not_the_allied_ultimate() {
    let mut b = build(1403);
    b.eidolons = 6;
    let mut s = scene(b, Front, 1);
    give_ult(&mut s, 1);
    s.max_actions = 2;
    let r = play(&s, &[(1, ActionKind::Ultimate, None)]);
    close(loss(&r, UnitId(3)), 10. + 198. * 8.29);
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_preserves_dormant_axis_and_manual_refresh_rules() {
    for row in [Front, Back] {
        let mut s = war(2, row, 3);
        s.max_actions = 12;
        let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let a = simulate(&s, 42).unwrap();
        let b = simulate(&restored, 42).unwrap();
        close(a.elapsed_av, b.elapsed_av);
        close(state(&a, TRIBBIE).energy, state(&b, TRIBBIE).energy);
        for id in [UnitId(3), UnitId(4), UnitId(5)] {
            close(loss(&a, id), loss(&b, id));
        }
    }
}
