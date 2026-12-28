//! 022 昔涟。以固定生命、零抗性、已击破目标区分冰伤和真实伤害。
use super::enemy_loss as lost;
use super::next_decision as next;
use super::observed;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*,
    decision::{Decision, DecisionPoint},
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;

fn build(id: u32) -> CharacterBuild {
    let mut b = super::build_at(UnitId(0), id, None);
    b.levels.memosprite_skill = 6;
    b.levels.memosprite_talent = 6;
    b
}
fn raw(n: usize) -> Scenario {
    raw_in_order(n, true)
}

fn raw_in_order(n: usize, cyrene_first: bool) -> Scenario {
    let (left, right) = if cyrene_first { (100., 1.) } else { (1., 100.) };
    let mut s = quantum_scene(
        vec![
            (unit(UnitId(0), left), Front),
            (unit(UnitId(1), right), Front),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    super::add_elements(
        &mut s,
        &[
            Element::Ice,
            Element::Physical,
            Element::Thunder,
            Element::Wind,
        ],
    );
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1415 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn charge(r: &BattleResult) -> f64 {
    state(r, UnitId(0)).ultimate_resource.unwrap()
}
#[test]
fn basic_scales_with_health_and_hits_only_the_selected_enemy() {
    let s = install(raw(2), build(1415));
    let r = play(&s, &[(0, Basic, Some(UnitId(3)))]);
    close(charge(&r), 1.);
    close(lost(&r, 0), 0.);
    close(lost(&r, 1), 600.);
}
#[test]
fn skill_grants_three_and_field_adds_true_damage_once_then_expires() {
    let mut s = install(raw(1), build(1415));
    s.max_actions = 3;
    let r = play(&s, &[(0, Skill, None), (0, Basic, None), (0, Basic, None)]);
    close(charge(&r), 5.);
    close(lost(&r, 0), 600. * 2.24);
}
#[test]
fn technique_opens_field_without_granting_skill_charge() {
    let mut b = build(1415);
    b.technique = true;
    let r = play(&install(raw(1), b), &[(0, Basic, None)]);
    close(charge(&r), 1.);
    close(lost(&r, 0), 744.);
}
#[test]
fn future_is_spent_once_until_cyrene_acts_again() {
    let mut s = raw(1);
    s.allies[1].stats.speed = 225.;
    s.max_actions = 4;
    let r = play(
        &install(s, build(1415)),
        &[
            (1, Basic, None),
            (1, Basic, None),
            (0, Basic, None),
            (1, Basic, None),
        ],
    );
    close(charge(&r), 3.);
}
#[test]
fn second_eidolon_gives_twelve_on_entry_without_an_ultimate() {
    for (e, n) in [(0, 1.), (1, 1.), (2, 13.)] {
        let mut b = build(1415);
        b.eidolons = e;
        close(charge(&play(&install(raw(1), b), &[(0, Basic, None)])), n);
    }
}
#[test]
fn speed_trace_has_a_threshold_and_a_penetration_cap() {
    for (speed, bonus, penetration) in [
        (179., 1.2, 0.),
        (180., 1.4, 0.),
        (181., 1.4, 0.02),
        (240., 1.4, 1.2),
        (260., 1.4, 1.2),
    ] {
        let mut b = build(1415);
        b.traces.b3 = true;
        let mut s = raw(1);
        s.allies[0].stats.speed = speed;
        s.mechanics
            .element_profiles
            .get_mut(&UnitId(2))
            .unwrap()
            .resistance
            .insert(Element::Ice, 0.4);
        let r = play(&install(s, b), &[(0, Basic, None)]);
        close(lost(&r, 0), 500. * bonus * (0.6 + penetration));
    }
}
#[test]
fn s2_wave_damage_has_separate_enemy_and_owner_hp_terms() {
    for (stars, rate, ice) in [(1, 0.08, 0.3), (2, 0.16, 0.4), (3, 0.24, 0.5)] {
        let mut b = build(141502);
        b.stars = stars;
        let mut s = raw(2);
        s.waves[0][1].stats.max_hp = 50000.;
        s.waves[0][1].initial_hp = 50000.;
        let r = simulate(&install(s, b), 42).unwrap();
        close(
            lost(&r, 0) - (50000. - state(&r, UnitId(3)).hp),
            50000. * rate,
        );
        close(
            lost(&r, 0),
            100000. * rate + 1000. * ice * 1.2 * [1.75, 2.45, 4.][usize::from(stars - 1)],
        );
    }
}
#[test]
fn every_s2_star_uses_its_own_field_multiplier() {
    for (stars, ratio) in [(1, 0.24), (2, 0.32), (3, 0.40)] {
        let mut b = build(141502);
        b.stars = stars;
        let mut s = install(raw(1), b);
        let opening = lost(&simulate(&s, 42).unwrap(), 0);
        s.max_actions = 2;
        let basic = lost(&play(&s, &[(0, Basic, None)]), 0) - opening;
        s.max_actions = 3;
        close(
            lost(&play(&s, &[(0, Skill, None), (0, Basic, None)]), 0) - opening,
            basic * (1. + ratio),
        );
    }
}

fn ready(mut s: Scenario, n: f64) -> Scenario {
    s.max_actions = 14;
    s.mechanics.resources.get_mut(&UnitId(0)).unwrap().initial = n;
    s
}
fn start<'a>(s: &'a Scenario) -> BattleSession<'a> {
    let mut session = BattleSession::new(s, 42).unwrap();
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    let op = d
        .legal
        .iter()
        .find(|o| o.actor == 0 && s.allies[0].actions[o.action].kind == Ultimate)
        .unwrap();
    session.submit(d.id, Some(op.clone())).unwrap();
    session
}
fn bless(session: &mut BattleSession<'_>, id: UnitId) -> Decision {
    let d = next(session);
    assert_eq!(d.point, DecisionPoint::ExtraTurn);
    let op = d
        .legal
        .iter()
        .find(|o| {
            session
                .legal_primary_targets(d.id, o)
                .is_ok_and(|list| list.contains(&id))
        })
        .expect("missing blessing");
    assert!(session
        .submit_targeted(d.id, op.clone(), UnitId(2))
        .is_err());
    session.submit_targeted(d.id, op.clone(), id).unwrap();
    d
}
#[test]
fn twelve_is_not_enough_before_the_first_cast() {
    for n in [12., 23.] {
        let s = ready(install(raw(1), build(1415)), n);
        let d = next(&mut BattleSession::new(&s, 42).unwrap());
        assert_eq!(d.point, DecisionPoint::NormalTurn);
        assert!(d
            .legal
            .iter()
            .all(|o| s.allies[o.actor].actions[o.action].kind != Ultimate));
    }
}
#[test]
fn opening_preserves_three_overflow_and_sprite_has_no_axis_or_own_hp_ratio() {
    let mut s = raw(1);
    s.allies[0].initial_hp = 500.;
    let s = ready(install(s, build(1415)), 27.);
    let mut session = start(&s);
    let d = bless(&mut session, UnitId(1));
    let sprite = s.mechanics.memosprites[0].unit.id;
    let a = observed(&d, UnitId(0));
    let b = observed(&d, sprite);
    assert_eq!(a.ultimate_resource, Some(15.));
    close(a.max_hp, 1240.);
    close(b.max_hp, 1240.);
    close(a.hp / a.max_hp, b.hp / b.max_hp);
    assert!(d
        .observation
        .axis
        .iter()
        .all(|x| x.id != EventId::Unit(sprite)));
    close(d.observation.now, 0.);
}
#[test]
fn enhanced_basics_never_refund_points_and_second_ultimate_spends_twelve() {
    let s = ready(install(raw(2), build(1415)), 27.);
    let mut session = start(&s);
    bless(&mut session, UnitId(1));
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(15.));
    session.submit(d.id, Some(d.legal[0].clone())).unwrap();
    let d = bless(&mut session, UnitId(1));
    assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(3.));
    for expected in [3., 6., 9.] {
        let d = next(&mut session);
        assert_eq!(d.point, DecisionPoint::NormalTurn);
        assert_eq!(d.legal.len(), 1);
        assert_eq!(d.observation.ally_skill_points, 3);
        assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(expected));
        session
            .submit_targeted(d.id, d.legal[0].clone(), UnitId(3))
            .unwrap();
    }
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(12.));
    assert_eq!(d.observation.ally_skill_points, 3);
    assert!(observed(&d, UnitId(3)).hp < observed(&d, UnitId(2)).hp);
    session.submit(d.id, Some(d.legal[0].clone())).unwrap();
    let d = bless(&mut session, UnitId(1));
    assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(0.));
}
#[test]
fn auto_compares_field_with_basic_and_reserves_the_last_point() {
    for id in [1415, 141502] {
        for (hp, reserve, gain) in [(1., false, 3.), (0.1, false, 1.), (1., true, 1.)] {
            let mut s = install(raw(1), build(id));
            // S2 入波追加攻击先占一次行动。
            s.max_actions = if id == 141502 { 2 } else { 1 };
            s.waves[0][0].initial_hp *= hp;
            s.ally_skill_points.initial = 1;
            if reserve {
                s.mechanics
                    .auto_profiles
                    .entry(UnitId(1))
                    .or_default()
                    .tags
                    .insert(AutoTag::AlwaysNeedsPoint);
            }
            let r = simulate(&s, 42).unwrap();
            assert_eq!(
                charge(&r),
                gain,
                "{id} {hp} {reserve} SP {} actions {}",
                r.ally_skill_points,
                r.actions
            );
        }
    }
}

