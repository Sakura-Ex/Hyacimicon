//! 023 姬子·启行。姬子攻击10，队友攻击97，单靶无防无抗无暴击。
use super::enemy_loss as loss;
use super::next_decision as next;
use super::observed as seen;
use super::quantum_scene;
use crate::common::*;
use battle_core::{
    content::*,
    decision::{Decision, DecisionPoint, Operation},
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::Front;
const H: UnitId = UnitId(0);
const A: UnitId = UnitId(1);
const FIRST: UnitId = UnitId(2);
const SECOND: UnitId = UnitId(3);
const PREFIX: &str = "himeko_departure.";
fn build(id: u32) -> CharacterBuild {
    super::build_at(H, id, Some(0.))
}
fn raw(n: usize) -> Scenario {
    let mut ally = unit(A, 1.);
    ally.stats.attack = 97.;
    let mut s = quantum_scene(vec![(unit(H, 100.), Front), (ally, Front)], n);
    s.ally_skill_points.initial = 3;
    super::add_elements(
        &mut s,
        &[
            Element::Fire,
            Element::Imaginary,
            Element::Physical,
            Element::Thunder,
        ],
    );
    s
}
fn setup(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1510 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn value(u: &UnitResult, key: &str) -> f64 {
    u.dynamic_values[&format!("{PREFIX}{key}").into()]
}
fn find(s: &Scenario, d: &Decision, name: &str) -> Option<Operation> {
    d.legal
        .iter()
        .find(|op| s.allies[op.actor].actions[op.action].id == format!("{PREFIX}{name}"))
        .cloned()
}
fn choose(s: &Scenario, d: &Decision, name: &str) -> Operation {
    find(s, d, name).unwrap_or_else(|| panic!("missing {name} at {:?}: {:?}", d.point, d.legal))
}
fn run(s: &Scenario, moves: &[&str]) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    for name in moves {
        let d = next(&mut session);
        session.submit(d.id, Some(choose(s, &d, name))).unwrap();
    }
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    session.into_result().unwrap()
}
#[test]
fn automatic_flag_reserves_the_last_point_and_targets_fire_weakness() {
    for id in [1510, 151002] {
        let mut s = raw(2);
        s.ally_skill_points.initial = 1;
        for enemy in &mut s.waves[0] {
            enemy.stats.toughness_broken = false;
        }
        s.mechanics
            .natural_weaknesses
            .insert(SECOND, vec![Element::Fire]);
        let mut s = setup(s, build(id));
        assert_eq!(s.mechanics.ultimate_priority[&H], 50);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 0);
        s.mechanics
            .auto_profiles
            .entry(A)
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        close(loss(&r, 0), 0.);
        assert!(loss(&r, 1) > 0.);
        assert_eq!(run(&s, &["skill"]).ally_skill_points, 0);
    }
}
#[test]
fn basic_hits_only_selected_enemy_and_refunds_one_point() {
    let s = setup(raw(2), build(1510));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    let op = choose(&s, &d, "basic");
    session.submit_targeted(d.id, op, SECOND).unwrap();
    session.advance().unwrap();
    let r = session.into_result().unwrap();
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 10.);
    close(state(&r, H).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
}
#[test]
fn skill_raises_flag_without_dealing_damage() {
    let r = run(&setup(raw(1), build(1510)), &["skill"]);
    let h = state(&r, H);
    close(h.energy, 30.);
    close(value(h, "flag_turns"), 3.);
    close(value(h, "charges"), 1.);
    assert_eq!(r.ally_skill_points, 2);
    close(loss(&r, 0), 0.);
}
#[test]
fn self_assist_is_stronger_and_spends_a_charge_before_trace() {
    let r = run(&setup(raw(1), build(1510)), &["assist"]);
    close(loss(&r, 0), 10. * (2. + 4. * 0.32) * 1.2);
    close(state(&r, H).energy, 18.);
    close(value(state(&r, H), "charges"), 0.);
    assert_eq!(r.ally_skill_points, 3);
    assert_eq!(r.actions, 1);
}
#[test]
fn teammate_supplies_the_turn_but_the_attack_and_eighteen_energy_belong_to_himeko() {
    let mut s = raw(1);
    s.allies[1].stats.speed = 150.;
    let r = run(&setup(s, build(1510)), &["assist"]);
    close(loss(&r, 0), 10. * (1.6 + 3. * 0.24) * 1.2);
    close(state(&r, H).energy, 18.);
    close(state(&r, A).energy, 4.);
    close(value(state(&r, H), "charges"), 0.);
    assert_eq!(r.ally_skill_points, 3);
    assert_eq!(r.actions, 1);
    close(r.elapsed_av, 10000. / 150.);
}
#[test]
fn no_sp_still_allows_assist_but_not_flag() {
    let mut s = raw(1);
    s.ally_skill_points.initial = 0;
    let s = setup(s, build(1510));
    let d = next(&mut BattleSession::new(&s, 42).unwrap());
    assert!(find(&s, &d, "skill").is_none());
    choose(&s, &d, "assist");
}
#[test]
fn first_trace_makes_self_use_free_and_rewards_full_charges() {
    let mut b = build(1510);
    b.traces.b1 = true;
    let mut s = setup(raw(1), b);
    s.max_actions = 2;
    let r = run(&s, &["assist", "assist"]);
    close(value(state(&r, H), "charges"), 1.);
    close(state(&r, H).energy, 46.);
}
#[test]
fn flag_amplifies_two_future_basics_and_expires_at_third_start() {
    let mut s = setup(raw(1), build(1510));
    s.max_actions = 4;
    let r = run(&s, &["skill", "basic", "basic", "basic"]);
    close(loss(&r, 0), 34.);
    close(value(state(&r, H), "flag_turns"), 0.);
}
#[test]
fn flag_expires_while_its_holder_is_restrained() {
    let mut s = setup(raw(1), build(1510));
    s.allies[1].initial_hp = 1.;
    let mut lock = s.register_restraint().unwrap();
    if let Effect::AddModifier { target, .. } = &mut lock {
        *target = Target::EnemyLowestHp;
    }
    s.mechanics.register_trigger(Trigger {
        subject: Some(H.into()),
        uses: 1,
        ..Trigger::new(FIRST, BattleEvent::ActionEnd, vec![lock])
    });
    let moves = ["skill", "basic", "basic", "basic"];
    for n in [1, 4] {
        s.max_actions = n;
        let r = run(&s, &moves[..n as usize]);
        let held = |id: &str| state(&r, A).modifiers.iter().any(|m| m.id == id);
        assert!(held("cw/status/restraint"));
        assert_eq!(held("himeko_departure.flag"), n == 1);
    }
}
#[test]
fn teammate_spends_the_shared_use_then_skill_reopens_it() {
    let mut s = raw(1);
    s.allies[1].stats.speed = 120.;
    s.max_actions = 3;
    let s = setup(s, build(1510));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    session
        .submit(d.id, Some(choose(&s, &d, "assist")))
        .unwrap();
    let d = next(&mut session);
    assert!(find(&s, &d, "assist").is_none());
    session.submit(d.id, Some(choose(&s, &d, "skill"))).unwrap();
    let d = next(&mut session);
    choose(&s, &d, "assist");
}
#[test]
fn s2_front_strength_and_beam_credit_follow_the_actual_assist_user() {
    for (stars, base) in [(1, 175.), (2, 280.), (3, 500.)] {
        let mut b = build(151002);
        b.stars = stars;
        let mut s = raw(1);
        s.allies[1].stats.speed = 120.;
        let s = setup(s, b);
        close(s.mechanics.currency_wars[0].front.base, base);
        let r = run(&s, &["assist"]);
        close(value(state(&r, H), "beams"), 1.);
        close(state(&r, A).energy, 4.);
        close(state(&r, H).energy, 18.);
    }
}

