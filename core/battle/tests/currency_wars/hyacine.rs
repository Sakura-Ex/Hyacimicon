//! 风堇 4.8。千点生命、技能满级、默认关闭行迹，按动作与受疗者核对。
use super::play;
use super::target_loss as loss;
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use BattleRow::{Back, Front};
const HYACINE: UnitId = UnitId(0);
const ALLY_A: UnitId = UnitId(1);
const ALLY_B: UnitId = UnitId(2);
const FIRST: UnitId = UnitId(3);
const SECOND: UnitId = UnitId(4);
const U: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Ultimate, None);
const S: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Skill, None);
const B: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Basic, Some(FIRST));
const A: (usize, ActionKind, Option<UnitId>) = (1, ActionKind::Basic, None);
fn build(id: u32) -> CharacterBuild {
    let mut b = super::build_at(HYACINE, id, Some(0.));
    b.levels.memosprite_skill = 6;
    b.levels.memosprite_talent = 6;
    b
}
fn raw(row: BattleRow) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(HYACINE, 100.), row),
            (unit(ALLY_A, 10.), Front),
            (unit(ALLY_B, 1.), Front),
        ],
        2,
    );
    s.ally_skill_points.initial = 3;
    for p in s.mechanics.element_profiles.values_mut() {
        p.damage_bonus = [(Element::Wind, 0.)].into();
        p.resistance = [(Element::Wind, 0.)].into();
    }
    for u in &s.allies {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1409 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn healing_and_sunny_health_follow_their_own_eidolon_increases() {
    for (rank, skill_heal, ultimate_heal, max_hp) in [
        (0, 109., 251.25, 1742.5),
        (3, 109., 283.75, 2347.5),
        (5, 155., 283.75, 2347.5),
    ] {
        let mut b = build(1409);
        b.eidolons = rank;
        b.levels.skill = 2;
        b.levels.ultimate = 7;
        b.initial_energy = Some(140.);
        let mut scene = raw(Front);
        scene.allies[1].initial_hp = 190.;
        let scene = install(scene, b);
        let skill = play(&scene, &[S]);
        close(state(&skill, ALLY_A).hp, 190. + skill_heal);
        let ult = play(&scene, &[U]);
        close(state(&ult, ALLY_A).hp, 190. + ultimate_heal);
        close(state(&ult, ALLY_A).max_hp, max_hp);
    }
}

#[test]
fn a_backliner_without_natural_turns_can_apply_the_team_speed_aura() {
    let mut s = raw(Back);
    s.allies[0].stats.speed = 0.;
    s.mechanics.inactive_turns.insert(HYACINE);
    s.mechanics.base_speed.clear();
    let s = install(s, build(140902));
    let r = simulate(&s, 42).unwrap();
    assert!(!s.mechanics.base_speed.contains_key(&HYACINE));
    close(state(&r, HYACINE).speed, 0.);
    close(state(&r, ALLY_A).speed, 12.);
}

fn base() -> Scenario {
    install(raw(Front), build(1409))
}
fn war(row: BattleRow, stars: u8) -> Scenario {
    let mut b = build(140902);
    b.stars = stars;
    install(raw(row), b)
}
fn ica(s: &Scenario) -> UnitId {
    s.mechanics.memosprites[0].unit.id
}
fn full(rank: u8) -> Scenario {
    let mut b = build(1409);
    b.initial_energy = Some(140.);
    b.eidolons = rank;
    install(raw(Front), b)
}

#[test]
fn basic_uses_hp_and_does_not_summon() {
    let s = base();
    let r = play(&s, &[B]);
    close(loss(&r, FIRST), 500.);
    close(loss(&r, SECOND), 0.);
    close(state(&r, HYACINE).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    assert!(!r
        .units
        .iter()
        .any(|u| u.id == ica(&s) && u.alive && !u.absent));
}
#[test]
fn automatic_summons_then_compares_team_reserve_and_remaining_points() {
    for id in [1409, 140902] {
        for (initial, reserve, left) in [(2, false, 2), (3, false, 1), (3, true, 3)] {
            let mut s = install(raw(Front), build(id));
            s.ally_skill_points.initial = initial;
            s.max_actions = 10;
            s.max_av = 201.;
            if reserve {
                s.mechanics
                    .auto_profiles
                    .entry(ALLY_A)
                    .or_default()
                    .tags
                    .insert(AutoTag::AdvancedReserve);
            }
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, left, "{id} {initial} {reserve}");
        }
    }
}

#[test]
fn advanced_reserve_yields_to_control_or_a_patient_below_half_hp() {
    for (control, cost, left) in [(false, 0.5, 3), (false, 0.51, 1), (true, 0., 1)] {
        let mut s = base();
        s.mechanics
            .auto_profiles
            .entry(ALLY_A)
            .or_default()
            .tags
            .insert(AutoTag::AdvancedReserve);
        // 隔离小伊卡在扣血后立即触发的治疗。
        s.allies[1].stats.incoming_healing_bonus = -1.;
        let effect = if control {
            timed_status(
                &mut s,
                "auto_control",
                StatusKind::Control,
                3,
                &[],
                None,
                Target::SelfUnit,
            )
            .unwrap()
        } else {
            Effect::ConsumeHp {
                cost: HpCost::Max { ratio: cost },
                minimum_hp: 1.,
                target: Target::SelfUnit,
            }
        };
        let mut t = Trigger::new(ALLY_A, BattleEvent::TurnEnd, vec![effect]);
        t.subject = Some(HYACINE.into());
        t.uses = 1;
        s.mechanics.register_trigger(t);
        s.max_actions = 10;
        s.max_av = 201.;
        assert_eq!(
            simulate(&s, 42).unwrap().ally_skill_points,
            left,
            "{control} {cost}"
        );
    }
}

#[test]
fn first_skill_heals_each_ally_summons_once_and_grants_75() {
    let mut s = raw(Front);
    s.allies[1].initial_hp = 300.;
    s.allies[2].initial_hp = 500.;
    let s = install(s, build(1409));
    let r = play(&s, &[S]);
    close(state(&r, ALLY_A).hp, 540.);
    close(state(&r, ALLY_B).hp, 740.);
    close(state(&r, HYACINE).energy, 75.);
    assert_eq!(r.ally_skill_points, 2);
    close(state(&r, ica(&s)).max_hp, 500.);
    close(state(&r, ica(&s)).speed, 0.);
}
#[test]
fn repeat_skill_keeps_the_same_sprite_without_another_summon_refund() {
    let mut s = base();
    s.max_actions = 2;
    let r = play(&s, &[S, S]);
    close(state(&r, HYACINE).energy, 105.);
    close(r.elapsed_av, 200.);
    close(loss(&r, FIRST), 0.);
    assert_eq!(r.ally_skill_points, 1);
}
#[test]
fn ultimate_raises_team_hp_and_ica_immediately_hits_both_targets() {
    let mut s = full(0);
    s.max_actions = 2;
    let r = play(&s, &[U]);
    close(r.elapsed_av, 0.);
    for id in [HYACINE, ALLY_A, ALLY_B] {
        close(state(&r, id).max_hp, 1900.);
    }
    close(loss(&r, FIRST), loss(&r, SECOND));
    assert!(loss(&r, FIRST) > 0.);
    close(state(&r, HYACINE).energy, 55.);
}
#[test]
fn sunny_weather_expires_before_the_third_natural_action() {
    let mut s = full(0);
    s.max_actions = 7;
    let r = play(&s, &[U, B, B, B]);
    close(r.elapsed_av, 300.);
    close(state(&r, HYACINE).max_hp, 1000.);
    close(state(&r, ALLY_A).max_hp, 1000.);
}
#[test]
fn low_health_trace_uses_pre_heal_ratio_including_exact_half() {
    let mut s = raw(Front);
    s.allies[1].initial_hp = 500.;
    s.allies[2].initial_hp = 501.;
    let mut b = build(1409);
    b.traces.b1 = true;
    let s = install(s, b);
    let r = play(&s, &[S]);
    close(state(&r, ALLY_A).hp, 800.);
    close(state(&r, ALLY_B).hp, 741.);
}
#[test]
fn speed_trace_has_strict_threshold_and_caps_at_400() {
    for (speed, hp, heal) in [
        (200., 1000., 240.),
        (201., 1200., 256. * 1.01),
        (410., 1200., 256. * 3.),
    ] {
        let mut s = raw(Front);
        s.allies[0].stats.speed = speed;
        s.allies[1].initial_hp = 10.;
        let mut b = build(1409);
        b.traces.b3 = true;
        let s = install(s, b);
        let r = play(&s, &[S]);
        close(state(&r, HYACINE).max_hp, hp);
        close(state(&r, ALLY_A).hp, 10. + heal);
    }
}
#[test]
fn speed_aura_ignores_roster_only_and_zero_speed_inactive_allies() {
    let mut s = raw(Front);
    s.mechanics.base_speed.clear();
    s.mechanics.currency_wars[1].row = Back;
    s.allies[2].stats.speed = 0.;
    s.mechanics.inactive_turns.insert(ALLY_B);
    s.install_lineup_with_fixed_allies(
        &[build(140902), CharacterBuild::new(ALLY_A, 151302)],
        TeamBuild::default(),
    )
    .unwrap();
    assert!(!s.is_participant(1));
    assert!(!s.mechanics.base_speed.contains_key(&ALLY_A));
    assert!(!s.mechanics.base_speed.contains_key(&ALLY_B));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY_B).speed, 0.);
}