#[test]
fn auto_weighs_a_regular_ally_against_the_dance() {
    for (damage_carry, bless) in [(9., false), (11., true)] {
        let mut s = raw(1);
        s.mechanics.currency_wars.clear();
        let mut team = TeamBuild::default();
        team.scores.insert(
            UnitId(1),
            AllyScore {
                damage_carry,
                ..Default::default()
            },
        );
        s.install_lineup_with_fixed_allies(&[build(1415)], team)
            .unwrap();
        let mut s = ready(s, 24.);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            state(&r, UnitId(1))
                .modifiers
                .iter()
                .any(|m| m.id == "cyrene.normal"),
            bless,
            "{damage_carry}"
        );
    }
}

#[test]
fn auto_blessing_moves_to_the_next_heir_after_a_permanent_grant() {
    let mut s = quantum_scene(
        vec![
            (unit(UnitId(0), 100.), Front),
            (unit(UnitId(1), 1.), Front),
            (unit(UnitId(2), 1.), Front),
        ],
        1,
    );
    super::add_elements(
        &mut s,
        &[
            Element::Ice,
            Element::Quantum,
            Element::Thunder,
            Element::Wind,
        ],
    );
    s.mechanics.currency_wars.clear();
    s.install_lineup(
        &[
            build(1415),
            CharacterBuild::new(UnitId(1), 1403),
            CharacterBuild::new(UnitId(2), 1402),
        ],
        TeamBuild::default(),
    )
    .unwrap();
    let mut s = ready(s, 24.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id == "cyrene.forever"));
    assert!(!state(&r, UnitId(2))
        .modifiers
        .iter()
        .any(|m| m.id == "cyrene.romance"));
    s.max_actions = 10;
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, UnitId(2))
        .modifiers
        .iter()
        .any(|m| m.id == "cyrene.romance"));
}

