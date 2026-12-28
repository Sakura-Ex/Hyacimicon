use super::{elation_build, elation_scene, elation_team, play};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::Front;

fn scene(b: CharacterBuild, speed: f64) -> Scenario {
    scene_with_enemies(b, speed, 2)
}

fn scene_with_enemies(b: CharacterBuild, speed: f64, enemies: usize) -> Scenario {
    let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], enemies, b.id == 1506);
    s.install_lineup(&[b], elation_team(speed)).unwrap();
    s
}
fn score(owner: UnitId, r: &BattleResult) -> f64 {
    state(r, owner).dynamic_values[&"silver_wolf_999/score".into()]
}
#[test]
fn auto_compares_one_point_with_reserve_and_targets_the_weaker_enemy() {
    for id in [1506, 150602] {
        let mut s = elation_scene(
            vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
            2,
            id == 1506,
        );
        s.install_lineup_with_fixed_allies(&[elation_build(UnitId(0), id)], elation_team(1.))
            .unwrap();
        s.ally_skill_points.initial = 1;
        s.waves[0][1].initial_hp *= 0.25;
        assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], 10);
        if id == 150602 {
            // S2 开局自带 60 隐藏分，优先变身。
            let opening = simulate(&s, 42).unwrap();
            close(
                state(&opening, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
                3.,
            );
            assert_eq!(opening.ally_skill_points, 1);
            continue;
        }
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 0);
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        if id == 1506 {
            close(state(&r, UnitId(2)).hp, 100000.);
        }
        assert!(state(&r, UnitId(3)).hp < 25000.);
    }
}
#[test]
fn skill_gains_five_more_points_than_basic_and_hits_both() {
    let s = scene(elation_build(UnitId(0), 1506), 1.);
    let normal = play(&s, &[(0, Basic, Some(UnitId(2)))]);
    close(state(&normal, UnitId(1)).hp, 100000.);
    assert!(state(&normal, UnitId(2)).hp < 100000.);
    let skill = play(&s, &[(0, Skill, None)]);
    close(score(UnitId(0), &skill) - score(UnitId(0), &normal), 5.);
    assert_eq!(skill.ally_skill_points, 2);
    for id in [UnitId(1), UnitId(2)] {
        assert!(state(&skill, id).hp <= 99984.);
    }
}
#[test]
fn untransformed_performance_adds_score_without_attacking() {
    let r = simulate(&scene(elation_build(UnitId(0), 1506), 200.), 42).unwrap();
    close(score(UnitId(0), &r), 17.);
    close(state(&r, UnitId(1)).hp, 100000.);
    close(state(&r, UnitId(2)).hp, 100000.);
}
#[test]
fn transform_advances_immediately_then_three_enhanced_basics_clear_score() {
    let mut b = elation_build(UnitId(0), 1506);
    b.initial_energy = Some(0.);
    let mut s = scene(b, 1.);
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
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
    close(score(UnitId(0), &r), 0.);
    close(r.elapsed_av, 200.);
    for id in [UnitId(1), UnitId(2)] {
        assert!(state(&r, id).hp < 99900.);
    }
}

#[test]
fn war_score_and_caps_are_independent_of_energy() {
    let mut b = elation_build(UnitId(0), 150602);
    b.initial_energy = Some(0.);
    let mut s = scene(b, 1.);
    let r = play(&s, &[(0, Ultimate, None)]);
    close(score(UnitId(0), &r), 61.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
        3.,
    );
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("silver_wolf_999/score".into(), 299.);
    close(score(UnitId(0), &play(&s, &[(0, Ultimate, None)])), 300.);
}
#[test]
fn wave_change_during_resume_start_requeues_the_barrage() {
    let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], 3, false);
    s.install_lineup(&[elation_build(UnitId(0), 150602)], elation_team(1.))
        .unwrap();
    let mut foes = s.waves.remove(0);
    for foe in &mut foes[..2] {
        foe.initial_hp = 0.01;
    }
    s.waves = foes.into_iter().map(|foe| vec![foe]).collect();
    s.max_actions = 3;
    s.mechanics.triggers.push(Trigger::new(
        UnitId(0),
        BattleEvent::ExtraTurnStart,
        vec![Effect::Conditional {
            condition: Condition::AfterFirstWave,
            then_effects: vec![damage(1., Target::AllEnemies)],
            else_effects: vec![],
        }],
    ));
    let r = play(
        &s,
        &[(0, Ultimate, None), (0, Basic, None), (0, Basic, None)],
    );
    assert_eq!(r.waves_cleared, 2);
    close(r.elapsed_av, 0.);
    let values = &state(&r, UnitId(0)).dynamic_values;
    close(values[&"silver_wolf_999/hits".into()], 0.);
    close(values[&"silver_wolf_999/remain".into()], 2.);
    assert!(super::enemy_loss(&r, 2) > 99.);
}