fn full(mut b: CharacterBuild) -> Scenario {
    b.initial_energy = Some(150.);
    setup(raw(1), b)
}
fn launch<'a>(s: &'a Scenario) -> BattleSession<'a> {
    let mut session = BattleSession::new(s, 42).unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    session
        .submit(d.id, Some(choose(s, &d, "ultimate")))
        .unwrap();
    session
}
fn fire(session: &mut BattleSession<'_>, s: &Scenario, name: &str) -> Decision {
    let d = next(session);
    assert_eq!(d.point, DecisionPoint::SegmentTarget);
    let op = choose(s, &d, name);
    assert!(session.submit(d.id, None).is_err());
    assert!(session.submit(d.id - 1, Some(op.clone())).is_err());
    session.submit(d.id, Some(op)).unwrap();
    d
}
fn finish(mut session: BattleSession<'_>) -> BattleResult {
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    session.into_result().unwrap()
}
#[test]
fn beam_choices_do_not_advance_the_clock_or_repay_energy() {
    let s = full(build(1510));
    let mut session = launch(&s);
    for i in 0..6 {
        let d = fire(&mut session, &s, "beam");
        close(d.observation.now, 0.);
        assert_eq!(d.legal.len(), if i == 0 { 1 } else { 2 });
        close(value(seen(&d, H), "source"), f64::from(i.min(3)));
        assert!(find(&s, &d, "assist").is_none());
    }
    let r = finish(session);
    assert_eq!(r.actions, 1);
    close(state(&r, H).energy, 5.);
    close(loss(&r, 0), 10. * (6. * 0.32 + 0.2 + 3. * 0.3 + 3. * 0.8));
}
#[test]
fn pulse_at_one_has_no_bounce_and_does_not_consume_a_beam() {
    let s = full(build(1510));
    let mut session = launch(&s);
    fire(&mut session, &s, "beam");
    fire(&mut session, &s, "pulse");
    let d = fire(&mut session, &s, "beam");
    close(seen(&d, FIRST).hp, 100000. - 5.2);
    assert!(find(&s, &d, "pulse").is_none());
    for _ in 0..4 {
        fire(&mut session, &s, "beam");
    }
    finish(session);
}
#[test]
fn pulse_spends_all_charge_and_three_beams_can_refill_it() {
    let s = full(build(1510));
    let mut session = launch(&s);
    for _ in 0..3 {
        fire(&mut session, &s, "beam");
    }
    fire(&mut session, &s, "pulse");
    let d = fire(&mut session, &s, "beam");
    close(value(seen(&d, H), "source"), 0.);
    close(
        seen(&d, FIRST).hp,
        100000. - 10. * (3. * 0.32 + 0.2 + 3. * 0.3),
    );
    for _ in 0..2 {
        fire(&mut session, &s, "beam");
    }
    finish(session);
}
#[test]
fn trace_starts_charged_and_max_pulses_are_stronger() {
    let mut b = build(1510);
    b.traces.b3 = true;
    let s = full(b);
    let mut session = launch(&s);
    let d = fire(&mut session, &s, "pulse");
    close(value(seen(&d, H), "source"), 3.);
    for _ in 0..3 {
        fire(&mut session, &s, "beam");
    }
    fire(&mut session, &s, "pulse");
    for _ in 0..3 {
        fire(&mut session, &s, "beam");
    }
    let r = finish(session);
    close(
        loss(&r, 0),
        10. * (6. * 0.32 + 3. * (0.2 + 3. * 0.6) + 3. * 0.8),
    );
}
#[test]
fn sixth_eidolon_stores_six_and_double_charges_each_beam() {
    let mut b = build(1510);
    b.eidolons = 6;
    let s = full(b);
    let mut session = launch(&s);
    for i in 0..3 {
        let d = fire(&mut session, &s, "beam");
        close(value(seen(&d, H), "source"), 2. * f64::from(i));
    }
    let d = fire(&mut session, &s, "pulse");
    close(value(seen(&d, H), "source"), 6.);
    let d = fire(&mut session, &s, "beam");
    close(value(seen(&d, H), "source"), 0.);
    for _ in 0..2 {
        fire(&mut session, &s, "beam");
    }
    finish(session);
}
#[test]
fn first_beam_clearing_a_wave_does_not_offer_dead_targets() {
    let mut s = full(build(1510));
    s.waves[0][0].initial_hp = 1.;
    let mut session = launch(&s);
    fire(&mut session, &s, "beam");
    let r = finish(session);
    assert!(!state(&r, FIRST).alive);
    assert_eq!(r.actions, 1);
}
#[test]
fn boss_phase_change_does_not_take_the_remaining_beams() {
    let mut s = full(build(1510));
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        FIRST,
        vec![EnemyPhase {
            max_hp: 7777.,
            ..Default::default()
        }],
    );
    s.max_actions = 2;
    let mut session = launch(&s);
    fire(&mut session, &s, "beam");
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::NormalTurn);
    close(seen(&d, FIRST).hp, 7777.);
}
#[test]
fn e1_adds_a_bounce_e2_multiplies_the_whole_assist() {
    for (rank, mult) in [(1, 1.), (2, 1.3)] {
        let mut b = build(1510);
        b.eidolons = rank;
        let r = run(&setup(raw(1), b), &["assist"]);
        close(loss(&r, 0), 10. * (2. + 5. * 0.32) * 1.2 * mult);
    }
}
#[test]
fn e2_gives_a_non_express_teammate_one_extra_turn_without_chaining() {
    let mut b = build(1510);
    b.traces.b2 = true;
    b.eidolons = 2;
    b.technique = true;
    let mut s = raw(1);
    s.allies[1].stats.speed = 130.;
    s.max_actions = 4;
    let s = setup(s, b);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    session
        .submit(d.id, Some(choose(&s, &d, "assist")))
        .unwrap();
    let e = next(&mut session);
    assert_eq!(e.point, DecisionPoint::ExtraTurn);
    close(d.observation.now, e.observation.now);
    session
        .submit(e.id, Some(choose(&s, &e, "assist")))
        .unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::NormalTurn);
    close(d.observation.now, 100.);
}
#[test]
fn automatic_all_ranks_end_the_ultimate_and_resume_the_axis() {
    for rank in 0..=6 {
        let mut b = build(1510);
        b.traces = Traces::default();
        b.eidolons = rank;
        let mut s = full(b);
        s.max_actions = 6;
        let r = simulate(&s, 42).unwrap();
        let again = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 6);
        assert!(r.elapsed_av > 0.);
        close(loss(&r, 0), loss(&again, 0));
        assert!(loss(&r, 0) > 50.);
    }
}