#[test]
fn automatic_runs_are_repeatable_across_all_eidolons() {
    for rank in 0..=6 {
        let mut b = build(1415);
        b.eidolons = rank;
        let s = ready(install(raw(2), b), 24.);
        let a = simulate(&s, 777).unwrap();
        let b = simulate(&s, 777).unwrap();
        assert_eq!(a.actions, b.actions);
        assert!(a.actions >= 8);
        close(lost(&a, 0), lost(&b, 0));
        assert!(lost(&a, 1) > 0.);
        assert!(state(&a, s.mechanics.memosprites[0].unit.id).alive);
    }
}
#[test]
fn phase_transition_uses_new_max_hp_for_second_wave_hit() {
    let mut s = raw(1);
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 50000.,
            ..Default::default()
        }],
    );
    s.max_actions = 2;
    let r = simulate(&install(s, build(141502)), 42).unwrap();
    close(state(&r, UnitId(2)).hp, 50000. * 0.92 - 630.);
}
fn duo(id: u32) -> Scenario {
    let mut s = raw(1);
    s.mechanics.currency_wars.clear();
    let mut b = CharacterBuild::new(UnitId(1), id);
    b.initial_energy = Some(0.);
    s.install_lineup(&[build(1415), b], TeamBuild::default())
        .unwrap();
    ready(s, 24.)
}
#[test]
fn first_cast_activates_acheron_without_forcing_her_to_spend_dream() {
    let s = duo(1308);
    let mut session = start(&s);
    let d = bless(&mut session, UnitId(1));
    assert_eq!(observed(&d, UnitId(1)).ultimate_resource, Some(9.));
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    assert!(d.legal.iter().any(|op| op.actor == 1));
    session.submit(d.id, None).unwrap();
    let d = next(&mut session);
    assert_eq!(observed(&d, UnitId(1)).ultimate_resource, Some(9.));
}
#[test]
fn phainon_waits_for_cyrenes_blessing_only_on_auto() {
    let mut s = duo(1408);
    s.mechanics.resources.get_mut(&UnitId(1)).unwrap().initial = 15.;
    s.mechanics.resources.get_mut(&UnitId(0)).unwrap().initial = 0.;
    s.max_actions = 1;
    let d = next(&mut BattleSession::new(&s, 42).unwrap());
    assert!(d
        .legal
        .iter()
        .any(|op| op.actor == 1 && s.allies[1].actions[op.action].kind == Ultimate));
    let waiting = |r: &BattleResult| {
        state(r, UnitId(1))
            .modifiers
            .iter()
            .any(|m| m.id == "cyrene.wait_for_blessing")
    };
    let before = simulate(&s, 42).unwrap();
    assert!(!state(&before, UnitId(1)).absent);
    assert!(waiting(&before));
    s.mechanics.resources.get_mut(&UnitId(0)).unwrap().initial = 24.;
    s.max_actions = 2;
    assert!(!waiting(&simulate(&s, 42).unwrap()));
}
#[test]
fn poem_of_worldbearing_reaches_the_real_form_and_renews_after_eight_turns() {
    let mut s = duo(1408);
    s.max_actions = 12;
    s.max_av = 2500.;
    let mut session = start(&s);
    bless(&mut session, UnitId(1));
    let d = next(&mut session);
    assert_eq!(observed(&d, UnitId(1)).ultimate_resource, Some(15.));
    session
        .submit(
            d.id,
            Some(d.legal.iter().find(|o| o.actor == 1).unwrap().clone()),
        )
        .unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        let op = d.legal.first().cloned();
        session.submit(id, op).unwrap();
    }
    let r = session.into_result().unwrap();
    assert!(state(&r, UnitId(0)).absent && state(&r, UnitId(1)).absent);
    let k = state(&r, UnitId(4));
    assert!(!k.absent);
    assert!(k.dynamic_values[&"phainon.remaining".into()] > 0.);
}