#[test]
fn cross_wave_barrage_resumes_at_the_same_av_and_charges_once() {
    let mut s = scene(elation_build(UnitId(0), 150602), 1.);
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
    assert!(state(&r, UnitId(2)).hp < 99900.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
        2.,
    );
    close(
        state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/hits".into()],
        0.,
    );
}

#[test]
fn rejects_duplicate_wrong_tier_and_foreign_console_choices() {
    for (id, ids) in [
        (150602, vec![353301, 353301]),
        (150602, vec![353502]),
        (150602, vec![353301, 353404]),
        (1502, vec![353302]),
    ] {
        let mut b = elation_build(UnitId(0), id);
        b.silver_wolf_console = ids;
        let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], 1, false);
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
        let mut b = elation_build(UnitId(0), 150602);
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
        close(state(&r, UnitId(0)).speed, speed);
    }
}
#[test]
fn eidolon_two_extra_basic_is_free_only_in_currency_wars() {
    for (id, initial, remain) in [(1506, 119., 3.), (150602, 59., 4.)] {
        let mut b = elation_build(UnitId(0), id);
        b.eidolons = 2;
        let mut s = scene(b, 1.);
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        s.max_actions = 2;
        let r = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
        close(r.elapsed_av, 0.);
        close(
            state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
            remain,
        );
    }
}
#[test]
fn only_basic_borrows_the_star_specific_share_of_damage_bonus() {
    for (stars, share) in [(1, 0.6), (2, 0.7), (3, 0.8)] {
        let mut b = elation_build(UnitId(0), 150602);
        b.stars = stars;
        let mut s = scene(b, 1.);
        let hit = |s: &Scenario, kind, target| {
            100000. - state(&play(s, &[(0, kind, target)]), UnitId(1)).hp
        };
        let normal = hit(&s, Basic, Some(UnitId(1)));
        let skill = hit(&s, Skill, None);
        s.mechanics
            .aha_moment
            .as_mut()
            .unwrap()
            .bonuses
            .damage_bonus = 1.;
        close(hit(&s, Basic, Some(UnitId(1))), normal * (1. + share));
        close(hit(&s, Skill, None), skill);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_kill_on_bullet_twenty_five_keeps_the_first_box() {
    let mut s = scene(elation_build(UnitId(0), 150602), 1.);
    let mut single = scene_with_enemies(elation_build(UnitId(0), 150602), 1., 1);
    single.max_actions = 2;
    let control = play(&single, &[(0, Ultimate, None), (0, Basic, None)]);
    let hits = control
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.actor == EventId::Unit(UnitId(0)))
        .take(25)
        .map(|e| e.amount.unwrap())
        .collect::<Vec<_>>();
    assert_eq!(hits.len(), 25);
    s.max_actions = 2;
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = hits.iter().sum::<f64>() - 0.001;
    s.waves.push(vec![next]);
    let interrupted = play(&s, &[(0, Ultimate, None), (0, Basic, None)]);
    let vars = &state(&interrupted, UnitId(0)).dynamic_values;
    close(vars[&"silver_wolf_999/hits".into()], 75.);
    close(vars[&"silver_wolf_999/boxes".into()], 3.);
    close(vars[&"silver_wolf_999/resume".into()], 1.);
    s.max_actions = 3;
    let resumed = play(
        &s,
        &[(0, Ultimate, None), (0, Basic, None), (0, Basic, None)],
    );
    let first = resumed
        .events
        .iter()
        .find(|e| e.kind == "damage" && e.target == Some(UnitId(2).into()))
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
        let mut s = scene(elation_build(UnitId(0), 150602), 1.);
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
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
        close(score(UnitId(0), &r), 180.);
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
        vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
        1,
        false,
    );
    let mut b = elation_build(UnitId(0), 150602);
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
    close(state(&r, UnitId(1)).dynamic_values[&key.into()], 999.);
    close(score(UnitId(0), &r), 120.);
    // 首次跨 120/240 两档，再次封顶不叠加。跌回 119 后重新跨过 120。
    close(state(&r, UnitId(0)).dynamic_values[&remain.into()], 6.);
}