#[test]
fn active_trailblaze_counts_stars_instead_of_members_and_requires_a_total() {
    for (rank, ratio) in [(1, 0.08), (2, 0.15), (3, 0.30)] {
        let mut b = build(151002);
        b.stars = rank;
        let mut s = raw(1);
        let mut t = TeamBuild {
            trait_status: vec![LineupTrait {
                id: Some(100502),
                members: 2,
                active_threshold: 2,
            }],
            ..Default::default()
        };
        assert!(s
            .install_lineup_with_fixed_allies(&[b.clone()], t.clone())
            .is_err());
        t.trailblaze_stars = Some(5);
        s.install_lineup_with_fixed_allies(&[b], t).unwrap();
        close(s.mechanics.currency_wars[0].front.bonus, 5. * ratio);
    }
}
#[test]
fn teammate_assist_immediately_opens_a_seven_beam_ultimate_then_resets_on_himekos_turn() {
    let mut b = build(151002);
    b.initial_energy = Some(132.);
    let mut s = raw(1);
    s.allies[1].stats.speed = 120.;
    s.max_actions = 3;
    let s = setup(s, b);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    session
        .submit(d.id, Some(choose(&s, &d, "assist")))
        .unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    session
        .submit(d.id, Some(choose(&s, &d, "ultimate")))
        .unwrap();
    for i in 0..7 {
        let d = fire(&mut session, &s, "beam");
        close(value(seen(&d, H), "remaining"), f64::from(7 - i));
    }
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::NormalTurn);
    close(value(seen(&d, H), "beams"), 0.);
}
#[test]
fn s2_self_use_does_not_add_beams_or_the_teammate_crit_bonus() {
    let s = setup(raw(1), build(151002));
    let r = run(&s, &["assist"]);
    assert!(!state(&r, A)
        .modifiers
        .iter()
        .any(|m| m.id.starts_with("himeko_departure.team_crit.")));
    let mut raw = raw(1);
    raw.allies[1].stats.speed = 120.;
    let s = setup(raw, build(151002));
    let r = run(&s, &["assist"]);
    for id in [A, H] {
        assert!(state(&r, id)
            .modifiers
            .iter()
            .any(|m| m.id.starts_with("himeko_departure.team_crit.")));
    }
    assert!(!state(&r, H)
        .modifiers
        .iter()
        .any(|m| m.id == "himeko_departure.judgment"));
}
fn dan(rank: u8, energy: f64) -> Scenario {
    let mut s = raw(1);
    s.mechanics.currency_wars.clear();
    s.max_actions = 5;
    s.allies[1].stats.speed = 120.;
    let mut b = build(1510);
    b.traces.b2 = true;
    b.eidolons = rank;
    let mut moon = CharacterBuild::new(A, 1213);
    moon.initial_energy = Some(energy);
    moon.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    s.install_lineup(&[moon, b], TeamBuild::default()).unwrap();
    s
}
#[test]
fn dan_heng_gets_judgment_and_an_extra_turn_but_keeps_his_own_basic() {
    let s = dan(0, 0.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    let op = choose(&s, &d, "assist");
    assert_eq!(op.actor, 0);
    session.submit(d.id, Some(op)).unwrap();
    let e = next(&mut session);
    assert_eq!(e.point, DecisionPoint::ExtraTurn);
    close(e.observation.now, d.observation.now);
    assert!(seen(&e, H)
        .modifiers
        .iter()
        .any(|m| m.id == "himeko_departure.judgment"));
    assert!(e
        .legal
        .iter()
        .any(|op| op.actor == 1 && s.allies[1].actions[op.action].kind == ActionKind::Basic));
}
#[test]
fn assisted_dan_heng_can_insert_his_ultimate_and_trigger_e1_before_the_extra_turn() {
    let s = dan(1, 136.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next(&mut session);
    session
        .submit(d.id, Some(choose(&s, &d, "assist")))
        .unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    let op = d.legal.iter().find(|o| o.actor == 1).unwrap();
    session.submit(d.id, Some(op.clone())).unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::ExtraTurn);
    let h = seen(&d, H);
    close(value(h, "extra_used"), 1.);
    close(value(h, "charges"), 0.);
}
#[test]
fn rank_two_consecutive_turns_are_not_a_permanent_sp_loop() {
    let mut b = build(1510);
    b.eidolons = 2;
    b.traces.b2 = true;
    b.technique = true;
    let mut s = raw(1);
    s.max_actions = 12;
    s.allies[1].stats.speed = 110.;
    let r = simulate(&setup(s, b), 42).unwrap();
    assert_eq!(r.actions, 12);
    assert!(r.elapsed_av > 150.);
}
#[test]
fn technique_repeats_on_wave_entry_without_spending_a_skill_point() {
    let mut b = build(1510);
    b.technique = true;
    let r = simulate(&setup(raw(1), b.clone()), 42).unwrap();
    assert_eq!(r.ally_skill_points, 3);
    close(value(state(&r, H), "flag_turns"), 3.);
    close(loss(&r, 0), 0.);

    // 首波免费战技、普攻击杀、次波免费战技。普攻已经让旗帜少一回合。
    let mut s = raw(2);
    let second = s.waves[0].pop().unwrap();
    s.waves.push(vec![second]);
    s.waves[0][0].initial_hp = 1.;
    s.max_actions = 3;
    let r = super::play(&setup(s, b), &[(0, ActionKind::Basic, Some(FIRST))]);
    assert_eq!(r.actions, 3);
    assert!(!state(&r, FIRST).alive);
    assert!(state(&r, SECOND).alive);
    assert_eq!(r.ally_skill_points, 4);
    close(value(state(&r, H), "flag_turns"), 3.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_allows_beam_or_pulse_without_an_enemy_target_and_records_a_single_action() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&full(build(1510))).unwrap()).unwrap();
    let step = |p: &str, a: &str| json!({"point":p,"choice":{"kind":"action","actor":H,"action":format!("{PREFIX}{a}")}});
    let mut steps = vec![step("insert", "ultimate")];
    for name in ["beam", "beam", "beam", "pulse", "beam", "beam", "beam"] {
        steps.push(step("segment_target", name));
    }
    let script: ReplayScript =
        serde_json::from_value(json!({"schema_version":1,"steps":steps})).unwrap();
    let report = serde_json::to_value(replay(&file, 42, &script).unwrap()).unwrap();
    assert_eq!(report["steps"].as_array().unwrap().len(), 8);
    for kind in ["action", "action_end"] {
        assert_eq!(
            report["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["kind"] == kind)
                .count(),
            1
        );
    }
}
#[test]
fn assist_unlocks_universal_toughness_for_following_basics() {
    let mut s = raw(1);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(FIRST, 100.);
    s.mechanics.max_toughness.insert(FIRST, 100.);
    s.mechanics
        .natural_weaknesses
        .insert(FIRST, vec![Element::Ice]);
    let mut b = build(1510);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    let mut s = setup(s, b);
    close(state(&run(&s, &["basic"]), FIRST).toughness, 100.);
    let after = state(&run(&s, &["assist"]), FIRST).toughness;
    close(after, 70.);
    s.max_actions = 2;
    close(
        state(&run(&s, &["assist", "basic"]), FIRST).toughness,
        after - 10.,
    );
}
#[test]
fn damage_bonus_persists_after_first_assist_without_refreshing_the_flag() {
    let mut s = setup(raw(1), build(1510));
    s.max_actions = 2;
    let r = run(&s, &["assist", "basic"]);
    close(loss(&r, 0), 10. * (2. + 4. * 0.32 + 1.) * 1.2);
}
#[test]
fn other_ultimates_cannot_interrupt_a_beam_and_auto_uses_full_pulses() {
    let mut b = build(1510);
    b.traces.b3 = true;
    let s = full(b);
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0), 103.2);
    let mut s = s;
    let mut ult = action("friend.ultimate", vec![]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.;
    s.allies[1].actions.push(ult);
    s.allies[1].initial_energy = 100.;
    let mut session = launch(&s);
    for _ in 0..6 {
        let d = fire(&mut session, &s, "beam");
        assert!(d.legal.iter().all(|op| op.actor == 0));
    }
    finish(session);
}