fn summoned(n: usize, tier: usize) -> Scenario {
    let mut s = raw(n);
    let team = TeamBuild {
        trait_status: vec![LineupTrait {
            id: Some(200602),
            members: tier,
            active_threshold: tier,
        }],
        ..Default::default()
    };
    s.install_lineup_with_fixed_allies(&[build(141502)], team)
        .unwrap();
    s
}
#[test]
fn summon_record_uses_only_effective_non_true_damage() {
    for tier in [2, 4, 6, 8] {
        let s = summoned(2, tier);
        let r = simulate(&s, 42).unwrap();
        let ice = lost(&r, 0) - 8000.;
        close(state(&r, UnitId(0)).max_hp, 1200.);
        assert!(ice > 0.);
        close(
            state(&r, UnitId(0)).dynamic_values[&"cw.cyrene.record".into()],
            2. * ice * (0.08 + 0.08 * (tier / 2) as f64),
        );
    }
    let r = simulate(&summoned(1, 0), 42).unwrap();
    assert!(!state(&r, UnitId(0))
        .dynamic_values
        .contains_key(&"cw.cyrene.record".into()));
}
#[test]
fn second_sprite_turn_releases_record_and_clears_the_counter() {
    let mut s = ready(summoned(2, 2), 27.);
    s.max_actions = 20;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let mut casts = 0;
    let mut turns = 0;
    for _ in 0..16 {
        let d = next(&mut session);
        let cy = observed(&d, UnitId(0));
        if d.point == DecisionPoint::ExtraTurn {
            let op = d
                .legal
                .iter()
                .find(|o| {
                    session
                        .legal_primary_targets(d.id, o)
                        .is_ok_and(|list| list.contains(&UnitId(1)))
                })
                .unwrap();
            session
                .submit_targeted(d.id, op.clone(), UnitId(1))
                .unwrap();
            turns += 1;
        } else if turns == 2 {
            assert_eq!(casts, 2);
            close(cy.dynamic_values[&"cw.cyrene.record".into()], 0.);
            // 第二次主动回合后，三点故事额外施放一次花箭。
            close(cy.dynamic_values[&"cw.cyrene.progress".into()], 1.);
            return;
        } else {
            let op = d.legal.iter().find(|o| o.actor == 0).unwrap();
            if s.allies[0].actions[op.action].kind == Ultimate {
                casts += 1;
            }
            session.submit(d.id, Some(op.clone())).unwrap();
        }
    }
    panic!("no release after two turns");
}
#[test]
fn remembrance_and_heir_teammates_are_counted_once_in_either_install_order() {
    for reversed in [true, false] {
        let mut s = raw(1);
        s.mechanics.currency_wars.clear();
        let mut b = build(1415);
        b.traces.b2 = true;
        let mut team = [b, CharacterBuild::new(UnitId(1), 1402)];
        if reversed {
            team.reverse();
        }
        s.install_lineup(&team, TeamBuild::default()).unwrap();
        let d = next(&mut BattleSession::new(&s, 42).unwrap());
        assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(2.));
    }
}
#[test]
fn blessing_a_regular_ally_is_timed_and_does_not_buff_the_enemy() {
    let s = ready(install(raw(1), build(1415)), 24.);
    let mut session = start(&s);
    bless(&mut session, UnitId(1));
    let d = next(&mut session);
    assert!(observed(&d, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id == "cyrene.normal"));
    for id in [UnitId(0), UnitId(2)] {
        assert!(!observed(&d, id)
            .modifiers
            .iter()
            .any(|m| m.id == "cyrene.normal"));
    }
}
#[test]
fn tribbie_and_aglaea_get_their_own_poems_instead_of_generic_damage() {
    for (id, modifier) in [(1403, "cyrene.tribbie"), (1402, "cyrene.weaving")] {
        let s = duo(id);
        let mut session = start(&s);
        bless(&mut session, UnitId(1));
        let d = next(&mut session);
        let a = observed(&d, UnitId(1));
        assert!(a.modifiers.iter().any(|m| m.id == modifier));
        if id == 1402 {
            close(a.dynamic_values[&AGLAEA_SPEED_STACKS.into()], 6.);
            assert!(!a.dynamic_values.contains_key(&"cyrene.weave".into()));
        }
        assert!(!a.modifiers.iter().any(|m| m.id == "cyrene.normal"));
    }
}
#[test]
fn hyacine_gets_two_charges_even_when_demiurge_blesses_someone_else() {
    let s = duo(1409);
    let mut session = start(&s);
    let d = next(&mut session);
    let op = d
        .legal
        .iter()
        .find(|o| {
            !session
                .legal_primary_targets(d.id, o)
                .is_ok_and(|ids| ids.contains(&UnitId(1)))
        })
        .unwrap();
    session.submit(d.id, Some(op.clone())).unwrap();
    let d = next(&mut session);
    close(
        observed(&d, UnitId(1)).dynamic_values[&"cyrene.sky".into()],
        2.,
    );
}