#[test]
fn score_rules_reject_unknown_and_absent_owners_before_battle() {
    use battle_core::engine::BattleSession;
    for (owner, reason) in [
        (UnitId(3), "invalid performer owner"),
        (UnitId(1), "not a participant"),
    ] {
        let mut s = elation_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 1.), BattleRow::Back),
            ],
            1,
            false,
        );
        s.install_lineup(
            &[
                elation_build(UnitId(0), 150602),
                CharacterBuild::new(UnitId(1), 121802),
            ],
            elation_team(1.),
        )
        .unwrap();
        s.mechanics.characters.silver_wolf_999.as_mut().unwrap().0 = owner;
        let Err(error) = BattleSession::new(&s, 42) else {
            panic!("accepted owner {owner:?}")
        };
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn score_converts_only_crit_rate_overflow_into_crit_damage() {
    // 天赋 10 级，每分提供 0.4% 暴击率。61 分中先补满缺口，余量按两倍增加暴伤。
    for rate in [0.99, 1.] {
        let mut s = scene(elation_build(UnitId(0), 150602), 1.);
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
        close(score(UnitId(0), &r), 61.);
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
        let mut s = scene(elation_build(UnitId(0), 1506), 1.);
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        if locked {
            let _ = damage_mark(&mut s, "permission", 0.);
            s.mechanics.action_modifier_requirements.insert(
                UnitId(0),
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
            state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
            if ready { 3. } else { 0. },
        );
    }
}

#[test]
fn enhanced_performance_uses_form_at_cast_and_last_basic_restores_normal_options() {
    use battle_core::engine::BattleSession;
    let mut s = scene(elation_build(UnitId(0), 1506), 200.);
    let vars = s.mechanics.dynamic_values.get_mut(&UnitId(0)).unwrap();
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
    let mut s = scene(elation_build(UnitId(0), 1506), 75.);
    let vars = s.mechanics.dynamic_values.get_mut(&UnitId(0)).unwrap();
    vars.insert("silver_wolf_999/remain".into(), 1.);
    vars.insert("silver_wolf_999/score".into(), 120.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
        0.,
    );
    close(score(UnitId(0), &r), 16.);
}
#[test]
fn moment_checks_the_modifier_required_by_the_actual_skill() {
    for (required, can_attack) in [(true, false), (false, true)] {
        let mut s = scene(elation_build(UnitId(0), 1506), 200.);
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert("silver_wolf_999/remain".into(), 1.);
        let _ = damage_mark(&mut s, "permission", 0.);
        s.mechanics.action_modifier_requirements.insert(
            UnitId(0),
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
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 90.), Front),
            ],
            1,
            id == 1506,
        );
        s.install_lineup_with_fixed_allies(&[elation_build(UnitId(0), id)], elation_team(120.))
            .unwrap();
        BattleSession::new(&s, 42).unwrap();
        s.mechanics.characters.silver_wolf_999.as_mut().unwrap().0 = UnitId(1);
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
            .entry(UnitId(1))
            .or_default()
            .insert("silver_wolf_999/score".into(), 100.);
        assert!(
            matches!(BattleSession::new(&lookalike, 42), Err(e) if e.contains("invalid dynamic value rule owner"))
        );
        s.mechanics.characters.silver_wolf_999.as_mut().unwrap().0 = UnitId(0);
        BattleSession::new(&s, 42).unwrap();
    }
}

fn set_counter(s: &mut Scenario, owner: UnitId, name: &str, value: f64) {
    s.mechanics
        .dynamic_values
        .get_mut(&owner)
        .unwrap()
        .insert(format!("silver_wolf_999/{name}").into(), value);
}