#[test]
fn s2_only_the_assist_gets_the_extra_ultimate_damage_tag() {
    use battle_core::modifiers::Property;
    for id in [1510, 151002] {
        let baseline = setup(raw(1), build(id));
        let mut s = baseline.clone();
        let effect = timed_status(
            &mut s,
            "ult_probe",
            StatusKind::Buff,
            10,
            &[Property::UltimateDamageBonus],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics.triggers.push(Trigger {
            owner: H.into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 0,
            duration: 0,
            expires_on: None,
            effects: vec![effect],
        });
        for name in ["basic", "assist"] {
            let expected = if id == 151002 && name == "assist" {
                2.
            } else {
                1.
            };
            close(
                loss(&run(&s, &[name]), 0),
                loss(&run(&baseline, &[name]), 0) * expected,
            );
        }
    }
}
#[test]
fn backline_pom_pom_can_use_assist_and_enters_verdict_automatically() {
    let mut s = raw(1);
    s.allies[0].stats.speed = 1.;
    s.allies[1].stats.speed = 120.;
    s.mechanics.currency_wars[1].row = BattleRow::Back;
    let mut king = CharacterBuild::new(A, 604202);
    king.initial_energy = Some(0.);
    s.install_lineup(&[build(151002), king], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, H).energy, 18.);
    assert!(state(&r, H)
        .modifiers
        .iter()
        .any(|m| m.id == "himeko_departure.judgment"));
    close(value(state(&r, H), "beams"), 1.);
}
#[test]
fn ally_behind_front_only_placement_is_not_a_turn_donor() {
    let mut s = raw(1);
    s.mechanics.currency_wars[1].row = BattleRow::Back;
    let mut other = CharacterBuild::new(A, 130802);
    other.initial_energy = Some(0.);
    s.install_lineup(&[build(151002), other], TeamBuild::default())
        .unwrap();
    assert!(!s.is_participant(1));
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, A).absent);
    close(value(state(&r, H), "beams"), 0.);
}
#[test]
fn e4_penetration_for_friends_starts_on_the_first_assist() {
    for (rank, expected) in [(0, 100.), (4, 120.)] {
        let mut s = raw(1);
        s.allies[1].stats.speed = 90.;
        s.max_actions = 2;
        s.allies[1].actions = vec![action("probe", vec![damage(100., Target::AllEnemies)])];
        let mut b = build(1510);
        b.eidolons = rank;
        let s = setup(s, b);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next(&mut session);
        session
            .submit(d.id, Some(choose(&s, &d, "assist")))
            .unwrap();
        let d = next(&mut session);
        let hp = seen(&d, FIRST).hp;
        session
            .submit(
                d.id,
                Some(d.legal.iter().find(|op| op.actor == 1).unwrap().clone()),
            )
            .unwrap();
        close(hp - state(&finish(session), FIRST).hp, expected);
    }
}