#[test]
fn front_and_back_speed_aura_scale_by_stars() {
    for row in [Front, Back] {
        for (stars, mult) in [(1, 1.2), (2, 1.3), (3, 1.5)] {
            let s = war(row, stars);
            let r = simulate(&s, 42).unwrap();
            close(state(&r, ALLY_A).speed, 10. * mult);
            assert_eq!(s.mechanics.automatic_allies.contains(&HYACINE), row == Back);
        }
    }
}

fn spend(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 1.,
        target: Target::SelfUnit,
    }
}
#[test]
fn a_single_action_that_loses_hp_twice_costs_ica_once() {
    let mut s = raw(Front);
    s.allies[1].stats.speed = 90.;
    s.allies[1].actions = vec![action("cost", vec![spend(0.1), spend(0.1)])];
    let mut s = install(s, build(1409));
    s.max_actions = 2;
    let r = play(&s, &[S, A]);
    close(state(&r, ALLY_A).hp, 840.);
    close(state(&r, ica(&s)).hp, 480.);
    close(state(&r, ALLY_B).hp, 1000.);
}
#[test]
fn enemy_sweep_marks_all_damaged_allies_but_pays_one_cost() {
    let mut s = raw(Front);
    s.waves[0][0].stats.speed = 90.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(100., Target::AllEnemies)])];
    let mut s = install(s, build(1409));
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    for id in [HYACINE, ALLY_A, ALLY_B] {
        close(state(&r, id).hp, 940.);
    }
    close(state(&r, ica(&s)).hp, 380.);
}
#[test]
fn losing_health_grants_speed_only_to_the_affected_ally_at_e2() {
    for speed in [None, Some(90.), Some(80.)] {
        let mut b = build(1409);
        b.eidolons = 2;
        let mut s = raw(Front);
        s.allies[1].stats.speed = 90.;
        s.mechanics.base_speed.clear();
        if let Some(base) = speed {
            s.mechanics.base_speed.insert(ALLY_A, base);
        }
        s.allies[1].actions = vec![action("cost", vec![spend(0.1)])];
        let mut s = install(s, b);
        s.max_actions = 2;
        let r = play(&s, &[S, A]);
        close(state(&r, ALLY_A).speed, 90. + 0.3 * speed.unwrap_or(90.));
        close(state(&r, HYACINE).speed, 100.);
        close(state(&r, ica(&s)).speed, 0.);
    }
}
#[test]
fn rank_one_increases_the_ultimate_health_bonus() {
    let s = full(1);
    let r = play(&s, &[U]);
    close(state(&r, ALLY_A).max_hp, 2400.);
}
#[test]
fn technique_works_before_the_first_summon() {
    let mut b = build(1409);
    b.technique = true;
    let mut s = raw(Front);
    s.allies[1].initial_hp = 100.;
    let s = install(s, b);
    let r = play(&s, &[B]);
    close(state(&r, HYACINE).max_hp, 1200.);
    close(loss(&r, FIRST), 600.);
    assert!(state(&r, ALLY_A).hp >= 1000.);
}
#[test]
fn basic_after_skill_does_not_grant_ica_an_ordinary_action() {
    let mut s = base();
    s.max_actions = 3;
    let r = play(&s, &[S, B, B]);
    close(r.elapsed_av, 300.);
    close(loss(&r, FIRST), 1000.);
    close(loss(&r, SECOND), 0.);
}
#[test]
fn backline_permanent_sunshine_and_automatic_group_attack() {
    for (stars, hp) in [(1, 1900.), (2, 2200.), (3, 2800.)] {
        let mut s = war(Back, stars);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ALLY_A).max_hp, hp);
        close(state(&r, ALLY_B).max_hp, hp);
        close(state(&r, ica(&s)).speed, 0.);
        assert!(loss(&r, FIRST) > 0.);
        close(loss(&r, FIRST), loss(&r, SECOND));
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn rainbow_includes_the_thirty_percent_boundary() {
    for (cost, expected) in [(0.699, 301.), (0.7, 600.)] {
        let mut s = raw(Front);
        s.allies[1].stats.speed = 150.;
        s.allies[1].actions = vec![action("cost", vec![spend(cost)])];
        let s = install(s, build(140902));
        let r = play(&s, &[A]);
        close(state(&r, ALLY_A).hp, expected);
    }
}