#[test]
fn an_extra_barrage_resumes_across_two_waves_with_its_original_cost() {
    for (id, initial, remaining) in [(1506, 119., 3.), (150602, 59., 4.)] {
        let mut b = elation_build(UnitId(0), id);
        b.eidolons = 2;
        let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], 3, id == 1506);
        s.install_lineup(&[b], elation_team(1.)).unwrap();
        set_counter(&mut s, UnitId(0), "score", initial);
        let mut foes = s.waves.remove(0);
        for foe in &mut foes[..2] {
            foe.initial_hp = 0.01;
        }
        s.waves = foes.into_iter().map(|foe| vec![foe]).collect();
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
        close(r.elapsed_av, 0.);
        assert_eq!(r.waves_cleared, 2);
        let values = &state(&r, UnitId(0)).dynamic_values;
        close(values[&"silver_wolf_999/remain".into()], remaining);
        for key in ["hits", "boxes", "resume"] {
            close(values[&format!("silver_wolf_999/{key}").into()], 0.);
        }
        assert!(super::enemy_loss(&r, 2) > 0.);
    }
}

#[test]
fn reward_and_resumed_barrage_use_distinct_priorities_in_the_same_window() {
    use battle_core::{decision::DecisionPoint, engine::BattleSession};
    let mut b = elation_build(UnitId(0), 1506);
    b.eidolons = 2;
    let mut probe = unit(UnitId(1), 1.);
    probe.actions = vec![action(
        "assist",
        vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    )];
    let mut s = elation_scene(
        vec![(unit(UnitId(0), 100.), Front), (probe, Front)],
        2,
        true,
    );
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    set_counter(&mut s, UnitId(0), "score", 119.);
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = 0.01;
    s.waves.push(vec![next]);
    s.max_actions = 6;
    // 探针也不可打断，让两者在同一个执行窗口内比较。变身和首轮弹幕收尾各排一次。
    s.mechanics.uninterruptible_extra_turns.insert(UnitId(1));
    s.mechanics.set_insert_action_priority(
        UnitId(1),
        RequestKind::ExtraTurn,
        "assist",
        InsertActionPriority::Assist,
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        uses: 2,
        ..Trigger::new(
            UnitId(1),
            BattleEvent::ActionEnd,
            vec![Effect::Request {
                kind: RequestKind::ExtraTurn,
                action: Some("assist".into()),
                target: Target::SelfUnit,
            }],
        )
    });
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let mut d = super::next_decision(&mut battle);
    for (kind, energy) in [(Ultimate, 0.), (Basic, 2.)] {
        let op = d
            .legal
            .iter()
            .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == kind)
            .unwrap()
            .clone();
        battle.submit(d.id, Some(op)).unwrap();
        d = super::next_decision(&mut battle);
        assert_eq!(d.point, DecisionPoint::ExtraTurn);
        close(super::observed(&d, UnitId(1)).energy, energy);
    }
    close(
        super::observed(&d, UnitId(0)).dynamic_values[&"silver_wolf_999/hits".into()],
        99.,
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn killing_with_the_last_bullet_leaves_only_the_final_hit() {
    let mut s = scene(elation_build(UnitId(0), 150602), 1.);
    let mut single = scene_with_enemies(elation_build(UnitId(0), 150602), 1., 1);
    single.max_actions = 2;
    let steps = [(0, Ultimate, None), (0, Basic, None), (0, Basic, None)];
    let control = play(&single, &steps[..2]);
    let damage: Vec<_> = control
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.actor == EventId::Unit(UnitId(0)))
        .map(|e| e.amount.unwrap())
        .collect();
    assert!(damage.len() >= 104);
    let (&last, shots) = damage.split_last().unwrap();
    s.max_actions = 2;
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = shots.iter().sum::<f64>() - 0.001;
    s.waves.push(vec![next]);
    let r = play(&s, &steps[..2]);
    let values = &state(&r, UnitId(0)).dynamic_values;
    close(values[&"silver_wolf_999/hits".into()], 0.);
    close(values[&"silver_wolf_999/boxes".into()], 0.);
    close(values[&"silver_wolf_999/remain".into()], 3.);
    // 新一波已入场。即使动作额度用完，续射也已从等待目标转为排队。
    close(values[&"silver_wolf_999/resume".into()], 1.);
    s.max_actions = 3;
    let r = play(&s, &steps);
    close(super::enemy_loss(&r, 1), last);
    close(
        state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
        2.,
    );
    close(
        state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/resume".into()],
        0.,
    );
}