#[test]
fn a_slow_ally_uses_cyrenes_speed_for_the_aura() {
    for (speed, expected) in [(179., 120.), (180., 140.)] {
        let mut s = raw(1);
        s.allies[0].stats.speed = speed;
        s.allies[1].stats.speed = 99.;
        s.allies[1].actions = vec![action("probe", vec![damage(100., Target::AllEnemies)])];
        s.max_actions = 2;
        let mut b = build(1415);
        b.traces.b3 = true;
        let r = play(&install(s, b), &[(0, Basic, None), (1, Basic, None)]);
        close(lost(&r, 0), expected * 6.);
    }
}
#[test]
fn field_amplifies_each_hit_but_not_preexisting_true_damage() {
    let mut s = raw(1);
    s.allies[1].stats.speed = 110.;
    s.allies[1].actions = vec![action(
        "probe",
        vec![
            damage(100., Target::AllEnemies),
            damage(50., Target::AllEnemies),
            Effect::TrueDamage {
                amount: battle_core::expression::Expression::Constant { value: 100. },
                target: Target::AllEnemies,
            },
        ],
    )];
    let mut b = build(1415);
    b.technique = true;
    let r = play(&install(s, b), &[(1, Basic, None)]);
    close(lost(&r, 0), 150. * 1.2 * 1.24 + 100.);
}
#[test]
fn owner_taking_damage_updates_the_untargetable_sprite() {
    let mut s = raw(1);
    s.waves[0][0].stats.speed = 125.;
    s.waves[0][0].actions = vec![action("probe", vec![damage(110., Target::AllEnemies)])];
    let s = ready(install(s, build(1415)), 24.);
    let mut session = start(&s);
    bless(&mut session, UnitId(1));
    let d = next(&mut session);
    assert_eq!(d.point, DecisionPoint::Insert);
    session.submit(d.id, None).unwrap();
    let d = next(&mut session);
    let a = observed(&d, UnitId(0));
    let b = observed(&d, s.mechanics.memosprites[0].unit.id);
    assert!(a.hp < a.max_hp);
    close(a.hp / a.max_hp, b.hp / b.max_hp);
}
#[test]
fn a_full_ally_keeps_ultimate_overflow() {
    let mut s = duo(1408);
    s.mechanics.resources.get_mut(&UnitId(1)).unwrap().initial = 15.;
    let mut session = start(&s);
    let d = next(&mut session);
    assert_eq!(observed(&d, UnitId(1)).ultimate_resource, Some(15.));
}
#[test]
fn s2_first_ultimate_also_activates_a_real_backliner() {
    let mut s = raw(1);
    s.mechanics.currency_wars[1].row = BattleRow::Back;
    let mut b = build(141502);
    b.initial_energy = Some(24.);
    let mut friend = CharacterBuild::new(UnitId(1), 121502);
    friend.initial_energy = Some(0.);
    s.install_lineup(
        &[b, friend],
        TeamBuild {
            level_base_attack: 100.,
            ..Default::default()
        },
    )
    .unwrap();
    s.max_actions = 6;
    let mut session = start(&s);
    let d = next(&mut session);
    let a = observed(&d, UnitId(1));
    assert!(s.allies[1].max_energy > 0.);
    close(a.energy, s.allies[1].max_energy);
}

