//! 4.8 S2 帕姆王。攻击 10，零防零抗，禁用暴击及幸运一击。
use super::target_loss as lost;
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::*,
};
use BattleRow::{Back, Front};
fn raw(n: usize) -> Scenario {
    let mut s = super::quantum_scene(
        vec![(unit("king", 100.), Back), (unit("friend", 1.), Front)],
        n,
    );
    s.ally_skill_points.initial = 2;
    s
}
fn party(n: usize, stars: u8, energy: Option<f64>) -> Scenario {
    let mut s = raw(n);
    let mut b = CharacterBuild::new("king", 604202);
    b.stars = stars;
    b.initial_energy = energy;
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn record(r: &BattleResult) -> f64 {
    state(r, "king").dynamic_values[&"pam.record_damage".into()]
}
fn count_hits(s: &mut Scenario) {
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::Hit,
        owner: "friend".into(),
        subject: Some("king".into()),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    });
}
#[test]
fn only_the_s2_backline_form_exists_and_invalid_rows_roll_back() {
    assert!(character_registration(6042).is_none());
    let reg = character_registration(604202).unwrap();
    assert_eq!(reg.form, CharacterForm::Back);
    assert_eq!(reg.element, Element::Quantum);
    assert_eq!(reg.base_id, 6042);
    let mut s = raw(1);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: Front,
            slot: 1,
        },
    ];
    let before = format!("{s:?}");
    assert!(s
        .install_lineup_with_fixed_allies(
            &[CharacterBuild::new("king", 604202)],
            TeamBuild::default()
        )
        .is_err());
    assert_eq!(format!("{s:?}"), before);
}
#[test]
fn skill_uses_six_hits_per_enemy_then_applies_vulnerability() {
    for (stars, power, speed, hit, rate) in [
        (1, 200., 160., 200., 0.3),
        (2, 320., 200., 400., 0.4),
        (3, 2000., 240., 20000., 1.),
    ] {
        let mut s = party(2, stars, None);
        close(s.mechanics.currency_wars[0].back.base, power);
        close(s.allies[0].max_energy, 120.);
        close(s.allies[0].initial_energy, 60.);
        assert!(s.mechanics.automatic_allies.contains("king"));
        count_hits(&mut s);
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 10000. / speed);
        close(state(&r, "friend").energy, 12.);
        close(state(&r, "king").energy, 120.);
        for id in ["f0", "f1"] {
            close(lost(&r, id), hit);
        }
        close(record(&r), 2. * hit * rate);
        assert_eq!(r.ally_skill_points, 2);
    }
}
#[test]
fn full_energy_auto_ultimate_records_its_eleven_hits_then_resets() {
    for (stars, direct, rate) in [(1, 400., 0.3), (2, 800., 0.4), (3, 40000., 1.)] {
        let mut s = party(2, stars, Some(120.));
        count_hits(&mut s);
        let mut session = BattleSession::new(&s, 42).unwrap();
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            assert!(d.legal.is_empty());
            let id = d.id;
            session.submit(id, None).unwrap();
        }
        let r = session.into_result().unwrap();
        close(r.elapsed_av, 0.);
        close(state(&r, "friend").energy, 24.);
        close(state(&r, "king").energy, 0.);
        close(record(&r), 0.);
        for id in ["f0", "f1"] {
            close(lost(&r, id), direct * (1. + rate));
        }
    }
}
#[test]
fn vulnerability_amplifies_the_next_attack_but_never_the_true_damage() {
    let mut s = party(2, 1, None);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    // 每人先受200，后受400×1.3，再均分全队累计的432点真伤。
    for id in ["f0", "f1"] {
        close(lost(&r, id), 936.);
    }
    close(record(&r), 0.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn damage_record_excludes_friendly_fire_enemy_damage_true_damage_and_overkill() {
    let mut s = party(2, 1, Some(0.));
    s.waves[0][0].initial_hp = 15.;
    s.waves[0][1].stats.speed = 350.;
    s.waves[0][1].actions = vec![action("enemy", vec![damage(16., Target::AllEnemies)])];
    s.allies[1].stats.speed = 300.;
    s.allies[1].actions = vec![action(
        "mixed",
        vec![
            damage(11., Target::SelfUnit),
            damage(50., Target::AllEnemies),
            Effect::TrueDamage {
                amount: Expression::Constant { value: 90. },
                target: Target::AllEnemies,
            },
        ],
    )];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "friend").hp, 973.);
    close(lost(&r, "f1"), 140.);
    close(record(&r), 0.3 * (15. + 50.));
}
#[test]
fn shield_absorption_counts_but_excess_beyond_remaining_hp_does_not() {
    let mut s = party(2, 1, Some(0.));
    let enemy = &mut s.waves[0][0];
    enemy.stats.speed = 350.;
    enemy.initial_hp = 5.;
    enemy.actions = vec![action(
        "ward",
        vec![Effect::Shield {
            scale: Scale::MaxHp,
            ratio: 0.,
            flat: 25.,
            max_total: 25.,
            duration_turns: 2,
            target: Target::SelfUnit,
        }],
    )];
    s.allies[1].stats.speed = 300.;
    s.allies[1].actions = vec![action("hit", vec![damage(60., Target::EnemyLowestHp)])];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(record(&r), 9.);
}
#[test]
fn allied_summon_axis_contributes_its_actual_damage() {
    let mut s = party(1, 1, None);
    let mut strike = action("assist", vec![damage(50., Target::AllEnemies)]);
    strike.kind = ActionKind::FollowUp;
    s.mechanics.controlled_summons.insert("drone".into(), true);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "drone".into(),
        owner: "friend".into(),
        speed: 350.,
        action: strike,
    });
    let r = simulate(&s, 42).unwrap();
    close(lost(&r, "f0"), 50.);
    close(record(&r), 15.);
}
#[test]
fn ultimate_recounts_survivors_after_the_quantum_hits() {
    let mut s = party(2, 1, Some(120.));
    s.waves[0][0].initial_hp = 10.;
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "f0").alive);
    close(lost(&r, "f1"), 400. + 0.3 * (400. + 10.));
    close(record(&r), 0.);
}
#[test]
fn lethal_quantum_damage_never_spills_into_the_next_wave() {
    let mut s = party(2, 1, Some(120.));
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 1.;
    let r = simulate(&s, 42).unwrap();
    close(record(&r), 0.);
    close(lost(&r, "f1"), 0.);
    close(state(&r, "king").dynamic_values[&"pam.targets".into()], 0.);
    close(
        state(&r, "king").dynamic_values[&"pam.record_damage_snapshot".into()],
        0.,
    );
}
#[cfg(feature = "diagnostics")]
#[test]
fn saved_party_replays_the_record_and_automatic_ultimate() {
    let mut s = party(3, 2, None);
    s.max_actions = 5;
    let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let a = simulate(&s, 42).unwrap();
    let b = simulate(&restored, 42).unwrap();
    assert_eq!(a.actions, 5);
    assert_eq!(
        serde_json::to_value(a).unwrap(),
        serde_json::to_value(b).unwrap()
    );
}
#[test]
fn weakness_break_reduces_toughness_only_against_quantum_weakness() {
    for (energy, loss) in [(0., 20.), (120., 30.)] {
        let mut s = raw(2);
        let mut b = CharacterBuild::new("king", 604202);
        b.initial_energy = Some(energy);
        b.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        for u in &mut s.waves[0] {
            u.stats.toughness_broken = false;
            s.mechanics.max_toughness.insert(u.id.clone(), 500.);
            s.mechanics.toughness.insert(u.id.clone(), 500.);
            s.mechanics.natural_weaknesses.insert(
                u.id.clone(),
                vec![if u.id == "f0" {
                    Element::Quantum
                } else {
                    Element::Physical
                }],
            );
        }
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "f0").toughness, 500. - loss);
        close(state(&r, "f1").toughness, 500.);
    }
}