#[test]
fn sixth_eidolon_adjusts_positive_zero_and_negative_enemy_resistance() {
    use battle_core::elements::Element;
    for (rank, ratios) in [(5, [0.6, 1., 1.3]), (6, [1., 1.2, 1.3])] {
        let mut b = elation_build(UnitId(0), 1506);
        b.eidolons = rank;
        let mut s = scene(b, 1.);
        let mut hits = Vec::new();
        for resistance in [0.4, 0., -0.3] {
            s.mechanics
                .element_profiles
                .get_mut(&UnitId(1))
                .unwrap()
                .resistance
                .insert(Element::Imaginary, resistance);
            hits.push(super::enemy_loss(
                &play(&s, &[(0, Basic, Some(UnitId(1)))]),
                0,
            ));
        }
        assert!(hits[0] > 0.);
        for (hit, ratio) in hits.iter().zip(ratios) {
            close(*hit, hits[0] / ratios[0] * ratio);
        }
    }
}

#[test]
fn only_the_transformed_owner_grants_first_eidolon_vulnerability_to_teammates() {
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 200.), Front),
            (unit(UnitId(1), 100.), Front),
        ],
        1,
        true,
    );
    let mut b = elation_build(UnitId(1), 1506);
    b.eidolons = 1;
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    s.allies[0].actions[0].effects = vec![damage(100., Target::AllEnemies)];
    let kind = s.allies[0].actions[0].kind;
    s.mechanics
        .dynamic_values
        .entry(UnitId(0))
        .or_default()
        .insert("silver_wolf_999/remain".into(), 2.);
    let hit = |s: &Scenario| super::enemy_loss(&play(s, &[(0, kind, None)]), 0);
    let normal = hit(&s);
    assert!(normal > 0.);
    set_counter(&mut s, UnitId(1), "remain", 1.);
    close(hit(&s), normal * 1.2);
}

#[test]
fn only_a_successful_control_activates_the_firewall() {
    for transformed in [false, true] {
        let mut s = scene(elation_build(UnitId(0), 1506), 1.);
        if transformed {
            set_counter(&mut s, UnitId(0), "remain", 1.);
        }
        let locks = ["first", "second"]
            .map(|id| restrict_turn(&mut s, id, Permission::Action, Target::AllEnemies, None));
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("lock", locks.to_vec())];
        let r = simulate(&s, 42).unwrap();
        let wolf = state(&r, UnitId(0));
        let has = |id: &str| wolf.modifiers.iter().any(|m| m.id == id);
        assert_eq!(has("cw/status/first"), !transformed);
        assert!(!has("cw/status/second"));
        assert_eq!(has("silver_wolf_999/firewall"), !transformed);
        close(
            wolf.dynamic_values[&"silver_wolf_999/firewall_ready".into()],
            if transformed { 1. } else { 0. },
        );
    }
}

#[test]
fn punchlines_from_a_teammate_cross_score_thresholds_through_the_normal_write_path() {
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 200.), Front),
            (unit(UnitId(1), 100.), Front),
        ],
        1,
        true,
    );
    let mut b = elation_build(UnitId(1), 1506);
    b.eidolons = 2;
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    set_counter(&mut s, UnitId(1), "score", 118.);
    set_counter(&mut s, UnitId(1), "remain", 1.);
    s.allies[0].actions = vec![action(
        "cheer",
        vec![
            Effect::GainPunchlines { amount: 1. },
            Effect::GainPunchlines { amount: 200. },
        ],
    )];
    let r = play(&s, &[(0, s.allies[0].actions[0].kind, None)]);
    close(score(UnitId(1), &r), 300.);
    close(
        state(&r, UnitId(1)).dynamic_values[&"silver_wolf_999/remain".into()],
        3.,
    );
}