fn tally(r: &BattleResult) -> f64 {
    state(r, HYACINE).dynamic_values[&"hyacine.healing".into()]
}

#[test]
fn named_healing_input_survives_sprite_installation_and_stays_in_its_branch() {
    let original = base();
    let mut fork = original.clone();
    fork.mechanics
        .dynamic_values
        .entry(HYACINE)
        .or_default()
        .insert("hyacine.healing".into(), 123.);
    let healed = play(&fork, &[S]);
    close(tally(&healed), 123. + 1020.);
    close(tally(&play(&original, &[S])), 1020.);
    close(tally(&play(&fork, &[S])), 1143.);
}

#[test]
fn summon_trait_uses_active_tier_and_replaces_stale_inputs() {
    for (members, tier, retained) in [(0, 0, 0.), (3, 2, 20.), (5, 4, 40.)] {
        let mut s = raw(Front);
        s.allies[1].stats.speed = 180.;
        s.allies[1].actions = vec![action(
            "other",
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.,
                flat: 100.,
                target: Target::SelfUnit,
            }],
        )];
        let status = |members, active_threshold| LineupTrait {
            id: Some(200602),
            members,
            active_threshold,
        };
        s.mechanics.trait_status = vec![status(8, 8)];
        let team = TeamBuild {
            trait_status: if members == 0 {
                vec![]
            } else {
                vec![status(members, tier)]
            },
            ..Default::default()
        };
        s.install_lineup_with_fixed_allies(&[build(140902)], team)
            .unwrap();
        let result = play(&s, &[A]);
        close(
            state(&result, HYACINE)
                .dynamic_values
                .get(&"hyacine.healing".into())
                .copied()
                .unwrap_or(0.),
            retained,
        );
    }
}
#[test]
fn all_overhealing_counts_including_the_sprite_share() {
    let s = base();
    let r = play(&s, &[S]);
    close(tally(&r), 3. * 240. + 300.);
}
#[test]
fn technique_tally_survives_until_ica_is_created() {
    let mut b = build(1409);
    b.technique = true;
    let mut s = install(raw(Front), b);
    let before = play(&s, &[B]);
    assert!(tally(&before) >= 2700.);
    s.max_actions = 2;
    let r = play(&s, &[B, S]);
    close(tally(&r), tally(&before) + 3. * 256. + 320.);
}
#[test]
fn attack_spends_half_the_tally_and_e6_spends_twelve_percent() {
    for (e, retained) in [(0, 0.5), (6, 0.88)] {
        let mut s = full(e);
        let before = play(&s, &[U]);
        s.max_actions = 2;
        let after = play(&s, &[U]);
        assert!(tally(&before) > 0.);
        // 六魂同时有一魂，小伊卡攻击后为自身治疗，计入下一笔。
        let post_heal = if e == 6 { 2497.5 * 0.08 } else { 0. };
        close(tally(&after), tally(&before) * retained + post_heal);
    }
}
#[test]
fn dismissal_and_new_summon_preserve_the_running_total_but_grant_only_fifteen() {
    let mut s = base();
    s.waves[0][0].stats.speed = 90.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(550., Target::AllEnemies)])];
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, HYACINE).energy, 120.);
    close(tally(&r), 2040.);
    close(r.elapsed_av, 170.);
}
#[test]
fn summon_trait_records_only_the_specified_fraction_of_other_healers_overheal() {
    for (level, fraction) in [(0, 0.), (2, 0.2), (4, 0.4), (6, 0.6), (8, 0.8)] {
        let mut s = raw(Front);
        s.allies[1].stats.speed = 180.;
        s.allies[1].actions = vec![action(
            "overheal",
            vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.,
                flat: 100.,
                target: Target::SelfUnit,
            }],
        )];
        s.install_lineup_with_fixed_allies(
            &[build(140902)],
            TeamBuild {
                trait_status: vec![LineupTrait {
                    id: Some(200602),
                    members: level,
                    active_threshold: level,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        let r = play(&s, &[A]);
        close(
            state(&r, HYACINE)
                .dynamic_values
                .get(&"hyacine.healing".into())
                .copied()
                .unwrap_or(0.),
            100. * fraction,
        );
    }
}
#[test]
fn two_low_allies_in_one_area_attack_spend_one_rainbow_even_when_two_are_available() {
    let mut s = install(raw(Front), build(140902));
    s.mechanics
        .dynamic_values
        .get_mut(&HYACINE)
        .unwrap()
        .insert("hyacine.rainbow".into(), 2.);
    s.waves[0][0].stats.speed = 500.;
    s.waves[0][0].actions = vec![action("wave", vec![damage(750., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, HYACINE).dynamic_values[&"hyacine.rainbow".into()],
        1.,
    );
    for id in [ALLY_A, ALLY_B] {
        close(state(&r, id).hp, 550.);
    }
    assert_eq!(r.actions, 1);
}

#[test]
fn rainbow_scans_the_team_once_and_keeps_its_request_through_an_action_end_heal() {
    for (initial, cost) in [(1000., 0.75), (250., 0.1)] {
        let mut s = raw(Front);
        s.allies[2].initial_hp = initial;
        s.allies[1].stats.speed = 300.;
        s.allies[1].actions = vec![action("cost", vec![spend(cost)])];
        let mut s = install(s, build(140902));
        s.mechanics.register_trigger(Trigger {
            subject: Some(ALLY_A.into()),
            ..Trigger::new(
                ALLY_A,
                BattleEvent::ActionEnd,
                vec![Effect::SetHpFraction {
                    fraction: 0.5,
                    target: Target::AllAllies,
                }],
            )
        });
        let r = play(&s, &[A]);
        for id in [ALLY_A, ALLY_B, HYACINE] {
            close(state(&r, id).hp, 800.);
        }
        close(
            state(&r, HYACINE).dynamic_values[&"hyacine.rainbow".into()],
            0.,
        );
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn rainbow_is_spent_once_and_does_not_require_a_summoned_sprite() {
    let mut s = raw(Front);
    s.allies[1].stats.speed = 300.;
    s.allies[1].actions = vec![action("cost", vec![spend(0.7)])];
    s.allies[2].initial_hp = 400.;
    let mut s = install(s, build(140902));
    s.max_actions = 2;
    let r = play(&s, &[A, A]);
    close(state(&r, ALLY_A).hp, 1.);
    close(state(&r, ALLY_B).hp, 700.);
    close(
        state(&r, HYACINE).dynamic_values[&"hyacine.rainbow".into()],
        0.,
    );
}

#[test]
fn cannot_insert_a_ready_ultimate_between_hyacine_and_icas_extra_turn() {
    use battle_core::engine::{BattleSession, BattleStep};
    let mut s = full(0);
    s.max_actions = 2;
    let mut ult = action("interrupt", vec![damage(1., Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.;
    s.allies[1].actions.push(ult);
    s.allies[1].initial_energy = 100.;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected opening choice")
    };
    assert!(d.legal.iter().any(|o| o.actor == 1));
    let op = d.legal.iter().find(|o| o.actor == 0).unwrap().clone();
    let id = d.id;
    session.submit(id, Some(op)).unwrap();
    assert!(!matches!(
        session.advance().unwrap(),
        BattleStep::Decision(_)
    ));
    let r = session.into_result().unwrap();
    close(state(&r, ALLY_A).energy, 100.);
    close(r.elapsed_av, 0.);
    assert!(loss(&r, FIRST) > 0.);
}

#[test]
fn first_ica_attack_uses_pre_sunshine_healing_and_three_stacks() {
    let mut s = full(0);
    s.max_actions = 2;
    let r = play(&s, &[U]);
    let recorded = 300. * 3. + 360.;
    close(loss(&r, FIRST), recorded * 0.2 * (1. + 0.8 * 3.));
    close(tally(&r), recorded * 0.5);
}
#[test]
fn backline_other_units_neither_trigger_nor_receive_icas_reactive_heal() {
    let mut s = raw(Back);
    s.mechanics.currency_wars[2].row = Back;
    s.allies[2].stats.speed = 130.;
    s.allies[2].actions = vec![action("spend", vec![spend(0.1)])];
    let mut s = install(s, build(140902));
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let mut first = s.clone();
    first.max_actions = 2;
    let prior = simulate(&first, 42).unwrap();
    close(state(&r, ALLY_B).hp, state(&prior, ALLY_B).hp - 190.);
    close(tally(&r), tally(&prior));
}
#[test]
fn silent_ica_cannot_be_advanced_into_a_normal_turn() {
    let mut s = base();
    s.max_actions = 2;
    let skill = s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == ActionKind::Skill)
        .unwrap();
    skill.effects.push(Effect::Advance {
        fraction: 1.,
        target: Target::OwnedMemosprite,
    });
    let r = play(&s, &[S, B]);
    close(r.elapsed_av, 200.);
    close(loss(&r, SECOND), 0.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn diagnostics_round_trip_retains_ica_healing_and_turn_order() {
    for row in [Front, Back] {
        let mut s = war(row, 2);
        s.max_actions = 15;
        let decoded: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let a = simulate(&s, 42).unwrap();
        let b = simulate(&decoded, 42).unwrap();
        close(a.elapsed_av, b.elapsed_av);
        close(tally(&a), tally(&b));
        close(loss(&a, FIRST), loss(&b, FIRST));
    }
}

#[test]
fn trace_two_removes_one_dispellable_debuff_from_each_ally() {
    for enabled in [false, true] {
        let mut s = raw(Front);
        s.waves[0][0].stats.speed = 120.;
        let debuffs = ["d1", "d2"].map(|id| {
            timed_status(
                &mut s,
                id,
                StatusKind::Debuff,
                4,
                &[],
                None,
                Target::AllEnemies,
            )
            .unwrap()
        });
        s.waves[0][0].actions = vec![action("curse", debuffs.into())];
        let mut b = build(1409);
        b.traces.b2 = enabled;
        let mut s = install(s, b);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        for id in [ALLY_A, ALLY_B] {
            assert_eq!(
                state(&r, id)
                    .modifiers
                    .iter()
                    .filter(|m| m.id == "cw/status/d1" || m.id == "cw/status/d2")
                    .count(),
                if enabled { 1 } else { 2 }
            );
        }
    }
}
#[test]
fn ica_resists_an_enemy_control_that_affects_its_owner() {
    let mut s = raw(Front);
    s.waves[0][0].stats.speed = 90.;
    let control = timed_status(
        &mut s,
        "control",
        StatusKind::Control,
        3,
        &[battle_core::modifiers::Property::Restrict(
            Permission::FollowUp,
        )],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.waves[0][0].actions = vec![action("lock", vec![control])];
    let mut s = install(s, build(1409));
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    let affected = |id| {
        state(&r, id)
            .modifiers
            .iter()
            .any(|m| m.id == "cw/status/control")
    };
    assert!(affected(HYACINE));
    assert!(!affected(ica(&s)));
}
#[test]
fn fourth_eidolon_converts_excess_speed_to_critical_damage() {
    let mut b = build(1409);
    b.eidolons = 4;
    b.traces.b1 = true;
    b.traces.b3 = true;
    let mut s = raw(Front);
    s.allies[0].stats.speed = 210.;
    let s = install(s, b);
    let r = play(&s, &[B]);
    close(loss(&r, FIRST), 1200. * 0.55 * 2.2);
}
#[test]
fn e6_backline_penetration_is_limited_to_front_attackers() {
    for row in [Front, Back] {
        let mut s = raw(Back);
        s.mechanics.currency_wars[1].row = row;
        s.allies[1].stats.speed = 130.;
        s.allies[1].actions = vec![action("attack", vec![damage(100., Target::AllEnemies)])];
        let mut b = build(140902);
        b.eidolons = 6;
        let mut s = install(s, b);
        s.max_actions = 2;
        let before = simulate(&s, 42).unwrap();
        s.max_actions = 3;
        let after = simulate(&s, 42).unwrap();
        close(
            loss(&after, FIRST) - loss(&before, FIRST),
            106. * if row == Front { 1.2 } else { 1. },
        );
    }
}
#[test]
fn backline_ultimate_restores_rainbows_up_to_four() {
    for stars in [1, 2, 3] {
        let mut b = build(140902);
        b.stars = stars;
        b.initial_energy = Some(140.);
        let mut s = install(raw(Back), b);
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, HYACINE).dynamic_values[&"hyacine.rainbow".into()],
            if stars == 3 { 3. } else { 2. },
        );
        s.mechanics
            .dynamic_values
            .get_mut(&HYACINE)
            .unwrap()
            .insert("hyacine.rainbow".into(), 3.);
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, HYACINE).dynamic_values[&"hyacine.rainbow".into()],
            4.,
        );
    }
}

#[test]
fn sprite_action_names_do_not_shorten_another_actors_buff() {
    for (id, skill) in [(1409, "ica.skill"), (1415, "cyrene.memo_skill")] {
        for (name, tick_ally) in [(skill, false), ("ordinary", false), (skill, true)] {
            for (cap, ticks) in [(1, 2), (6, 1)] {
                let mut s = scenario(
                    vec![unit(UnitId(0), 110.), unit(UnitId(1), 100.)],
                    vec![vec![unit(UnitId(2), 1.)]],
                );
                s.max_av = 95.;
                s.max_actions = cap;
                let buff = timed_status(
                    &mut s,
                    "clock",
                    StatusKind::Buff,
                    2,
                    &[],
                    None,
                    Target::SelfUnit,
                )
                .unwrap();
                s.allies[0].actions = vec![action(name, vec![buff])];
                if tick_ally {
                    s.mechanics.turn_ticks_on_actor.insert(UnitId(0));
                }
                let mut owner = CharacterBuild::new(UnitId(1), id);
                owner.initial_energy = Some(0.);
                s.install_lineup_with_fixed_allies(&[owner], TeamBuild::default())
                    .unwrap();
                assert!(s.mechanics.memosprites[0]
                    .unit
                    .actions
                    .iter()
                    .any(|a| a.id == skill));
                let r = simulate(&s, 42).unwrap();
                assert_eq!(r.actions, 1);
                let remaining = state(&r, UnitId(0))
                    .modifiers
                    .iter()
                    .find(|m| m.id == "cw/status/clock")
                    .and_then(|m| m.remaining_ticks);
                let expected = if tick_ally {
                    (ticks == 2).then_some(1)
                } else {
                    Some(ticks)
                };
                assert_eq!(
                    remaining, expected,
                    "role {id} action {name} tick_ally {tick_ally} cap {cap}"
                );
            }
        }
    }
}

#[test]
fn a_backline_hyacine_keeps_icas_own_row_and_a_preexisting_sprite_keeps_its_panel() {
    let mut s = raw(Back);
    s.mechanics.currency_wars[0].independent_multiplier = 1.13;
    const GUEST: UnitId = UnitId(5);
    s.mechanics.memosprites.push(Memosprite {
        owner: s.allies[1].id,
        unit: unit(GUEST, 1.),
        position: BattlePosition::Line {
            row: Front,
            slot: 8,
        },
        dismiss_on_owner_death: true,
        currency_wars: Some(CurrencyWarsPanel {
            independent_multiplier: 1.75,
            row: Front,
            ..Default::default()
        }),
    });
    let s = install(s, build(140902));
    let sprites = &s.mechanics.memosprites;
    assert_eq!(sprites.len(), 2);
    assert_eq!(sprites[0].unit.id, GUEST);
    assert_eq!(sprites[1].unit.id, UnitId(6));
    close(
        sprites[0]
            .currency_wars
            .as_ref()
            .unwrap()
            .independent_multiplier,
        1.75,
    );
    assert_eq!(sprites[1].owner, HYACINE);
    let ica = sprites[1].currency_wars.as_ref().unwrap();
    assert_eq!(s.mechanics.currency_wars[0].row, Back);
    assert_eq!(ica.row, Front);
    close(ica.independent_multiplier, 1.13);
    simulate(&s, 42).unwrap();
}
