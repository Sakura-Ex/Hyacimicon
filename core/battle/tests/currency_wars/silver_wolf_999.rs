use super::{elation_build, elation_scene, elation_team, play};
use crate::common::*;
use battle_core::{engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;

fn scene(b: CharacterBuild, speed: f64) -> Scenario {
    let mut s = elation_scene(vec![(unit("wolf", 100.), Front)], 2, b.id == 1506);
    s.install_lineup(&[b], elation_team(speed)).unwrap();
    s
}
fn score(r: &BattleResult) -> f64 {
    state(r, "wolf").dynamic_values["silver_wolf_999/score"]
}
#[test]
fn skill_gains_five_more_points_than_basic_and_hits_both() {
    let s = scene(elation_build("wolf", 1506), 1.);
    let normal = play(&s, &[(0, Basic, Some("f1"))]);
    close(state(&normal, "f0").hp, 100000.);
    assert!(state(&normal, "f1").hp < 100000.);
    let skill = play(&s, &[(0, Skill, None)]);
    close(score(&skill) - score(&normal), 5.);
    assert_eq!(skill.ally_skill_points, 2);
    for id in ["f0", "f1"] {
        assert!(state(&skill, id).hp <= 99984.);
    }
}
#[test]
fn untransformed_performance_adds_score_without_attacking() {
    let r = simulate(&scene(elation_build("wolf", 1506), 200.), 42).unwrap();
    close(score(&r), 17.);
    close(state(&r, "f0").hp, 100000.);
    close(state(&r, "f1").hp, 100000.);
}
#[test]
fn transform_advances_immediately_then_three_enhanced_basics_clear_score() {
    let mut b = elation_build("wolf", 1506);
    b.initial_energy = Some(0.);
    let mut s = scene(b, 1.);
    s.mechanics
        .dynamic_values
        .get_mut("wolf")
        .unwrap()
        .insert("silver_wolf_999/score".into(), 59.);
    s.max_actions = 4;
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Basic, None),
            (0, Basic, None),
            (0, Basic, None),
        ],
    );
    close(score(&r), 0.);
    close(r.elapsed_av, 200.);
    for id in ["f0", "f1"] {
        assert!(state(&r, id).hp < 99900.);
    }
}

#[test]
fn war_score_and_caps_are_independent_of_energy() {
    let mut b = elation_build("wolf", 150602);
    b.initial_energy = Some(0.);
    let mut s = scene(b, 1.);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(score(&r), 61.);
    close(
        state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
        3.,
    );
    s.mechanics
        .dynamic_values
        .get_mut("wolf")
        .unwrap()
        .insert("silver_wolf_999/score".into(), 299.);
    close(score(&play(&s, &[(0, Ultimate, None)])), 300.);
}
#[test]
fn cross_wave_barrage_resumes_at_the_same_av_and_charges_once() {
    let mut s = scene(elation_build("wolf", 150602), 1.);
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = 0.01;
    s.waves.push(vec![next]);
    s.max_actions = 3;
    let r = play(
        &s,
        &[(0, Ultimate, None), (0, Basic, None), (0, Basic, None)],
    );
    close(r.elapsed_av, 0.);
    assert_eq!(r.waves_cleared, 1);
    assert!(state(&r, "f1").hp < 99900.);
    close(
        state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
        2.,
    );
    close(state(&r, "wolf").dynamic_values["silver_wolf_999/hits"], 0.);
}