#[test]
fn a_mixed_moment_reads_each_performers_own_state_in_either_registration_order() {
    let run = |reverse: bool| {
        let mut s = elation_scene(
            vec![
                (unit(UnitId(0), 140.), Front),
                (unit(UnitId(1), 165.), Front),
                (unit(UnitId(2), 155.), Front),
            ],
            2,
            false,
        );
        let mut b = elation_build(UnitId(1), 150602);
        b.eidolons = 4;
        b.traces.b2 = true;
        let mut builds = [
            elation_build(UnitId(2), 150202),
            b,
            elation_build(UnitId(0), 151302),
        ];
        if reverse {
            builds.reverse();
        }
        s.install_lineup(&builds, elation_team(220.)).unwrap();
        set_counter(&mut s, UnitId(1), "remain", 2.);
        s.max_actions = 4;
        simulate(&s, 42).unwrap()
    };
    let a = run(false);
    let b = run(true);
    assert!(score(UnitId(1), &a) > 61.);
    for id in [UnitId(1), UnitId(0), UnitId(2), UnitId(3), UnitId(4)] {
        let (left, right) = (state(&a, id), state(&b, id));
        assert_eq!(left.dynamic_values, right.dynamic_values);
        close(left.hp, right.hp);
        close(left.energy, right.energy);
        if id != UnitId(1) {
            assert!(!left
                .dynamic_values
                .contains_key(&"silver_wolf_999/score".into()));
        }
    }
    close(a.elapsed_av, b.elapsed_av);
    assert_eq!(a.ally_skill_points, b.ally_skill_points);
}

#[test]
fn spending_before_or_after_the_first_moment_can_open_a_box_only_in_form() {
    for (transformed, moment) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut s = elation_scene(
            vec![
                (unit(UnitId(0), 160.), Front),
                (unit(UnitId(1), 100.), Front),
            ],
            1,
            true,
        );
        let b = elation_build(UnitId(1), 1506);
        s.install_lineup_with_fixed_allies(&[b], elation_team(if moment { 200. } else { 1. }))
            .unwrap();
        if transformed {
            set_counter(&mut s, UnitId(1), "remain", 1.);
        }
        let mut skill = action("paid", vec![damage(1., Target::AllEnemies)]);
        skill.kind = Skill;
        skill.sp_cost = 1;
        s.allies[0].actions = vec![skill];
        s.max_actions = if moment { 2 } else { 1 };
        // 开场已有好活当赏，首次阿哈时刻之前就可触发。
        let r = play(&s, &[(0, Skill, None)]);
        close(
            state(&r, UnitId(1)).dynamic_values[&"silver_wolf_999/chance".into()],
            if transformed { 0.2 } else { 1. },
        );
    }
}

#[test]
fn losing_the_source_removes_vulnerability_before_a_teammates_next_attack() {
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 100.), Front),
            (unit(UnitId(1), 150.), Front),
        ],
        1,
        true,
    );
    let mut b = elation_build(UnitId(0), 1506);
    b.eidolons = 6;
    s.install_lineup_with_fixed_allies(&[b], elation_team(1.))
        .unwrap();
    set_counter(&mut s, UnitId(0), "remain", 1.);
    s.allies[1].actions = vec![action("shot", vec![damage(100., Target::AllEnemies)])];
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 2;
    let shoot = |s: &Scenario| play(s, &[(1, s.allies[1].actions[0].kind, None)]);
    let alive = shoot(&s);
    s.allies[0].initial_hp = 1.;
    let dead = shoot(&s);
    assert!(!state(&dead, UnitId(0)).alive);
    close(
        super::enemy_loss(&alive, 0),
        super::enemy_loss(&dead, 0) * 1.2,
    );
}