#[test]
fn two_immediate_casts_trigger_one_story_attack_and_only_e1_refunds_six() {
    for (rank, refund) in [(0, 0.), (1, 6.), (2, 6.), (4, 6.), (6, 6.)] {
        let mut b = build(1415);
        b.eidolons = rank;
        let s = ready(install(raw(1), b), if rank >= 2 { 12. } else { 24. });
        let mut session = start(&s);
        let d = bless(&mut session, UnitId(1));
        assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(12.));
        let d = next(&mut session);
        assert_eq!(d.point, DecisionPoint::Insert);
        close(d.observation.now, 0.);
        session.submit(d.id, Some(d.legal[0].clone())).unwrap();
        let d = bless(&mut session, UnitId(1));
        close(d.observation.now, 0.);
        assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(0.));
        let d = next(&mut session);
        assert_eq!(observed(&d, UnitId(0)).ultimate_resource, Some(refund));
        let loss = 100000. - observed(&d, UnitId(2)).hp;
        if rank == 0 {
            assert!(loss > 1000. && loss < 3000.);
        } else {
            assert!(loss > 12000., "rank={rank} loss={loss}");
        }
    }
}
#[test]
fn lethal_blow_still_returns_cyrene_and_her_memosprite_despite_worldbearing() {
    let mut s = duo(1408);
    s.waves[0][0].stats.speed = 80.;
    s.waves[0][0].actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies)])];
    let mut session = start(&s);
    bless(&mut session, UnitId(1));
    let d = next(&mut session);
    session
        .submit(
            d.id,
            Some(d.legal.iter().find(|o| o.actor == 1).unwrap().clone()),
        )
        .unwrap();
    for _ in 0..14 {
        let d = next(&mut session);
        if d.observation
            .units
            .iter()
            .any(|u| u.id == UnitId(4) && u.absent)
        {
            for id in [UnitId(0), UnitId(1), UnitId(3)] {
                let u = observed(&d, id);
                assert!(!u.absent && u.alive, "{id}");
            }
            return;
        }
        let op = if d.point == DecisionPoint::Insert {
            None
        } else {
            d.legal.first().cloned()
        };
        session.submit(d.id, op).unwrap();
    }
    panic!("Khaslana did not return the party");
}

#[test]
fn cyrene_unlocks_silver_wolf_by_filling_only_missing_hidden_score() {
    for (start_score, expected) in [(0., 60.), (58., 60.), (59., 60.), (120., 121.)] {
        let mut s = raw(1);
        s.mechanics.currency_wars.clear();
        let mut wolf = CharacterBuild::new(UnitId(1), 1506);
        wolf.traces = Traces {
            b1: false,
            b2: false,
            b3: false,
        };
        s.install_lineup(&[build(1415), wolf], super::elation_team(1.))
            .unwrap();
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(1))
            .unwrap()
            .insert("silver_wolf_999/score".into(), start_score);
        let s = ready(s, 24.);
        let mut session = start(&s);
        let d = bless(&mut session, UnitId(1));
        close(
            observed(&d, UnitId(1)).dynamic_values[&"silver_wolf_999/score".into()],
            expected,
        );
        let d = next(&mut session);
        assert_eq!(d.point, DecisionPoint::Insert);
        assert!(d.legal.iter().any(|op| op.actor == 1));
    }
}

#[test]
fn activation_during_transformation_preserves_charges_and_blocks_reentry() {
    let mut s = raw(1);
    s.mechanics.currency_wars.clear();
    let wolf = CharacterBuild::new(UnitId(1), 1506);
    s.install_lineup(&[build(1415), wolf], super::elation_team(1.))
        .unwrap();
    let vars = s.mechanics.dynamic_values.get_mut(&UnitId(1)).unwrap();
    vars.insert("silver_wolf_999/score".into(), 118.);
    vars.insert("silver_wolf_999/remain".into(), 2.);
    let s = ready(s, 24.);
    let mut session = start(&s);
    let d = bless(&mut session, UnitId(1));
    let values = &observed(&d, UnitId(1)).dynamic_values;
    close(values[&"silver_wolf_999/score".into()], 119.);
    close(values[&"silver_wolf_999/remain".into()], 2.);
    let d = next(&mut session);
    assert!(!d
        .legal
        .iter()
        .any(|op| op.actor == 1 && s.allies[1].actions[op.action].kind == Ultimate));
}

#[test]
fn a_duplicate_sprite_link_rolls_back_and_a_retry_binds_the_correct_owner() {
    for cyrene_first in [false, true] {
        let (cyrene, ally, sprite) = if cyrene_first {
            (UnitId(0), UnitId(1), UnitId(4))
        } else {
            (UnitId(1), UnitId(0), UnitId(3))
        };
        let mut s = raw_in_order(1, cyrene_first);
        s.mechanics.currency_wars.clear();
        let mut cy = build(1415);
        cy.owner = cyrene;
        let team = [cy, CharacterBuild::new(ally, 1402)];
        s.mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: sprite,
                modifier: "cyrene.normal".into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode: StatusLinkMode::Shared,
            });
        for mode in [StatusLinkMode::Shared, StatusLinkMode::Copy] {
            s.mechanics.memosprite_status_links[0].mode = mode;
            let error =
                super::rejected_install(&mut s, |s| s.install_lineup(&team, TeamBuild::default()));
            assert_eq!(
                error,
                format!("duplicate memosprite status link for {sprite} and cyrene.normal")
            );
        }
        s.mechanics.memosprite_status_links[0].direction = StatusLinkDirection::SpriteToOwner;
        s.install_lineup(&team, TeamBuild::default()).unwrap();
        let links: Vec<_> = s
            .mechanics
            .memosprite_status_links
            .iter()
            .filter(|link| link.memosprite == sprite)
            .map(|link| link.modifier.as_str())
            .collect();
        assert!(
            links.ends_with(&["cyrene.normal", "cyrene.weaving"]),
            "{links:?}"
        );
        let events: Vec<_> = s
            .mechanics
            .triggers
            .iter()
            .filter(|t| t.owner == EventId::Unit(ally))
            .map(|t| (t.event, t.subject.clone()))
            .collect();
        assert!(
            events.ends_with(&[
                (BattleEvent::AttackCompleted, Some(ally.into())),
                (BattleEvent::AttackCompleted, Some(sprite.into())),
                (BattleEvent::MemospriteExit, Some(sprite.into())),
            ]),
            "{events:?}"
        );
        simulate(&s, 42).unwrap();
    }
}