#[test]
fn vulnerability_expires_on_enemy_turns_and_refreshes_without_stacking() {
    for (enemy_speed, expected) in [(1., 260.), (200., 260.), (300., 200.)] {
        let mut s = party(1, 1, Some(0.));
        s.waves[0][0].stats.speed = enemy_speed;
        s.max_actions = if enemy_speed == 1. {
            2
        } else if enemy_speed == 200. {
            4
        } else {
            5
        };
        let r = simulate(&s, 42).unwrap();
        close(lost(&r, "f0"), 200. + expected);
    }
}
#[test]
fn implant_adds_back_power_record_ratio_and_energy_after_each_action() {
    for (energy, expected_energy, expected_loss, expected_record) in
        [(0., 70., 240., 120.), (120., 10., 720., 0.)]
    {
        let mut s = raw(1);
        let mut b = CharacterBuild::new("king", 604202);
        b.initial_energy = Some(energy);
        b.equipment_ids = vec![353201];
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "king").energy, expected_energy);
        close(lost(&r, "f0"), expected_loss);
        close(record(&r), expected_record);
    }
}
#[test]
fn hp_floor_prevents_death_without_spending_revival() {
    let mut s = party(1, 1, Some(0.));
    s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 50.,
    });
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action("fatal", vec![damage(1500., Target::AllEnemies)])];
    let r = simulate(&s, 42).unwrap();
    let king = state(&r, "king");
    close(king.hp, 1.);
    assert!(king.alive);
    assert_eq!(king.revivals_left, 1);
    close(r.penalty_av, 0.);
}
#[test]
fn duplicate_variable_is_rejected_without_mutating_the_original_scene() {
    let mut s = raw(1);
    s.mechanics
        .dynamic_values
        .insert("king".into(), [("pam.record_damage".into(), 5.)].into());
    let before = format!("{s:?}");
    assert!(s
        .install_lineup_with_fixed_allies(
            &[CharacterBuild::new("king", 604202)],
            TeamBuild::default()
        )
        .is_err());
    assert_eq!(before, format!("{s:?}"));
}

