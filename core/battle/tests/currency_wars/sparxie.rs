//! 火花的直播连线、笑点收益和欢愉技结算。
use super::{
    add_elements, elation_build, elation_scene, elation_team, play, target_loss, verify_replay,
};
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
const BASE: u32 = 1501;
const S2: u32 = 150102;
const LEFT: UnitId = UnitId(1);
const CENTER: UnitId = UnitId(2);
const RIGHT: UnitId = UnitId(3);

fn build(id: u32) -> CharacterBuild {
    elation_build(OWNER, id)
}
fn raw(id: u32, row: BattleRow) -> Scenario {
    let mut s = elation_scene(vec![(unit(OWNER, 100.), row)], 3, id == BASE);
    add_elements(&mut s, &[Element::Fire]);
    s
}
fn install(mut s: Scenario, b: CharacterBuild, speed: f64) -> Scenario {
    s.install_lineup(&[b], elation_team(speed)).unwrap();
    s
}

#[test]
fn unenhanced_basic_has_no_adjacent_hit_or_random_gift() {
    let s = install(raw(BASE, Front), build(BASE), 1.);
    let r = play(&s, &[(0, Basic, Some(CENTER))]);
    close(target_loss(&r, LEFT), 0.);
    close(target_loss(&r, CENTER), 10.);
    close(target_loss(&r, RIGHT), 0.);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, OWNER).energy, 20.);
}

#[test]
fn each_press_enhances_the_same_basic_and_the_input_does_not_end_the_turn() {
    for count in 1..=3 {
        let s = install(raw(BASE, Front), build(BASE), 1.);
        let mut commands = vec![(0, Skill, None); count];
        commands[0].2 = Some(CENTER);
        commands.push((0, Basic, Some(CENTER)));
        let r = play(&s, &commands);
        let per_side = 5. + count as f64 + bounce_hit();
        let mut hits = 0.;
        for (t, base) in [(LEFT, per_side), (CENTER, 2. * per_side), (RIGHT, per_side)] {
            let extra = (target_loss(&r, t) - base) / bounce_hit();
            close(extra, extra.round());
            assert!(extra.round() >= 0.);
            hits += extra.round();
        }
        close(hits, count as f64);
        close(
            damage_total(&r),
            4. * per_side + count as f64 * bounce_hit(),
        );
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn every_rank_and_star_replays_including_aha_actions() {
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
                let mut s = install(raw(id, row), b, 95.);
                s.max_actions = 14;
                s.max_av = 1900.;
                verify_replay(&s, 60);
            }
        }
    }
}

#[test]
fn performer_order_uses_the_configured_priority_even_when_registered_last() {
    let mut s = elation_scene(
        vec![
            (unit(OWNER, 100.), Front),
            (unit(LEFT, 90.), Front),
            (unit(CENTER, 80.), Front),
        ],
        2,
        true,
    );
    add_elements(&mut s, &[Element::Fire]);
    s.install_lineup(
        &[
            elation_build(CENTER, 1505),
            elation_build(LEFT, 1502),
            build(BASE),
        ],
        elation_team(1.),
    )
    .unwrap();
    let numbers = s
        .mechanics
        .aha_moment
        .as_ref()
        .unwrap()
        .performers
        .iter()
        .map(|p| p.number)
        .collect::<Vec<_>>();
    assert_eq!(numbers, [116, 144, 146]);
}

#[test]
fn technique_hits_every_target_and_restores_two_points_before_the_first_choice() {
    let mut b = build(BASE);
    b.technique = true;
    let mut s = raw(BASE, Front);
    s.ally_skill_points.initial = 0;
    let s = install(s, b, 1.);
    let r = play(&s, &[(0, Basic, Some(RIGHT))]);
    assert_eq!(r.ally_skill_points, 3);
    for (id, amount) in [(LEFT, 5.), (CENTER, 5.), (RIGHT, 15.)] {
        close(target_loss(&r, id), amount);
    }
}