#[test]
fn release_locks_the_divisor_but_skips_enemies_killed_by_ice() {
    let run = |record| {
        let mut s = summoned(3, 2);
        // 单独施放真实的三段释放，排除开场伤害和忆灵排队对记录值的影响。
        assert_eq!(
            s.mechanics.insert_abilities[&UnitId(0)]["cw.cyrene.release"].priority,
            InsertAbilityPriority::Attack
        );
        s.mechanics.triggers.clear();
        s.mechanics.priority_triggers.clear();
        let release = s.allies[0]
            .actions
            .iter()
            .find(|a| a.id == "cw.cyrene.release")
            .unwrap()
            .effects
            .clone();
        s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Basic)
            .unwrap()
            .effects = release;
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert("cw.cyrene.record".into(), record);
        s.waves[0][0].initial_hp = 1.;
        play(&s, &[(0, Basic, None)])
    };
    let ice = run(0.);
    let full = run(300.);
    assert!(!state(&ice, UnitId(2)).alive);
    close(state(&full, UnitId(2)).hp, 0.);
    // PC03 在三次命中前锁定分母，第一段冰伤击杀后不再向存活目标转分。
    for i in [1, 2] {
        close(lost(&full, i) - lost(&ice, i), 300. / 3.);
    }
}

#[test]
fn second_sprite_attack_phases_the_only_enemy_then_releases_once_before_normal_turn() {
    for clear in [false, true] {
        let mut s = ready(summoned(1, 2), 27.);
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert("cw.cyrene.progress".into(), 1.);
        super::phase_first_enemy(&mut s, 3000., clear);
        let mut session = start(&s);
        let d = next(&mut session);
        assert_eq!(d.point, DecisionPoint::ExtraTurn);
        let attack = d
            .legal
            .iter()
            .find(|op| {
                s.mechanics.memosprites[0].unit.actions[op.action].id == "cyrene.memo_ultimate"
            })
            .unwrap()
            .clone();
        session.submit(d.id, Some(attack)).unwrap();
        // 忽略额外的手动终结技窗口。开波攻击和记录释放是两项独立请求。
        let normal = loop {
            let d = next(&mut session);
            if d.point != DecisionPoint::Insert {
                break d;
            }
            session.submit(d.id, None).unwrap();
        };
        assert_eq!(normal.point, DecisionPoint::NormalTurn);
        let cy = observed(&normal, UnitId(0));
        close(cy.dynamic_values[&"cw.cyrene.progress".into()], 0.);
        close(cy.dynamic_values[&"cw.cyrene.record".into()], 0.);
        let foe = observed(&normal, UnitId(2));
        // 第二阶段开波后余 89840.13824，随后释放冰伤 1349.9136 和记录的真伤 758.69184。
        close(foe.hp, 89840.13824 - 1349.9136 - 758.69184);
    }
}

#[test]
fn cipher_blessing_switches_both_defense_tiers_when_skill_moves_patron() {
    for reversed in [false, true] {
        let mut s = raw(2);
        s.mechanics.currency_wars.clear();
        s.waves[0][0].stats.max_hp = 150000.;
        s.allies[1].stats.speed = 120.;
        for u in &s.allies {
            s.mechanics.base_speed.insert(u.id, u.stats.speed);
            s.mechanics.base_attack.insert(u.id, u.stats.attack);
        }
        let mut team = [build(1415), super::build_at(UnitId(1), 1406, Some(0.))];
        if reversed {
            team.reverse();
        }
        s.install_lineup(&team, TeamBuild::default()).unwrap();
        let s = ready(s, 24.);
        let mut session = start(&s);
        bless(&mut session, UnitId(1));
        let check = |d: &Decision, patron: UnitId, other: UnitId| {
            let has = |id: UnitId, key: &str| observed(d, id).modifiers.iter().any(|m| m.id == key);
            assert!(has(UnitId(1), "cyrene.cipher"));
            assert!(!has(UnitId(1), "cyrene.normal"));
            for (id, marked) in [(patron, true), (other, false)] {
                assert_eq!(has(id, "cipher/patron"), marked);
                assert_eq!(has(id, "cyrene.cipher_patron_def_down"), marked);
                assert_eq!(has(id, "cyrene.cipher_def_down"), !marked);
            }
        };
        let mut d = next(&mut session);
        while d.point == DecisionPoint::Insert {
            session.submit(d.id, None).unwrap();
            d = next(&mut session);
        }
        check(&d, UnitId(2), UnitId(3));
        let op = d
            .legal
            .iter()
            .find(|o| o.actor == 1 && s.allies[1].actions[o.action].kind == Skill)
            .unwrap_or_else(|| panic!("{:?} {:?}", d.point, d.legal))
            .clone();
        session.submit_targeted(d.id, op, UnitId(3)).unwrap();
        check(&next(&mut session), UnitId(3), UnitId(2));
    }
}