#[test]
fn rejects_duplicate_wrong_tier_and_foreign_console_choices() {
    for (id, ids) in [
        (150602, vec![353301, 353301]),
        (150602, vec![353502]),
        (150602, vec![353301, 353404]),
        (1502, vec![353302]),
    ] {
        let mut b = elation_build("wolf", id);
        b.silver_wolf_console = ids;
        let mut s = elation_scene(vec![(unit("wolf", 100.), Front)], 1, false);
        assert!(s.install_lineup(&[b], elation_team(1.)).is_err());
        assert!(s.mechanics.aha_moment.is_none());
    }
}
#[test]
fn every_console_choice_at_its_own_tier_installs_and_modifies_speed() {
    for id in (353301..=353304)
        .chain(353401..=353408)
        .chain(353501..=353508)
        .chain([353601])
    {
        let mut b = elation_build("wolf", 150602);
        b.silver_wolf_console = match id {
            353301..=353304 => vec![id],
            353401..=353408 => vec![353301, id],
            _ => vec![353301, 353401, id],
        };
        b.stars = b.silver_wolf_console.len() as u8;
        let speed = match id {
            353301..=353304 => 110.,
            353401..=353408 => 130.,
            353601 => 229.,
            _ => 170.,
        };
        let r = play(&scene(b, 1.), &[(0, Ultimate, None)]);
        close(state(&r, "wolf").speed, speed);
    }
}
#[test]
fn eidolon_two_extra_basic_is_free_only_in_currency_wars() {
    for (id, initial, remain) in [(1506, 119., 3.), (150602, 59., 4.)] {
        let mut b = elation_build("wolf", id);
        b.eidolons = 2;
        let mut s = scene(b, 1.);
        s.mechanics
            .dynamic_values
            .get_mut("wolf")
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
        close(r.elapsed_av, 0.);
        close(
            state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
            remain,
        );
    }
}
#[test]
fn only_basic_borrows_the_star_specific_share_of_damage_bonus() {
    for (stars, share) in [(1, 0.6), (2, 0.7), (3, 0.8)] {
        let mut b = elation_build("wolf", 150602);
        b.stars = stars;
        let mut s = scene(b, 1.);
        let hit =
            |s: &Scenario, kind, target| 100000. - state(&play(s, &[(0, kind, target)]), "f0").hp;
        let normal = hit(&s, Basic, Some("f0"));
        let skill = hit(&s, Skill, None);
        s.mechanics
            .aha_moment
            .as_mut()
            .unwrap()
            .bonuses
            .damage_bonus = 1.;
        close(hit(&s, Basic, Some("f0")), normal * (1. + share));
        close(hit(&s, Skill, None), skill);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_kill_on_bullet_twenty_five_keeps_the_first_box() {
    let mut s = scene(elation_build("wolf", 150602), 1.);
    let next = s.waves[0].pop().unwrap();
    s.max_actions = 2;
    let control = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
    let hits = control
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.actor == "wolf")
        .take(25)
        .map(|e| e.amount.unwrap())
        .collect::<Vec<_>>();
    assert_eq!(hits.len(), 25);
    s.waves[0][0].initial_hp = hits.iter().sum::<f64>() - 0.001;
    s.waves.push(vec![next]);
    let interrupted = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
    let vars = &state(&interrupted, "wolf").dynamic_values;
    close(vars["silver_wolf_999/hits"], 75.);
    close(vars["silver_wolf_999/boxes"], 3.);
    s.max_actions = 3;
    let resumed = play(
        &s,
        &[(0, Ultimate, None), (0, Basic, None), (0, Basic, None)],
    );
    let first = resumed
        .events
        .iter()
        .find(|e| e.kind == "damage" && e.target.as_deref() == Some("f1"))
        .unwrap();
    assert!(first.amount.unwrap() > hits[0] * 10.);
}

fn set_var(key: &str, value: f64, target: Target) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target,
        value: battle_core::expression::Expression::Constant { value },
    }
}

#[test]
fn capped_initial_score_and_runtime_crossings_refresh_damage_before_the_hit() {
    // 一星面板 150%，第三档多 15%。开场和战技起手共增加 61 分。
    for (initial, first) in [
        (0., 150.),
        (118., 150.),
        (119., 172.5),
        (299., 172.5),
        (300., 172.5),
    ] {
        let mut s = scene(elation_build("wolf", 150602), 1.);
        s.mechanics
            .dynamic_values
            .get_mut("wolf")
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        let skill = s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Skill)
            .unwrap();
        skill.effects = vec![
            damage(100., Target::AllEnemies),
            set_var("silver_wolf_999/score", 0., Target::SelfUnit),
            damage(100., Target::AllEnemies),
            set_var("silver_wolf_999/score", 180., Target::SelfUnit),
            damage(100., Target::AllEnemies),
        ];
        let r = play(&s, &[(0, Skill, None)]);
        close(score(&r), 180.);
        close(super::enemy_loss(&r, 0), first + 150. + 172.5);
        #[cfg(feature = "diagnostics")]
        {
            let saved = battle_core::diagnostics::ScenarioFile::from_slice(
                &serde_json::to_vec(&s).unwrap(),
            )
            .unwrap()
            .battle;
            let replay = play(&saved, &[(0, Skill, None)]);
            close(super::enemy_loss(&replay, 1), first + 150. + 172.5);
        }
    }
}

