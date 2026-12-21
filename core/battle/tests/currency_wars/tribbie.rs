//! 4.7 缇宝。固定生命、关闭暴击和幸运一击，以手算结果检查时序。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::{Back, Front};

fn build(id: u32) -> CharacterBuild {
    let mut b = CharacterBuild::new("t", id);
    b.initial_energy = Some(0.);
    b.levels.basic = 6;
    b.levels.skill = 10;
    b.levels.talent = 10;
    b.levels.ultimate = 10;
    b.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    b
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit("t", 100.), row),
            (unit("a", 90.), Front),
            (unit("b", 1.), Front),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    s.allies[1].actions = vec![action("double", vec![damage(10., Target::AllEnemies); 2])];
    for u in &s.waves[0] {
        s.mechanics
            .natural_weaknesses
            .insert(u.id.clone(), vec![Element::Quantum]);
    }
    s
}
fn scene(b: CharacterBuild, row: BattleRow, n: usize) -> Scenario {
    let mut s = raw(row, n);
    if b.id == 1403 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup(&[b], TeamBuild::default()).unwrap();
    s
}
fn ult(rank: u8, n: usize) -> Scenario {
    let mut b = build(1403);
    b.initial_energy = Some(120.);
    b.eidolons = rank;
    scene(b, Front, n)
}
fn play(s: &Scenario, steps: &[(usize, ActionKind, Option<&str>)]) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    let mut commands = steps.iter().peekable();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert
            && !matches!(commands.peek(), Some((_, ActionKind::Ultimate, _)))
        {
            session.submit(id, None).unwrap();
            continue;
        }
        let &(actor, kind, target) = commands.next().expect("missing decision");
        let op = d
            .legal
            .iter()
            .find(|o| o.actor == actor && s.allies[actor].actions[o.action].kind == kind)
            .unwrap()
            .clone();
        if let Some(t) = target {
            session.submit_targeted(id, op, t).unwrap();
        } else {
            session.submit(id, Some(op)).unwrap();
        }
    }
    assert!(commands.next().is_none());
    session.into_result().unwrap()
}
fn loss(r: &BattleResult, id: &str) -> f64 {
    100000. - state(r, id).hp
}
const U: (usize, ActionKind, Option<&str>) = (0, ActionKind::Ultimate, None);
const A: (usize, ActionKind, Option<&str>) = (1, ActionKind::Basic, None);
const S: (usize, ActionKind, Option<&str>) = (0, ActionKind::Skill, None);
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
    let r = play(&s, &[(0, ActionKind::Basic, Some("f2"))]);
    for (f, d) in [("f0", 0.), ("f1", 150.), ("f2", 300.), ("f3", 150.)] {
        close(loss(&r, f), d);
    }
    close(state(&r, "t").energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn skill_pays_once_and_grants_team_penetration() {
    let mut s = scene(build(1403), Front, 1);
    s.max_actions = 2;
    let r = play(&s, &[S, A]);
    close(loss(&r, "f0"), 24.8);
    close(state(&r, "t").energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn technique_grants_numinosity_before_first_basic() {
    let mut b = build(1403);
    b.technique = true;
    let s = scene(b, Front, 1);
    let r = play(&s, &[(0, ActionKind::Basic, Some("f0"))]);
    close(loss(&r, "f0"), 372.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn ultimate_opens_zone_before_its_own_damage_and_concentrates_on_one_enemy() {
    let mut s = ult(0, 3);
    s.waves[0][0].initial_hp -= 10.;
    s.waves[0][2].initial_hp -= 20.;
    let r = play(&s, &[U]);
    close(loss(&r, "f0"), 400.);
    close(loss(&r, "f2"), 410.);
    close(loss(&r, "f1"), 390. + 3. * 156.);
    close(state(&r, "t").energy, 5.);
}
#[test]
fn second_eidolon_adds_one_instance_and_amplifies_all_instances() {
    for (e, additional) in [(0, 120.), (2, 2. * 120. * 1.2)] {
        let r = play(&ult(e, 1), &[U]);
        let base = (300. + additional) * 1.3;
        close(loss(&r, "f0"), if e == 0 { base } else { base * 1.24 });
    }
}
#[test]
fn trace_three_counts_unique_targets_instead_of_hits() {
    let mut b = build(1403);
    b.traces.b3 = true;
    let mut s = scene(b, Front, 3);
    s.max_actions = 2;
    let r = play(&s, &[S, A]);
    close(state(&r, "t").energy, 30. + 30. + 3. * 1.5);
}
#[test]
fn trace_two_scales_with_the_whole_party() {
    let mut b = build(1403);
    b.traces.b2 = true;
    b.initial_energy = Some(120.);
    let s = scene(b, Front, 1);
    let r = play(&s, &[U]);
    close(state(&r, "t").max_hp, 1270.);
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
    close(loss(&r, "f0"), 20. + 180. + 180. * 1.72);
    close(state(&r, "t").energy, 10.);
}
#[test]
fn same_ally_cannot_trigger_twice_until_tribbie_uses_ultimate() {
    let mut s = ult(0, 1);
    give_ult(&mut s, 1);
    s.max_actions = 3;
    let a = (1, ActionKind::Ultimate, None);
    let r = play(&s, &[a, a]);
    close(loss(&r, "f0"), 200.);
    s.max_actions = 5;
    let r = play(&s, &[a, U, a]);
    // 连续插入终结技先于已入队的两次追击结算。
    close(loss(&r, "f0"), 10. + 546. + 169. + 2. * 390.);
    close(state(&r, "t").energy, 15.);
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
        assert!(!s.mechanics.automatic_allies.contains("t"));
        let r = play(&s, &[S, A]);
        close(loss(&r, "f0"), 20. * (1. + p));
        assert_eq!(r.ally_skill_points, 2);
    }
}
#[test]
fn backline_opens_for_free_and_charges_per_front_attack_and_distinct_victim() {
    for n in [1, 3] {
        let mut s = war(1, Back, n);
        s.max_actions = 2;
        assert!(s.mechanics.automatic_allies.contains("t"));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "t").energy, 30. + 2. + n as f64);
        assert_eq!(r.ally_skill_points, 3);
        close(loss(&r, "f0"), 24.8);
    }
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
        close(state(&r, "t").energy, 5.);
        close(
            loss(&r, "f0"),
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
            burn_ratio: None,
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
    close(state(&r, "a").max_hp, 1500.);
    close(state(&r, "t").max_hp, 1315.);
}

#[test]
fn zone_only_selects_among_attacked_targets() {
    let mut s = ult(0, 2);
    s.waves[0][0].initial_hp = 50000.;
    s.max_actions = 3;
    s.allies[1].actions[0].effects = vec![damage(10., Target::AbilityTarget); 2];
    let r = play(&s, &[U, S, (1, ActionKind::Basic, Some("f0"))]);
    close(loss(&r, "f1"), 390. + 2. * 156.);
    close(
        50000. - state(&r, "f0").hp,
        390. + (20. + 120.) * 1.24 * 1.3,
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
            loss(&r, "f0"),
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
        s.install_lineup(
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
            loss(&r, "f0"),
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
    close(state(&r, "t").energy, 10.);
}

#[test]
fn next_wave_is_selected_if_the_triggering_ultimate_kills_every_enemy() {
    let mut s = scene(build(1403), Front, 1);
    give_ult(&mut s, 1);
    let mut next = s.waves[0][0].clone();
    next.id = "next".into();
    s.mechanics
        .element_profiles
        .insert("next".into(), s.mechanics.element_profiles["f0"].clone());
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 5.;
    s.max_actions = 2;
    let r = play(&s, &[(1, ActionKind::Ultimate, None)]);
    close(loss(&r, "next"), 180.);
}

#[test]
fn zone_follows_the_party_to_new_enemies() {
    let mut s = ult(0, 1);
    let mut next = s.waves[0][0].clone();
    next.id = "next".into();
    s.mechanics
        .element_profiles
        .insert("next".into(), s.mechanics.element_profiles["f0"].clone());
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 5.;
    s.max_actions = 3;
    let r = play(&s, &[U, S, A]);
    close(loss(&r, "next"), (20. + 120.) * 1.24 * 1.3);
}

#[test]
fn auto_maintains_three_turn_skill_but_manual_can_refresh() {
    let mut s = scene(build(1403), Front, 1);
    s.allies[1].stats.speed = 1.;
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 3);
    close(state(&r, "t").energy, 100.);
    close(loss(&r, "f0"), 2. * 300. * 1.24);
    s.max_actions = 2;
    let r = play(&s, &[S, S]);
    assert_eq!(r.ally_skill_points, 1);
    close(state(&r, "t").energy, 60.);
}

#[test]
fn zone_ends_at_second_tribbie_turn_start() {
    let mut s = ult(0, 1);
    s.max_actions = 5;
    let r = play(&s, &[U, S, A, S, A]);
    close(
        loss(&r, "f0"),
        546. + (20. + 120.) * 1.24 * 1.3 + 20. * 1.24,
    );
}

#[test]
fn first_eidolon_concentrates_the_whole_attacks_damage_including_overkill() {
    let mut s = ult(1, 2);
    s.waves[0][1].initial_hp = 1.;
    let r = play(&s, &[U]);
    close(loss(&r, "f0"), 390. + 312. + (390. * 2. + 312.) * 0.24);
}

#[test]
fn backline_never_takes_a_natural_turn() {
    let mut s = war(1, Back, 1);
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 3. * 10000. / 90.);
    close(state(&r, "t").energy, 39.);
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
    close(loss(&r, "f0"), 10. + 5. * 180. * 1.75 * 1.5 * 1.24);
    close(state(&r, "t").energy, 38.);
    close(state(&r, "t").dynamic_values["tribbie.parts"], 1.);
}
#[test]
fn ultimate_caps_parts_before_a_teammate_triggers_rockets() {
    for (stars, cap) in [(1, 18.), (2, 24.), (3, 30.)] {
        let mut b = build(140302);
        b.stars = stars;
        b.initial_energy = Some(120.);
        let s = scene(b, Front, 1);
        let r = play(&s, &[U]);
        close(state(&r, "t").dynamic_values["tribbie.parts"], cap);
    }
}

#[test]
fn trace_three_excludes_tribbie_herself() {
    let mut b = build(1403);
    b.traces.b3 = true;
    let s = scene(b, Front, 3);
    let r = play(&s, &[(0, ActionKind::Basic, Some("f1"))]);
    close(state(&r, "t").energy, 50.);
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
    s.mechanics.currency_wars[1].row = Back;
    give_ult(&mut s, 1);
    s.install_lineup(&[build(140302)], TeamBuild::default())
        .unwrap();
    s.max_actions = 2;
    let r = play(&s, &[(1, ActionKind::Ultimate, None), S]);
    close(loss(&r, "f0"), 10.);
    close(state(&r, "t").energy, 30.);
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
        close(loss(&r, "f0"), 20. * 1.24 * independent / (2. - ignore));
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
    close(loss(&r, "f0"), 10. + 198. * 8.29);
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
        close(state(&a, "t").energy, state(&b, "t").energy);
        for id in ["f0", "f1", "f2"] {
            close(loss(&a, id), loss(&b, id));
        }
    }
}