#[test]
fn lethal_hits_use_a_fraction_of_max_hp_and_do_not_consume_revives() {
    for max in [500., 2000., 8000.] {
        let mut s = raw(1);
        s.allies[0].stats.max_hp = max;
        s.allies[0].initial_hp = max;
        let mut b = CharacterBuild::new("king", 604202);
        b.initial_energy = Some(0.);
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        s.waves[0][0].stats.speed = 300.;
        s.waves[0][0].actions = vec![action("fatal", vec![damage(10000., Target::AllEnemies); 2])];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "king").hp, max * 0.001);
        assert!(state(&r, "king").alive);
    }
}
#[test]
fn the_true_damage_pool_is_split_only_between_survivors() {
    let mut s = party(3, 1, Some(120.));
    s.waves[0][1].initial_hp = 100.;
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "f1").alive);
    for target in ["f0", "f2"] {
        close(lost(&r, target), 400. + 0.3 * 900. / 2.);
    }
    close(record(&r), 0.);
}

#[test]
fn damage_after_heal_obeys_the_selected_auto_priority_direction() {
    for larger in [false, true] {
        let mut s = party(1, 1, Some(120.));
        let mut ult = action("other.ultimate", vec![damage(10., Target::AllEnemies)]);
        ult.kind = ActionKind::Ultimate;
        ult.energy_cost = 100.;
        s.allies[1].initial_energy = 100.;
        s.allies[1].actions.insert(0, ult);
        s.mechanics.ultimate_priority.insert("friend".into(), 40);
        s.mechanics.larger_priority_first = larger;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, "king").energy, if larger { 0. } else { 120. });
        close(lost(&r, "f0"), if larger { 520. } else { 10. });
    }
}
#[test]
fn all_recording_slots_reject_legacy_collisions() {
    for key in [
        "pam.record_damage_snapshot",
        "pam.targets",
        "pam.record_ratio_bonus",
    ] {
        let mut s = raw(1);
        s.mechanics
            .dynamic_values
            .entry("king".into())
            .or_default()
            .insert(key.into(), 7.);
        super::rejected_install(&mut s, |s| {
            s.install_lineup_with_fixed_allies(
                &[CharacterBuild::new("king", 604202)],
                TeamBuild::default(),
            )
        });
    }
}
#[test]
fn privilege_and_power_stack_back_strength_without_doubling_the_record_listener() {
    for (ids, energy, loss, ratio) in [
        (vec![353202], 60., 240., 0.3),
        (vec![353201, 353202], 70., 280., 0.5),
    ] {
        let mut s = raw(1);
        let mut b = CharacterBuild::new("king", 604202);
        b.initial_energy = Some(0.);
        b.equipment_ids = ids;
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(lost(&r, "f0"), loss);
        close(record(&r), loss * ratio);
        close(state(&r, "king").energy, energy);
    }
}

#[test]
fn third_star_record_with_power_implant_is_not_capped_at_a_hundred_percent() {
    let mut s = raw(1);
    let mut b = CharacterBuild::new("king", 604202);
    b.stars = 3;
    b.initial_energy = Some(0.);
    b.equipment_ids = vec![353201];
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(lost(&r, "f0"), 24000.);
    close(record(&r), 28800.);
}