#[test]
fn nested_score_rewards_are_local_and_only_cross_new_thresholds() {
    let mut s = elation_scene(
        vec![(unit("wolf", 100.), Front), (unit("other", 1.), Front)],
        1,
        false,
    );
    let mut b = elation_build("wolf", 150602);
    b.eidolons = 2;
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    let key = "silver_wolf_999/score";
    let remain = "silver_wolf_999/remain";
    let skill = s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap();
    skill.effects = vec![
        set_var(remain, 3., Target::SelfUnit),
        set_var(key, 999., Target::AllAllies),
        set_var(key, 999., Target::AllAllies),
        set_var(key, 119., Target::SelfUnit),
        set_var(key, 120., Target::SelfUnit),
    ];
    let r = play(&s, &[(0, Skill, None)]);
    close(state(&r, "other").dynamic_values[key], 999.);
    close(score(&r), 120.);
    // 首次跨 120/240 两档，再次封顶不叠加。跌回 119 后重新跨过 120。
    close(state(&r, "wolf").dynamic_values[remain], 6.);
}

#[test]
fn score_rules_reject_out_of_range_and_absent_owners_before_battle() {
    use battle_core::engine::BattleSession;
    for (owner, reason) in [(2, "out of bounds"), (1, "not a participant")] {
        let mut s = elation_scene(
            vec![
                (unit("wolf", 100.), Front),
                (unit("idle", 1.), BattleRow::Back),
            ],
            1,
            false,
        );
        s.install_lineup(
            &[
                elation_build("wolf", 150602),
                CharacterBuild::new("idle", 121802),
            ],
            elation_team(1.),
        )
        .unwrap();
        s.mechanics.silver_wolf_999.as_mut().unwrap().0 = owner;
        let Err(error) = BattleSession::new(&s, 42) else {
            panic!("accepted owner {owner}")
        };
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn score_converts_only_crit_rate_overflow_into_crit_damage() {
    // 天赋 10 级，每分提供 0.4% 暴击率。61 分中先补满缺口，余量按两倍增加暴伤。
    for rate in [0.99, 1.] {
        let mut s = scene(elation_build("wolf", 150602), 1.);
        s.allies[0].stats.crit_rate = rate;
        let mut hit = damage(100., Target::AllEnemies);
        if let Effect::Damage { can_crit, .. } = &mut hit {
            *can_crit = true;
        }
        s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Skill)
            .unwrap()
            .effects = vec![hit];
        let r = play(&s, &[(0, Skill, None)]);
        close(score(&r), 61.);
        close(
            super::enemy_loss(&r, 0),
            150. * (2. + 2. * (0.244 - (1. - rate))),
        );
    }
}

#[test]
fn score_gate_and_modifier_requirement_both_apply_to_the_ultimate() {
    use battle_core::{decision::DecisionPoint, engine::BattleSession};
    for (initial, locked, ready) in [(58., false, false), (59., false, true), (59., true, false)] {
        let mut s = scene(elation_build("wolf", 1506), 1.);
        s.mechanics
            .dynamic_values
            .get_mut("wolf")
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        if locked {
            let _ = damage_mark(&mut s, "permission", 0.);
            s.mechanics.action_modifier_requirements.insert(
                "wolf".into(),
                [(
                    "silver_wolf_999/ultimate".into(),
                    ("permission".into(), true),
                )]
                .into(),
            );
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut session);
        let ultimate = d
            .legal
            .iter()
            .any(|op| s.allies[0].actions[op.action].kind == Ultimate);
        assert_eq!(ultimate, ready, "initial {initial}, locked {locked}");
        assert_eq!(d.point == DecisionPoint::Insert, ready);
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
            if ready { 3. } else { 0. },
        );
    }
}