#[test]
fn decimation_counts_distinct_targets_not_hits_and_bonus_assists_do_not_recharge() {
    // 现有名单没有基础歼破协议伙伴，直接赋予协议以隔离计数规则。
    for (rank, threshold) in [(0, 9), (1, 6)] {
        let mut s = raw(3);
        s.allies[1].stats.speed = 200.;
        s.allies[0].stats.speed = 1.;
        s.allies[1].actions = vec![action(
            "multi",
            vec![
                damage(1., Target::AllEnemies),
                damage(1., Target::AllEnemies),
            ],
        )];
        let mut b = build(1510);
        b.eidolons = rank;
        let mut s = setup(s, b);
        s.mechanics.triggers.push(Trigger {
            owner: H.into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 0,
            duration: 0,
            expires_on: None,
            effects: vec![Effect::AddModifier {
                id: "himeko_departure.annihilation".into(),
                target: Target::SelfUnit,
                stacks: battle_core::expression::Expression::Constant { value: 1. },
            }],
        });
        let r = simulate(&s, 42).unwrap();
        close(value(state(&r, H), "progress"), 3.);
        s.max_actions = threshold / 3 + 1;
        let r = simulate(&s, 42).unwrap();
        let h = state(&r, H);
        close(value(h, "extra_used"), 1.);
        close(value(h, "progress"), 0.);
        close(value(h, "charges"), 1.);
    }
}
#[test]
fn s2_can_bank_no_more_than_six_extra_beams() {
    let mut b = build(151002);
    b.technique = true;
    let mut s = raw(1);
    s.allies[0].stats.speed = 1.;
    s.allies[1].stats.speed = 150.;
    s.max_actions = 9;
    let s = setup(s, b);
    let mut session = BattleSession::new(&s, 42).unwrap();
    for _ in 0..8 {
        let mut d = next(&mut session);
        while d.point == DecisionPoint::Insert {
            session.submit(d.id, None).unwrap();
            d = next(&mut session);
        }
        session
            .submit(d.id, Some(choose(&s, &d, "assist")))
            .unwrap();
    }
    let r = finish(session);
    close(value(state(&r, H), "beams"), 6.);
}
#[test]
fn acting_on_a_dead_himekos_behalf_is_impossible() {
    let mut s = raw(1);
    s.allies[0].initial_hp = 1.;
    s.allies[1].stats.speed = 110.;
    s.waves[0][0].stats.speed = 120.;
    s.waves[0][0].actions = vec![action("fatal", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 2;
    let s = setup(s, build(1510));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let enemy = next(&mut session);
    assert_eq!(enemy.legal[0].actor, 2);
    session
        .submit(enemy.id, Some(enemy.legal[0].clone()))
        .unwrap();
    let d = next(&mut session);
    assert!(!seen(&d, H).alive, "{:?}", seen(&d, H));
    assert!(find(&s, &d, "assist").is_none());
}

#[test]
fn pulse_in_a_fork_does_not_spend_the_parent_sessions_charge() {
    for id in [1510, 151002] {
        let s = full(build(id));
        let mut parent = launch(&s);
        fire(&mut parent, &s, "beam");
        let _ = next(&mut parent);
        let mut child = parent.fork().unwrap();
        fire(&mut child, &s, "pulse");
        let after = next(&mut child);
        let before = next(&mut parent);
        close(value(seen(&after, H), "source"), 0.);
        close(value(seen(&before, H), "source"), 1.);
        assert!(find(&s, &after, "pulse").is_none());
        assert!(find(&s, &before, "pulse").is_some());
        close(after.observation.now, before.observation.now);
    }
}