#[test]
fn castorice_overflow_is_spent_at_summon_and_locks_the_enemy_count() {
    for (foes, grant, expected) in [
        (2, 17000., 0.36),
        (3, 17000., 0.12),
        (2, 45000., 0.72),
        (3, 339., 0.),
    ] {
        let mut s = raw(foes);
        s.mechanics.currency_wars.clear();
        for u in &mut s.allies {
            u.stats.level = 80;
        }
        let mut c = super::build_at(UnitId(1), 1407, Some(0.));
        c.levels.memosprite_skill = 6;
        c.levels.memosprite_talent = 6;
        s.install_lineup(&[build(1415), c], TeamBuild::default())
            .unwrap();
        let mut s = ready(s, 24.);
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(1))
            .unwrap()
            .insert("castorice/newbud".into(), 34000.);
        let mut trigger = Trigger::new(
            UnitId(1),
            BattleEvent::ActionEnd,
            vec![Effect::UltimateResource {
                amount: battle_core::expression::Expression::Constant { value: grant },
                target: Target::SelfUnit,
            }],
        );
        trigger.subject = Some(EventId::Unit(s.mechanics.memosprites[0].unit.id));
        trigger.uses = 1;
        s.mechanics.triggers.push(trigger);
        let mut session = start(&s);
        bless(&mut session, UnitId(1));
        let d = next(&mut session);
        let owner = observed(&d, UnitId(1));
        assert!(owner.modifiers.iter().any(|m| m.id == "cyrene.castorice"));
        close(
            owner.ultimate_resource.unwrap(),
            (34000. + grant).min(68000.),
        );
        let op = d
            .legal
            .iter()
            .find(|o| o.actor == 1 && s.allies[1].actions[o.action].kind == Ultimate)
            .unwrap()
            .clone();
        session.submit(d.id, Some(op)).unwrap();
        let d = next(&mut session);
        let after = observed(&d, UnitId(1));
        close(after.ultimate_resource.unwrap(), 0.);
        close(
            after.dynamic_values[&"cyrene.castorice_bonus".into()],
            expected,
        );
    }
}

#[test]
fn beyond_sprite_receives_and_loses_castorice_party_healing() {
    let mut s = raw(1);
    s.mechanics.currency_wars.clear();
    let mut c = super::build_at(UnitId(1), 1407, Some(0.));
    c.eidolons = 4;
    c.levels.memosprite_skill = 6;
    c.levels.memosprite_talent = 6;
    s.install_lineup(&[build(1415), c], TeamBuild::default())
        .unwrap();
    let mut s = ready(s, 24.);
    let mut end = Trigger::new(
        UnitId(1),
        BattleEvent::ActionEnd,
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 1. },
            minimum_hp: 0.,
            target: Target::SelfUnit,
        }],
    );
    end.subject = Some(EventId::Unit(UnitId(3)));
    end.uses = 1;
    s.mechanics.triggers.push(end);
    let mut session = start(&s);
    let d = bless(&mut session, UnitId(1));
    let has = |id| {
        observed(&d, id)
            .modifiers
            .iter()
            .any(|m| m.id == "castorice/healing")
    };
    assert!(has(UnitId(0)));
    assert!(has(UnitId(3)));
    let after = next(&mut session);
    close(observed(&after, UnitId(1)).hp, 0.);
    for id in [UnitId(0), UnitId(3)] {
        assert!(!observed(&after, id)
            .modifiers
            .iter()
            .any(|m| m.id == "castorice/healing"));
    }
}

#[test]
fn forked_field_keeps_charge_and_true_damage_local_to_the_selected_branch() {
    let mut s = install(raw(1), build(1415));
    s.max_actions = 2;
    let mut parent = BattleSession::new(&s, 42).unwrap();
    let _ = next(&mut parent);
    let child = parent.fork().unwrap();
    let field = super::play_steps(&s, child, &[(0, Skill, None), (0, Basic, None)]);
    let plain = super::play_steps(&s, parent, &[(0, Basic, None), (0, Basic, None)]);
    close(charge(&field), 4.);
    close(charge(&plain), 2.);
    close(lost(&plain, 0), 1200.);
    close(lost(&field, 0), 600. * 1.24);
    assert_eq!(field.ally_skill_points, 3);
    assert_eq!(plain.ally_skill_points, 5);
}