#[test]
fn enhanced_performance_uses_form_at_cast_and_last_basic_restores_normal_options() {
    use battle_core::engine::BattleSession;
    let mut s = scene(elation_build("wolf", 1506), 200.);
    let vars = s.mechanics.dynamic_values.get_mut("wolf").unwrap();
    vars.insert("silver_wolf_999/remain".into(), 1.);
    vars.insert("silver_wolf_999/score".into(), 120.);
    // 时刻先出手。强化欢愉技造成伤害，本体欢愉技只增加隐藏分。
    let opening = simulate(&s, 42).unwrap();
    assert!(super::enemy_loss(&opening, 0) + super::enemy_loss(&opening, 1) > 0.);
    s.mechanics.aha_moment.as_mut().unwrap().speed = 1.;
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    assert_eq!(d.legal.len(), 1);
    let op = d.legal[0].clone();
    assert_eq!(
        s.allies[0].actions[op.action].id,
        "silver_wolf_999/enhanced_basic"
    );
    session.submit(d.id, Some(op)).unwrap();
    let next = super::next_decision(&mut session);
    let ids: Vec<_> = next
        .legal
        .iter()
        .map(|op| s.allies[0].actions[op.action].id.as_str())
        .collect();
    assert_eq!(ids, ["silver_wolf_999/skill", "silver_wolf_999/basic"]);
}

#[test]
fn moment_after_the_last_enhanced_basic_uses_the_restored_skill() {
    let mut s = scene(elation_build("wolf", 1506), 75.);
    let vars = s.mechanics.dynamic_values.get_mut("wolf").unwrap();
    vars.insert("silver_wolf_999/remain".into(), 1.);
    vars.insert("silver_wolf_999/score".into(), 120.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, "wolf").dynamic_values["silver_wolf_999/remain"],
        0.,
    );
    close(score(&r), 16.);
}
#[test]
fn moment_checks_the_modifier_required_by_the_actual_skill() {
    for (required, can_attack) in [(true, false), (false, true)] {
        let mut s = scene(elation_build("wolf", 1506), 200.);
        s.mechanics
            .dynamic_values
            .get_mut("wolf")
            .unwrap()
            .insert("silver_wolf_999/remain".into(), 1.);
        let _ = damage_mark(&mut s, "permission", 0.);
        s.mechanics.action_modifier_requirements.insert(
            "wolf".into(),
            [(
                "silver_wolf_999/enhanced_elation".into(),
                ("permission".into(), required),
            )]
            .into(),
        );
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            super::enemy_loss(&r, 0) + super::enemy_loss(&r, 1) > 0.,
            can_attack
        );
    }
}

#[test]
fn a_valid_participant_cannot_take_over_another_units_score_rules() {
    use battle_core::engine::BattleSession;
    for id in [1506, 150602] {
        let mut s = elation_scene(
            vec![(unit("wolf", 100.), Front), (unit("peer", 90.), Front)],
            1,
            id == 1506,
        );
        s.install_lineup_with_fixed_allies(&[elation_build("wolf", id)], elation_team(120.))
            .unwrap();
        BattleSession::new(&s, 42).unwrap();
        s.mechanics.silver_wolf_999.as_mut().unwrap().0 = 1;
        assert!(
            BattleSession::new(&s, 42).is_err(),
            "accepted peer as the score owner for {id}"
        );
        // 同名分数和技能并不授予队友银狼的参演资格。
        let mut lookalike = s.clone();
        let skill = lookalike.allies[0]
            .actions
            .iter()
            .find(|a| a.kind == ActionKind::Elation)
            .unwrap()
            .clone();
        lookalike.allies[1].actions.push(skill);
        lookalike
            .mechanics
            .dynamic_values
            .entry("peer".into())
            .or_default()
            .insert("silver_wolf_999/score".into(), 100.);
        assert!(
            matches!(BattleSession::new(&lookalike, 42), Err(e) if e.contains("invalid dynamic value rule owner"))
        );
        s.mechanics.silver_wolf_999.as_mut().unwrap().0 = 0;
        BattleSession::new(&s, 42).unwrap();
    }
}