#[test]
fn empty_pool_has_no_engagement_before_the_first_aha_turn() {
    let mut s = raw(BASE, Front);
    s.ally_skill_points.initial = 0;
    let s = install(s, build(BASE), 1.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    assert!(d
        .legal
        .iter()
        .all(|op| s.allies[op.actor].actions[op.action].kind == Basic));
    assert_eq!(d.legal.len(), 1);
}

#[test]
fn mid_stream_fork_does_not_change_the_other_sessions_damage_or_random_draws() {
    let s = install(raw(BASE, Front), build(BASE), 1.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    let begin = d
        .legal
        .iter()
        .find(|op| s.allies[op.actor].actions[op.action].kind == Skill)
        .unwrap();
    session
        .submit_targeted(d.id, begin.clone(), CENTER)
        .unwrap();
    let _ = super::next_decision(&mut session);
    let more = session.fork().unwrap();
    let r = super::play_steps(&s, more, &[(0, Skill, None), (0, Basic, Some(CENTER))]);
    let expected = play(
        &s,
        &[
            (0, Skill, Some(CENTER)),
            (0, Skill, None),
            (0, Basic, Some(CENTER)),
        ],
    );
    let finish = super::play_steps(&s, session, &[(0, Basic, Some(CENTER))]);
    close(damage_total(&r) - damage_total(&finish), 4. + bounce_hit());
    for id in [LEFT, CENTER, RIGHT] {
        close(target_loss(&r, id), target_loss(&expected, id));
    }
    assert_eq!(r.ally_skill_points, expected.ally_skill_points);
    assert_eq!(
        state(&r, OWNER).dynamic_values,
        state(&expected, OWNER).dynamic_values
    );
}

#[test]
fn accounts_without_additional_traces_pay_full_ultimate_energy_and_receive_five() {
    let mut b = build(BASE);
    b.initial_energy = Some(160.);
    let s = install(raw(BASE, Front), b, 1.);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(state(&r, OWNER).energy, 5.);
    for t in [LEFT, CENTER, RIGHT] {
        assert!(target_loss(&r, t) >= 5.);
    }
}

fn damage_total(result: &BattleResult) -> f64 {
    [LEFT, CENTER, RIGHT]
        .into_iter()
        .map(|id| target_loss(result, id))
        .sum()
}

fn bounce_hit() -> f64 {
    // 开场持有 20 点好活。10 级天赋的一段弹射按 20% 等级基础值结算。
    0.2 * 100. * (1. + 5. * 20. / 260.)
}

#[test]
fn reaching_twenty_interactions_removes_the_button_until_the_next_stream() {
    let mut raw = raw(BASE, Front);
    raw.ally_skill_points = SkillPoints {
        initial: 20,
        maximum: 30,
    };
    let s = install(raw, build(BASE), 1.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    for count in 0..20 {
        let d = super::next_decision(&mut session);
        let hero = super::observed(&d, OWNER);
        close(
            hero.dynamic_values[&"sparxie.interactions".into()],
            f64::from(count),
        );
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].kind == Skill)
            .unwrap()
            .clone();
        if count == 0 {
            session.submit_targeted(d.id, op, CENTER).unwrap();
        } else {
            session.submit(d.id, Some(op)).unwrap();
        }
    }
    let d = super::next_decision(&mut session);
    assert!(d
        .legal
        .iter()
        .all(|op| s.allies[0].actions[op.action].kind == Basic));
    let hero = super::observed(&d, OWNER);
    close(hero.dynamic_values[&"sparxie.interactions".into()], 20.);
    let grand = hero.dynamic_values[&"sparxie.grand".into()];
    let minor = hero.dynamic_values[&"sparxie.minor".into()];
    close(grand + minor, 8.);
    assert!((0.0..=1.0).contains(&grand));
    let r = super::play_steps(&s, session, &[(0, Basic, Some(CENTER))]);
    assert_eq!(r.actions, 1);
    close(
        state(&r, OWNER).dynamic_values[&"sparxie.interactions".into()],
        0.,
    );
    close(state(&r, OWNER).dynamic_values[&"sparxie.grand".into()], 3.);
    close(
        state(&r, OWNER).dynamic_values[&"sparxie.minor".into()],
        25.,
    );
    close(f64::from(r.ally_skill_points), 1. + (3. - grand) * 2.);
    close(damage_total(&r), 100. + 24. * bounce_hit());
}

#[test]
fn free_engagement_spends_thrill_and_still_notifies_the_owner_once() {
    let mut b = build(BASE);
    b.traces.b2 = true;
    b.initial_energy = Some(160.);
    let mut s = raw(BASE, Front);
    s.max_actions = 2;
    s.ally_skill_points.initial = 0;
    let mut s = install(s, b, 1.);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::SkillPointsSpent,
        vec![Effect::Energy {
            amount: 9.,
            target: Target::SelfUnit,
        }],
    ));
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Skill, Some(CENTER)),
            (0, Basic, Some(CENTER)),
        ],
    );
    assert_eq!(r.actions, 2);
    close(state(&r, OWNER).energy, 54.);
    assert!(!state(&r, OWNER)
        .modifiers
        .iter()
        .any(|m| m.id == "sparxie.thrill"));
    assert!(matches!(r.ally_skill_points, 1 | 3));
}