#[test]
fn incomplete_owner_counters_are_rejected_before_the_first_action() {
    use battle_core::engine::BattleSession;
    let s = scene(elation_build(UnitId(0), 150602), 1.);
    for name in [
        "score",
        "remain",
        "hits",
        "boxes",
        "resume",
        "chance",
        "firewall_ready",
    ] {
        let mut incomplete = s.clone();
        let key = format!("silver_wolf_999/{name}");
        assert!(incomplete
            .mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .remove(&key.as_str().into())
            .is_some());
        let Err(reason) = BattleSession::new(&incomplete, 42) else {
            panic!("accepted missing {key}");
        };
        assert!(
            reason.contains(&battle_core::variables::ValueKey::from(key.as_str()).to_string())
                || (name == "score" && reason.contains("dynamic ultimate threshold")),
            "{key}: {reason}"
        );
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn saved_attack_tags_still_load_and_execute_the_same_barrage() {
    let mut b = elation_build(UnitId(0), 150602);
    b.technique = true;
    let mut s = scene(b, 1.);
    s.max_actions = 3;
    let json = serde_json::to_string(&s).unwrap();
    for tag in ["wolf_box", "wolf_barrage"] {
        assert!(json.contains(&format!(r#""type":"{tag}""#)));
    }
    let restored: Scenario = serde_json::from_str(&json).unwrap();
    let steps = [(0, Ultimate, None), (0, Basic, None)];
    let expected = play(&s, &steps);
    let actual = play(&restored, &steps);
    assert_eq!(
        serde_json::to_value(&expected).unwrap(),
        serde_json::to_value(&actual).unwrap()
    );
    close(
        state(&actual, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
        2.,
    );
}

#[test]
fn fork_at_the_resumed_barrage_keeps_original_cost_and_random_position() {
    use battle_core::{decision::DecisionPoint, engine::BattleSession};
    let mut s = scene(elation_build(UnitId(0), 150602), 1.);
    let next = s.waves[0].pop().unwrap();
    s.waves[0][0].initial_hp = 0.01;
    s.waves.push(vec![next]);
    s.max_actions = 3;
    let prefix = [(0, Ultimate, None), (0, Basic, None), (0, Basic, None)];
    let expected = play(&s, &prefix);
    #[cfg(feature = "diagnostics")]
    let mut root = BattleSession::with_trace(&s, 42, true).unwrap();
    #[cfg(not(feature = "diagnostics"))]
    let mut root = BattleSession::new(&s, 42).unwrap();
    for kind in [Ultimate, Basic] {
        let d = super::next_decision(&mut root);
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].kind == kind)
            .unwrap();
        root.submit(d.id, Some(op.clone())).unwrap();
    }
    let resumed = super::next_decision(&mut root);
    assert_eq!(resumed.point, DecisionPoint::ExtraTurn);
    let wolf = super::observed(&resumed, UnitId(0));
    close(wolf.dynamic_values[&"silver_wolf_999/hits".into()], 99.);
    close(wolf.dynamic_values[&"silver_wolf_999/remain".into()], 3.);
    let child = root.fork().unwrap();
    for session in [child, root] {
        let r = super::play_steps(&s, session, &prefix[2..]);
        close(r.elapsed_av, 0.);
        assert_eq!(r.waves_cleared, 1);
        close(
            state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
            2.,
        );
        close(state(&r, UnitId(2)).hp, state(&expected, UnitId(2)).hp);
        assert_eq!(
            state(&r, UnitId(0)).dynamic_values,
            state(&expected, UnitId(0)).dynamic_values
        );
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            serde_json::to_value(&r).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
    }
}

#[test]
fn mixed_score_writes_share_one_balance_and_only_reward_new_crossings() {
    use battle_core::expression::Expression as E;
    let mut b = elation_build(UnitId(0), 150602);
    b.eidolons = 2;
    let mut s = scene(b, 1.);
    let key = "silver_wolf_999/score";
    let remain = "silver_wolf_999/remain";
    let target = Target::SelfUnit;
    let add = |value| Effect::UltimateResource {
        target,
        amount: E::Constant { value },
    };
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap()
        .effects = vec![
        set_var(remain, 3., target),
        set_var(key, 119., target),
        add(1.),
        Effect::SetDynamicValue {
            key: "snapshot".into(),
            target,
            value: E::TargetUltimateResource { target },
        },
        add(999.),
        add(999.),
        Effect::ActivateUltimate { target },
    ];
    let r = play(&s, &[(0, Skill, None)]);
    let wolf = state(&r, UnitId(0));
    close(wolf.dynamic_values[&"snapshot".into()], 120.);
    close(score(UnitId(0), &r), 300.);
    close(wolf.ultimate_resource.unwrap(), score(UnitId(0), &r));
    close(wolf.dynamic_values[&remain.into()], 5.);
}

#[test]
fn score_binding_rejects_missing_keys_duplicate_initial_values_and_invalid_caps() {
    for case in 0..6 {
        let mut s = scene(elation_build(UnitId(0), 1506), 1.);
        let rule = s.mechanics.resources.get_mut(&UnitId(0)).unwrap();
        match case {
            0 => rule.dynamic_key = Some("absent".into()),
            1 => rule.initial = 1.,
            2 => rule.promoted_maximum = Some(299.),
            3 => rule.threshold = f64::NAN,
            4 => rule.dynamic_key = None,
            _ => rule.cost = Some(60.),
        }
        assert!(
            battle_core::engine::BattleSession::new(&s, 42).is_err(),
            "case {case}"
        );
    }
}

#[test]
fn barrage_resume_requires_a_valid_phase_and_whole_counts() {
    for (hits, boxes, phase) in [
        (75.5, 3., 1.),
        (75., 2.5, 1.),
        (-1., 0., 1.),
        (75., -1., 1.),
        (75., 3., 1.5),
        (75., 3., 5.),
        (74., 3., 1.),
        (99., 0., 1.),
        (76., 2., 1.),
        (74., 1., 1.),
        (51., 0., 2.),
        (26., 0., 3.),
        (101., 3., 2.),
    ] {
        let mut s = scene(elation_build(UnitId(0), 1506), 1.);
        for (name, value) in [
            ("remain", 2.),
            ("hits", hits),
            ("boxes", boxes),
            ("resume", phase),
        ] {
            set_counter(&mut s, UnitId(0), name, value);
        }
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("invalid remaining Silver Wolf barrage"),
            "hits={hits} boxes={boxes} phase={phase}: {error}"
        );
    }
}

#[test]
fn repeated_war_transform_does_not_write_back_to_the_setup_balance() {
    for (initial, expected) in [(59., 120.), (238., 299.), (239., 300.), (240., 300.)] {
        let mut s = scene(elation_build(UnitId(0), 150602), 1.);
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert("silver_wolf_999/score".into(), initial);
        for _ in 0..2 {
            let r = play(&s, &[(0, Ultimate, None)]);
            close(score(UnitId(0), &r), expected);
        }
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn mid_barrage_clear_keeps_the_pending_box_and_random_sequence() {
    let steps = [(0, Ultimate, None), (0, Basic, None), (0, Basic, None)];
    let mut single = scene_with_enemies(elation_build(UnitId(0), 150602), 1., 1);
    single.max_actions = 2;
    let control = play(&single, &steps[..2]);
    let damage: Vec<_> = control
        .events
        .iter()
        .filter(|e| e.kind == "damage" && e.actor == EventId::Unit(UnitId(0)))
        .map(|e| e.amount.unwrap())
        .collect();
    // 固定面板下盲盒及其真伤远高于普通子弹，按实际子弹位置切波。
    let shots: Vec<_> = damage
        .iter()
        .enumerate()
        .filter(|(_, v)| **v < damage[0] * 5.)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(shots.len(), 100);
    for n in [50usize, 75] {
        let cut = shots[n - 1] + 1;
        let mut s = scene(elation_build(UnitId(0), 150602), 1.);
        let next = s.waves[0].pop().unwrap();
        s.waves[0][0].initial_hp = damage[..cut].iter().sum::<f64>() - 0.001;
        s.waves.push(vec![next]);
        s.max_actions = 2;
        let r = play(&s, &steps[..2]);
        let vars = &state(&r, UnitId(0)).dynamic_values;
        close(vars[&"silver_wolf_999/hits".into()], (100 - n) as f64);
        close(vars[&"silver_wolf_999/boxes".into()], (4 - n / 25) as f64);
        s.max_actions = 3;
        let r = play(&s, &steps);
        let resumed: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "damage" && e.target == Some(UnitId(2).into()))
            .map(|e| e.amount.unwrap())
            .collect();
        assert_eq!(resumed, damage[cut..]);
        close(
            state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
            2.,
        );
    }
}

#[test]
fn barrage_allows_a_wave_change_on_either_side_of_a_box() {
    for (hits, boxes) in [
        (75., 3.),
        (75., 2.),
        (50., 2.),
        (50., 1.),
        (25., 1.),
        (25., 0.),
        (0., 0.),
    ] {
        let mut s = scene(elation_build(UnitId(0), 1506), 1.);
        for (name, value) in [
            ("remain", 2.),
            ("hits", hits),
            ("boxes", boxes),
            ("resume", 1.),
        ] {
            set_counter(&mut s, UnitId(0), name, value);
        }
        simulate(&s, 42).unwrap();
    }
}