#[test]
fn only_the_second_eidolon_grants_a_turn_at_the_end_of_the_moment() {
    use battle_core::decision::DecisionPoint;
    for rank in [0, 1, 2, 6] {
        let mut b = build(BASE);
        b.eidolons = rank;
        let mut s = install(raw(BASE, Front), b, 200.);
        s.max_actions = 3;
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        let hero = super::observed(&d, OWNER);
        let thrill = hero
            .modifiers
            .iter()
            .find(|m| m.id == "sparxie.thrill")
            .unwrap()
            .stacks;
        if rank >= 2 {
            assert_eq!(d.point, DecisionPoint::ExtraTurn);
            assert_eq!(thrill, 4);
        } else {
            assert_eq!(d.point, DecisionPoint::NormalTurn);
            assert_eq!(thrill, 2);
        }
    }
}

#[test]
fn backstage_auto_opens_a_stream_even_when_the_team_has_no_skill_points() {
    for stars in 1..=4 {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(S2, Back);
        s.ally_skill_points.initial = 0;
        let s = install(s, b, 1.);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1);
        assert!(damage_total(&r) > 0.);
        assert!(r.ally_skill_points >= if stars <= 2 { 4 } else { 5 });
        let hero = state(&r, OWNER);
        close(hero.dynamic_values[&"sparxie.interactions".into()], 0.);
        assert!(!hero.modifiers.iter().any(|m| m.id == "sparxie.stream"));
    }
}

#[test]
fn band_grants_the_star_dependent_speed_bonus_once_and_skips_roster_only_teammates() {
    for (stars, stacks) in [(1, 1), (2, 2), (3, 3), (4, 5)] {
        for active in [false, true] {
            let mut s = elation_scene(
                vec![(unit(OWNER, 100.), Front), (unit(UnitId(1), 80.), Back)],
                1,
                false,
            );
            add_elements(&mut s, &[Element::Fire, Element::Wind]);
            let mut b = build(S2);
            b.stars = stars;
            let mut team = elation_team(1.);
            if active {
                team.trait_status = vec![LineupTrait {
                    id: Some(101102),
                    members: 1,
                    active_threshold: 1,
                }];
            }
            let other = super::build_at(UnitId(1), 140502, Some(0.));
            s.install_lineup(&[other, b], team).unwrap();
            s.max_av = 1.;
            let r = simulate(&s, 42).unwrap();
            assert!(s.mechanics.roster_only.contains(&1));
            let count = |id| {
                state(&r, id)
                    .modifiers
                    .iter()
                    .filter(|m| m.id == "sparxie.band")
                    .map(|m| m.stacks)
                    .sum::<u32>()
            };
            assert_eq!(count(OWNER), if active { stacks } else { 0 });
            assert_eq!(count(UnitId(1)), 0);
            close(
                state(&r, OWNER).speed,
                100. + if active { 8. * f64::from(stacks) } else { 0. },
            );
        }
    }
}

#[test]
fn front_reserve_changes_the_automatic_opening_without_removing_the_manual_button() {
    for id in [BASE, S2] {
        let mut s = elation_scene(
            vec![(unit(OWNER, 100.), Front), (unit(LEFT, 5.), Front)],
            1,
            id == BASE,
        );
        add_elements(&mut s, &[Element::Fire]);
        s.ally_skill_points.initial = 1;
        s.install_lineup_with_fixed_allies(&[build(id)], elation_team(1.))
            .unwrap();
        s.mechanics
            .auto_profiles
            .entry(LEFT)
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let auto = simulate(&s, 42).unwrap();
        let basic = play(&s, &[(0, Basic, Some(CENTER))]);
        let stream = play(&s, &[(0, Skill, Some(CENTER)), (0, Basic, Some(CENTER))]);
        assert!(target_loss(&stream, CENTER) > target_loss(&basic, CENTER));
        if id == S2 {
            close(target_loss(&auto, CENTER), target_loss(&basic, CENTER));
            assert_eq!(auto.ally_skill_points, 2);
        } else {
            assert!(target_loss(&auto, CENTER) > target_loss(&basic, CENTER));
        }
    }
}
