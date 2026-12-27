use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const PATIENT_A: UnitId = UnitId(0);
const PATIENT_B: UnitId = UnitId(1);
const LUOCHA: UnitId = UnitId(2);
const FIRST_FOE: UnitId = UnitId(3);
const SECOND_FOE: UnitId = UnitId(4);
const THIRD_FOE: UnitId = UnitId(5);

fn build(id: u32) -> CharacterBuild {
    super::build_at(LUOCHA, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(PATIENT_A, 1.), Front),
            (unit(PATIENT_B, 1.), Front),
            (unit(LUOCHA, 100.), row),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    for u in &mut s.allies {
        u.stats.max_hp = 10000.;
        u.initial_hp = 10000.;
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
    }
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1203 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn automatic_heal_compares_current_attack_instead_of_a_fixed_cutoff() {
    for id in [1203, 120302] {
        let mut s = raw(Front, 1);
        s.allies[0].initial_hp = 6200.;
        let mut s = install(s, build(id));
        assert_eq!(s.mechanics.ultimate_priority[&LUOCHA], 20);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        assert!(state(&r, PATIENT_A).hp > 6200.);
        s.allies[0].initial_hp = 5900.;
        s.waves[0][0].initial_hp *= 0.1;
        s.mechanics
            .natural_weaknesses
            .insert(FIRST_FOE, vec![battle_core::elements::Element::Imaginary]);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 4);
    }
}
#[test]
fn automatic_back_heal_breaks_ties_reproducibly() {
    let mut s = raw(Back, 1);
    s.allies[0].initial_hp = 6500.;
    s.allies[1].initial_hp = 6500.;
    let s = install(s, build(120302));
    let healed = |seed| state(&simulate(&s, seed).unwrap(), PATIENT_A).hp > 6500.;
    assert_eq!(healed(42), healed(42));
    assert!((0..32).any(|seed| healed(seed) != healed(42)));
}
#[test]
fn basic_and_ultimate_target_the_right_enemies() {
    let s = install(raw(Front, 3), build(1203));
    let r = play(&s, &[(2, Basic, Some(SECOND_FOE))]);
    close(state(&r, FIRST_FOE).hp, 100000.);
    close(state(&r, SECOND_FOE).hp, 99990.);
    close(state(&r, THIRD_FOE).hp, 100000.);
    close(state(&r, LUOCHA).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    let mut b = build(1203);
    b.initial_energy = Some(100.);
    let r = play(&install(raw(Front, 3), b), &[(2, Ultimate, None)]);
    for id in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
        close(state(&r, id).hp, 99980.);
    }
    close(state(&r, LUOCHA).energy, 5.);
}
#[test]
fn skill_uses_the_selected_recipient_and_star_scaling() {
    for (id, stars, heal) in [
        (1203, 1, 806.),
        (120302, 1, 806.),
        (120302, 2, 1209.),
        (120302, 3, 1612.),
    ] {
        let mut s = raw(Front, 1);
        s.allies[0].initial_hp = 5500.;
        s.allies[1].initial_hp = 6500.;
        let mut b = build(id);
        b.stars = stars;
        let r = play(&install(s, b), &[(2, Skill, Some(PATIENT_B))]);
        close(state(&r, PATIENT_A).hp, 5500.);
        close(state(&r, PATIENT_B).hp, 6500. + heal);
        close(state(&r, LUOCHA).energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
    }
}
#[test]
fn emergency_heal_includes_half_hp_excludes_lethal_and_costs_no_sp() {
    for (amount, expected) in [(4999., 5001.), (5000., 5806.), (10000., 0.)] {
        let mut s = raw(Front, 1);
        s.waves[0][0].stats.speed = 200.;
        s.waves[0][0].actions = vec![action("slam", vec![damage(amount, Target::AllEnemies)])];
        for u in &mut s.allies[1..] {
            u.stats.max_hp = 30000.;
            u.initial_hp = 30000.;
        }
        s.max_actions = 2;
        s.max_av = 80.;
        let r = simulate(&install(s, build(1203)), 42).unwrap();
        close(state(&r, PATIENT_A).hp, expected);
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn a_ready_field_waits_for_control_then_opens_without_another_stack() {
    for release in [false, true] {
        let mut s = install(raw(Front, 1), build(1203));
        s.waves[0][0].stats.speed = 250.;
        s.mechanics
            .dynamic_values
            .entry(LUOCHA)
            .or_default()
            .insert("luocha.stacks".into(), 2.);
        let lock = restrict_turn(&mut s, "freeze", Permission::Action, Target::SelfUnit, None);
        s.mechanics
            .register_trigger(Trigger::new(LUOCHA, BattleEvent::BattleStart, vec![lock]));
        if release {
            s.mechanics.register_trigger(Trigger {
                subject: Some(FIRST_FOE.into()),
                ..Trigger::new(
                    LUOCHA,
                    BattleEvent::ActionEnd,
                    vec![Effect::RevokeModifier {
                        id: "cw/status/freeze".into(),
                    }],
                )
            });
        }
        s.max_actions = 1;
        let r = simulate(&s, 42).unwrap();
        let vars = &state(&r, LUOCHA).dynamic_values;
        close(vars[&"luocha.stacks".into()], if release { 0. } else { 2. });
        close(
            vars.get(&"luocha.field_turns".into())
                .copied()
                .unwrap_or(0.),
            if release { 2. } else { 0. },
        );
        close(r.elapsed_av, 40.);
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn technique_field_heals_attacker_once_for_an_aoe() {
    for n in [1, 3] {
        let mut s = raw(Front, n);
        s.allies[0].initial_hp = 6500.;
        s.allies[1].initial_hp = 7500.;
        s.allies[0].stats.speed = 200.;
        s.allies[0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
        let mut b = build(1203);
        b.technique = true;
        let r = simulate(&install(s, b), 42).unwrap();
        close(state(&r, PATIENT_A).hp, 6741.8);
        close(state(&r, PATIENT_B).hp, 7500.);
    }
}
#[test]
fn back_skill_selects_lowest_fraction_and_preserves_sp() {
    for (stars, heal) in [(1, 406.4), (2, 609.6), (3, 812.8)] {
        let mut s = raw(Back, 1);
        s.allies[0].initial_hp = 6500.;
        s.allies[1].stats.max_hp = 20000.;
        s.allies[1].initial_hp = 11000.;
        let mut b = build(120302);
        b.stars = stars;
        let r = simulate(&install(s, b), 42).unwrap();
        close(state(&r, PATIENT_A).hp, 6500.);
        close(state(&r, PATIENT_B).hp, 11000. + heal);
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn back_field_distinguishes_attacker_and_other_front_units() {
    let mut s = raw(Back, 3);
    for u in &mut s.allies {
        u.initial_hp = 6000.;
    }
    s.allies[0].stats.speed = 400.;
    s.allies[0].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
    let r = simulate(&install(s, build(120302)), 42).unwrap();
    close(state(&r, PATIENT_A).hp, 6403.2);
    close(state(&r, PATIENT_B).hp, 6201.6);
    close(state(&r, LUOCHA).hp, 6000.);
}

#[test]
fn emergency_deduplicates_multi_hit_damage_and_cancels_when_controlled() {
    for permission in [None, Some(Permission::Action), Some(Permission::FollowUp)] {
        let controlled = permission.is_some();
        let mut s = raw(Front, 1);
        s.allies[2].stats.max_hp = 30000.;
        s.allies[2].initial_hp = 30000.;
        s.allies[1].initial_hp = 9200.;
        let mut effects = vec![
            damage(4500., Target::AllEnemies),
            damage(600., Target::AllEnemies),
        ];
        if let Some(restriction) = permission {
            effects.push(restrict_turn(
                &mut s,
                "freeze",
                restriction,
                Target::AllEnemies,
                None,
            ));
        }
        let foe = &mut s.waves[0][0];
        foe.stats.speed = 200.;
        foe.actions = vec![action("strike", effects)];
        s.max_actions = 2;
        s.max_av = 80.;
        let r = simulate(&install(s, build(1203)), 42).unwrap();
        close(state(&r, PATIENT_A).hp, 4900.);
        close(
            state(&r, PATIENT_B).hp,
            if controlled { 4100. } else { 4906. },
        );
        assert_eq!(r.ally_skill_points, 3);
    }
}
#[test]
fn second_eidolon_checks_hp_before_the_heal() {
    for (hp, heal, shield) in [
        (4999., 806. * 1.3, 0.),
        (5000., 806., 241.8),
        (5001., 806., 241.8),
    ] {
        let mut s = raw(Front, 1);
        s.allies[0].initial_hp = hp;
        let mut b = build(1203);
        b.eidolons = 2;
        let r = play(&install(s, b), &[(2, Skill, Some(PATIENT_A))]);
        close(state(&r, PATIENT_A).hp, hp + heal);
        close(state(&r, PATIENT_A).shield, shield);
    }
}

#[test]
fn front_war_rechecks_after_healing_each_of_two_allies() {
    let mut s = raw(Front, 1);
    s.allies[2].stats.max_hp = 30000.;
    s.allies[2].initial_hp = 30000.;
    s.waves[0][0].stats.speed = 80.;
    s.waves[0][0].actions = vec![action("slam", vec![damage(5100., Target::AllEnemies)])];
    s.max_actions = 6;
    s.max_av = 145.;
    let r = play(&install(s, build(120302)), &[(2, Skill, Some(PATIENT_A))]);
    for id in [PATIENT_A, PATIENT_B] {
        close(state(&r, id).hp, 5706.);
    }
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        0.,
    );
}
#[test]
fn front_war_retargets_after_the_locked_ally_dies() {
    let mut s = raw(Front, 1);
    s.allies[0].initial_hp = 5500.;
    s.allies[2].stats.max_hp = 30000.;
    s.allies[2].initial_hp = 30000.;
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action(
        "slam",
        vec![
            damage(5000., Target::AllEnemies),
            damage(600., Target::AllEnemies),
        ],
    )];
    s.max_actions = 4;
    s.max_av = 80.;
    let r = simulate(&install(s, build(120302)), 42).unwrap();
    assert!(!state(&r, PATIENT_A).alive);
    close(state(&r, PATIENT_B).hp, 5206.);
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        0.,
    );
}

#[test]
fn emergency_at_exactly_half_hp_grants_e2_shield() {
    let mut s = raw(Front, 1);
    for u in &mut s.allies[1..] {
        u.stats.max_hp = 30000.;
        u.initial_hp = 30000.;
    }
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("strike", vec![damage(5000., Target::AllEnemies)])];
    s.max_actions = 3;
    s.max_av = 80.;
    let mut b = build(1203);
    b.eidolons = 2;
    let r = simulate(&install(s, b), 42).unwrap();
    close(state(&r, PATIENT_A).hp, 5806.);
    close(state(&r, PATIENT_A).shield, 241.8);
}
#[test]
fn one_victim_can_spend_both_emergency_stacks_until_safe() {
    let mut s = raw(Front, 1);
    for u in &mut s.allies[1..] {
        u.stats.max_hp = 30000.;
        u.initial_hp = 30000.;
    }
    s.waves[0][0].stats.speed = 80.;
    s.waves[0][0].actions = vec![action("slam", vec![damage(6300., Target::AllEnemies)])];
    s.max_actions = 6;
    s.max_av = 145.;
    let r = play(&install(s, build(120302)), &[(2, Skill, Some(PATIENT_A))]);
    close(state(&r, PATIENT_A).hp, 5312.);
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        0.,
    );
}

#[test]
fn revival_clears_the_expired_field_and_attack_bonus() {
    let mut b = build(1203);
    b.technique = true;
    b.eidolons = 1;
    let mut s = raw(Front, 1);
    s.allies[2].initial_hp = 6000.;
    s.allies[2].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.8,
        av_penalty: 0.,
    });
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(6100., Target::AllEnemies)])];
    s.max_actions = 2;
    s.max_av = 80.;
    let r = simulate(&install(s, b), 42).unwrap();
    let luo = state(&r, LUOCHA);
    assert!(luo.alive);
    assert_eq!(luo.revivals_left, 0);
    close(luo.dynamic_values[&"luocha.field_turns".into()], 0.);
    assert!(!luo.modifiers.iter().any(|m| m.id == "luocha.field"));
}

#[test]
fn field_revocation_preserves_another_source_on_a_restrained_ally() {
    let mut b = build(1203);
    b.technique = true;
    b.eidolons = 1;
    let mut s = raw(Front, 1);
    s.allies[2].initial_hp = 6000.;
    s.allies[2].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.8,
        av_penalty: 0.,
    });
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(6100., Target::AllEnemies)])];
    s.max_actions = 2;
    s.max_av = 80.;
    s.allies[0].initial_hp = 5000.;
    let mut lock = s.register_restraint().unwrap();
    if let Effect::AddModifier { target, .. } = &mut lock {
        *target = Target::EnemyLowestHp;
    }
    s.waves[0][0].actions[0].effects.insert(0, lock);
    let mut s = install(s, b);
    // 同名的第二份效果来自队友，不能随罗刹的结界一起消失。
    s.mechanics.register_trigger(Trigger::new(
        PATIENT_A,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "luocha.field".into(),
            target: Target::SelfUnit,
            stacks: battle_core::expression::Expression::Constant { value: 1. },
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(FIRST_FOE.into()),
        ..Trigger::new(
            PATIENT_A,
            BattleEvent::TurnEnd,
            vec![Effect::RemoveModifier {
                id: "cw/status/restraint".into(),
                from_any_source: true,
                target: Target::ParticipantRoster,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    let ally = state(&r, PATIENT_A);
    close(ally.hp, 5000.);
    assert!(!ally.modifiers.iter().any(|m| m.id == "cw/status/restraint"));
    assert_eq!(
        ally.modifiers
            .iter()
            .filter(|m| m.id == "luocha.field")
            .map(|m| m.source.clone())
            .collect::<Vec<_>>(),
        [EventId::Unit(PATIENT_A)]
    );
    let luo = state(&r, LUOCHA);
    assert!(luo.alive);
    assert_eq!(luo.revivals_left, 0);
    close(luo.dynamic_values[&"luocha.field_turns".into()], 0.);
    assert!(!luo.modifiers.iter().any(|m| m.id == "luocha.field"));
}

#[test]
fn failed_second_definition_preserves_the_template_for_retry() {
    let mut s = raw(Front, 1);
    let mut b = build(120302);
    b.eidolons = 2;
    let reference = install(s.clone(), b.clone());
    let conflict = reference.mechanics.modifier_definitions["luocha.healing"].clone();
    s.mechanics
        .modifier_definitions
        .insert("luocha.healing".into(), conflict);
    let failure = s
        .install_lineup_with_fixed_allies(std::slice::from_ref(&b), TeamBuild::default())
        .unwrap_err();
    assert!(failure.contains("luocha.healing"), "{failure}");
    assert_eq!(s.mechanics.modifier_definitions.len(), 1);
    assert!(!s.mechanics.status_rules.contains_key("luocha.field"));
    assert!(s.mechanics.triggers.is_empty());
    assert_eq!(s.allies[2].actions[0].id, "wait");
    s.mechanics.modifier_definitions.remove("luocha.healing");
    let retry = install(s, b);
    let baseline = simulate(&reference, 42).unwrap();
    let result = simulate(&retry, 42).unwrap();
    assert_eq!(
        state(&result, LUOCHA).dynamic_values,
        state(&baseline, LUOCHA).dynamic_values
    );
    close(state(&result, FIRST_FOE).hp, state(&baseline, FIRST_FOE).hp);
}

#[test]
fn emergency_heal_resumes_after_unlock_without_another_hp_loss_or_action() {
    let mut s = raw(Front, 1);
    s.allies[1].initial_hp = 9200.;
    s.waves[0][0].stats.speed = 200.;
    s.waves[0][0].actions = vec![action("hit", vec![damage(5100., Target::AllEnemies)])];
    s.max_actions = 6;
    s.max_av = 80.;
    let mut s = install(s, build(1203));
    super::block_follow_until(&mut s, LUOCHA, BattleEvent::BattleStart, None, FIRST_FOE);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, PATIENT_B).hp, 4100.);
    close(state(&r, PATIENT_A).hp, 5706.);
    assert_eq!(r.actions, 1);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn control_delays_the_request_without_reordering_patients_in_both_war_rows() {
    for (row, heal) in [(Front, 806.), (Back, 406.4)] {
        let mut s = raw(row, 1);
        s.allies[1].initial_hp = 9200.;
        let lock = restrict_turn(
            &mut s,
            "stop",
            Permission::FollowUp,
            Target::AllEnemies,
            None,
        );
        let foe = &mut s.waves[0][0];
        foe.stats.speed = 500.;
        // a 先掉到半血，急救已锁定。b 掉得更低，随后罗刹受限，原请求取消。
        foe.actions = vec![action("hit", vec![damage(5100., Target::AllEnemies), lock])];
        s.max_actions = 6;
        s.max_av = 21.;
        let mut s = install(s, build(120302));
        s.mechanics.register_trigger(Trigger {
            subject: Some(FIRST_FOE.into()),
            ..Trigger::new(
                FIRST_FOE,
                BattleEvent::TurnEnd,
                vec![Effect::RevokeModifier {
                    id: "cw/status/stop".into(),
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        close(state(&r, PATIENT_A).hp, 4900. + heal);
        close(state(&r, PATIENT_B).hp, 4100.);
        close(
            state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
            0.,
        );
        assert_eq!(r.actions, 1);
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn back_opening_field_checks_initial_hp_before_any_turn() {
    for row in [Front, Back] {
        let mut s = raw(row, 1);
        s.allies[0].initial_hp = 4900.;
        s.max_actions = 6;
        s.max_av = 1.;
        let r = simulate(&install(s, build(120302)), 42).unwrap();
        let luo = state(&r, LUOCHA);
        close(luo.dynamic_values[&"luocha.field_turns".into()], 1.);
        if row == Back {
            assert!(state(&r, PATIENT_A).hp > 4900.);
            close(luo.dynamic_values[&"luocha.stacks".into()], 0.);
        } else {
            close(state(&r, PATIENT_A).hp, 4900.);
            close(luo.dynamic_values[&"luocha.stacks".into()], 1.);
        }
    }
}
#[test]
fn front_emergency_keeps_the_first_locked_ally_and_does_not_fire_on_initial_hp() {
    for (initial, damage_taken, expected_a, expected_b, left) in [
        (9200., 5100., 5706., 4100., 0.),
        (4900., 0., 10000., 4900., 1.),
    ] {
        let mut s = raw(Front, 1);
        s.allies[1].initial_hp = initial;
        if damage_taken > 0. {
            s.waves[0][0].stats.speed = 500.;
            s.waves[0][0].actions = vec![action(
                "hit",
                vec![damage(damage_taken, Target::AllEnemies)],
            )];
        }
        s.max_actions = 6;
        s.max_av = 21.;
        let r = simulate(&install(s, build(120302)), 42).unwrap();
        close(state(&r, PATIENT_A).hp, expected_a);
        close(state(&r, PATIENT_B).hp, expected_b);
        close(
            state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
            left,
        );
    }
}

#[test]
fn enemy_front_attacks_do_not_trigger_the_backline_field() {
    let mut s = raw(Back, 1);
    let foe = &mut s.waves[0][0];
    foe.initial_hp = 95000.;
    foe.stats.speed = 500.;
    foe.actions = vec![action("hit", vec![damage(2000., Target::AllEnemies)])];
    s.max_actions = 4;
    s.max_av = 21.;
    let r = simulate(&install(s, build(120302)), 42).unwrap();
    close(state(&r, PATIENT_A).hp, 8000.);
    close(state(&r, PATIENT_B).hp, 8000.);
    close(state(&r, FIRST_FOE).hp, 95000.);
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        1.,
    );
}

fn heal_after_first_enemy_action(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(FIRST_FOE.into()),
        ..Trigger::new(
            PATIENT_A,
            BattleEvent::ActionEnd,
            vec![Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 200.,
                target: Target::AllAllies,
            }],
        )
    });
}

#[test]
fn emergency_waits_for_the_last_hit_and_action_end_healing_before_spending() {
    for role in [1203, 120302] {
        let mut s = raw(Front, 1);
        s.waves[0][0].stats.speed = 500.;
        s.waves[0][0].actions = vec![action(
            "hit",
            vec![
                damage(5000., Target::AllEnemies),
                damage(100., Target::AllEnemies),
            ],
        )];
        s.max_av = 21.;
        s.max_actions = 5;
        let mut s = install(s, build(role));
        heal_after_first_enemy_action(&mut s);
        let r = simulate(&s, 42).unwrap();
        for id in [PATIENT_A, PATIENT_B, LUOCHA] {
            close(state(&r, id).hp, 5100.);
        }
        let vars = &state(&r, LUOCHA).dynamic_values;
        if role == 120302 {
            close(vars[&"luocha.stacks".into()], 1.);
        } else {
            assert!(!vars.contains_key(&"luocha.cooldown".into()));
        }
        close(vars[&"luocha.rescan".into()], 0.);
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn bounce_rescues_the_first_landing_even_when_it_is_on_the_right() {
    use battle_core::expression::Expression;
    let mut s = raw(Back, 1);
    s.waves[0][0].stats.speed = 500.;
    s.waves[0][0].actions = vec![action(
        "hit",
        vec![Effect::DynamicBounce {
            hits: Expression::Constant { value: 3. },
            selection: BounceSelection::RandomCycle,
            repeat_factor: 1.,
            effects: vec![damage(5100., Target::ContextTarget)],
        }],
    )];
    s.max_av = 21.;
    s.max_actions = 5;
    let mut s = install(s, build(120302));
    // 后台也可能被抽到。独立标记第一位受伤的前台角色。
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            LUOCHA,
            BattleEvent::FrontCharacterHpLost,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::EventTarget,
            }],
        )
    });
    let mut first = [false; 2];
    for seed in 0..16 {
        let r = simulate(&s, seed).unwrap();
        for (i, id) in [PATIENT_A, PATIENT_B].into_iter().enumerate() {
            let u = state(&r, id);
            let marked = u.energy > 0.;
            first[i] |= marked;
            close(u.hp, if marked { 5306.4 } else { 4900. });
        }
    }
    assert_eq!(first, [true, true]);
}

#[test]
fn emergency_waits_for_a_low_patient_to_become_selectable_again() {
    for turns in [1, 2] {
        let mut s = raw(Front, 1);
        s.allies[0].stats.speed = 500.;
        let hide = timed_status(
            &mut s,
            "hide",
            StatusKind::Control,
            turns,
            &[battle_core::modifiers::Property::Restrict(
                Permission::Target,
            )],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.allies[0].actions = vec![action(
            "pay",
            vec![
                Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: 0.51 },
                    minimum_hp: 1.,
                    target: Target::SelfUnit,
                },
                hide,
            ],
        )];
        s.max_av = 21.;
        s.max_actions = 5;
        let r = simulate(&install(s, build(120302)), 42).unwrap();
        let left = if turns == 1 { 0. } else { 1. };
        close(
            state(&r, PATIENT_A).hp,
            if turns == 1 { 5706. } else { 4900. },
        );
        close(
            state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
            left,
        );
        close(
            state(&r, LUOCHA).dynamic_values[&"luocha.rescan".into()],
            left,
        );
        assert_eq!(r.actions, 1);
    }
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

#[test]
fn emergency_uses_formation_for_area_hits_and_actual_order_for_separate_hits() {
    for role in [1203, 120302] {
        for area in [true, false] {
            let mut s = raw(Front, 1);
            // 入场顺序 a、b，站位 b、a。先达到条件的人血量较高。
            s.mechanics.ally_positions = [1, 0, 2]
                .map(|slot| BattlePosition::Line { row: Front, slot })
                .into();
            s.allies[0].initial_hp = 9200.;
            let effects = if area {
                vec![damage(5100., Target::AllEnemies)]
            } else {
                vec![hit(1, 4300.), hit(0, 5900.), hit(1, 100.)]
            };
            s.waves[0][0].stats.speed = 500.;
            s.waves[0][0].actions = vec![action("hit", effects)];
            s.max_av = 21.;
            s.max_actions = 6;
            let r = simulate(&install(s, build(role)), 42).unwrap();
            close(state(&r, PATIENT_A).hp, if area { 4100. } else { 5606. });
            close(state(&r, PATIENT_B).hp, if area { 5706. } else { 4100. });
        }
    }
}

#[test]
fn direct_recovery_releases_only_the_recovered_patient_before_another_loss() {
    for role in [1203, 120302] {
        let mut s = raw(Front, 1);
        s.waves[0][0].stats.speed = 500.;
        s.waves[0][0].actions = vec![action(
            "hit",
            vec![
                hit(0, 5100.),
                hit(1, 5100.),
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::Slot {
                            row: Front,
                            slot: 0,
                        },
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![Effect::SetHpFraction {
                        fraction: 0.51,
                        target: Target::ContextTarget,
                    }],
                },
                hit(0, 1000.),
            ],
        )];
        s.max_av = 21.;
        s.max_actions = 6;
        let r = simulate(&install(s, build(role)), 42).unwrap();
        close(state(&r, PATIENT_A).hp, 4100.);
        close(state(&r, PATIENT_B).hp, 5706.);
    }
}

#[test]
fn a_new_loss_after_direct_recovery_uses_heal_priority_then_registration_order() {
    let mut s = raw(Front, 1);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 500.;
    // 甲先申请急救，随后直接恢复。乙的申请晚于追击，通常抢先救下乙，同级则排在其后。
    foe.actions = vec![
        action(
            "hit",
            vec![
                hit(0, 5100.),
                Effect::RequestUniqueFollowUp {
                    action: "pursue".into(),
                    inherit_primary: false,
                },
                Effect::SetHpFraction {
                    fraction: 1.,
                    target: Target::AllEnemies,
                },
                hit(1, 5100.),
            ],
        ),
        Action {
            kind: ActionKind::FollowUp,
            ..action("pursue", vec![hit(1, 5000.)])
        },
    ];
    s.max_av = 21.;
    s.max_actions = 6;
    let r = simulate(&install(s.clone(), build(120302)), 42).unwrap();
    assert!(state(&r, PATIENT_B).alive);
    close(state(&r, PATIENT_B).hp, 706.);
    assert_eq!(r.actions, 2);

    s.mechanics
        .set_insert_ability_priority(FIRST_FOE, "pursue", InsertAbilityPriority::HealAlly);
    let r = simulate(&install(s, build(120302)), 42).unwrap();
    assert!(!state(&r, PATIENT_B).alive);
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        1.,
    );
    assert_eq!(r.actions, 2);
}

#[test]
fn a_revival_drops_the_old_emergency_before_locking_a_new_patient() {
    let mut s = raw(Front, 1);
    s.allies[2].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    s.waves[0][0].stats.speed = 500.;
    s.waves[0][0].actions = vec![action(
        "hit",
        vec![hit(0, 5100.), hit(2, 20000.), hit(1, 5900.)],
    )];
    s.max_av = 21.;
    s.max_actions = 5;
    let mut s = install(s, build(120302));
    // 同一施放者已经排队的普通追击继续按原规则执行，不能顺带清理。
    s.allies[2].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action(
            "probe",
            vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
        )
    });
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            LUOCHA,
            BattleEvent::AllyHpLost,
            vec![Effect::RequestUniqueFollowUp {
                action: "probe".into(),
                inherit_primary: false,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, LUOCHA).revivals_left, 0);
    close(state(&r, PATIENT_A).hp, 4900.);
    close(state(&r, PATIENT_B).hp, 4906.);
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        0.,
    );
    assert_eq!(r.actions, 2);
    close(state(&r, LUOCHA).energy, 1.);
}

#[test]
fn recovery_closes_the_previous_emergency_before_a_new_loss_locks_another_patient() {
    let mut s = raw(Front, 1);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 500.;
    foe.actions = vec![
        action(
            "hit",
            vec![
                Effect::RequestUniqueFollowUp {
                    action: "pursue".into(),
                    inherit_primary: false,
                },
                hit(0, 5100.),
            ],
        ),
        Action {
            kind: ActionKind::FollowUp,
            ..action("pursue", vec![hit(1, 5900.), hit(0, 200.)])
        },
    ];
    s.max_av = 21.;
    s.max_actions = 6;
    let mut s = install(s, build(120302));
    heal_after_first_enemy_action(&mut s);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, PATIENT_A).hp, 4900.);
    close(state(&r, PATIENT_B).hp, 4906.);
    close(
        state(&r, LUOCHA).dynamic_values[&"luocha.stacks".into()],
        0.,
    );
}

#[test]
fn cooldown_and_back_skill_start_an_emergency_even_for_a_temporarily_hidden_patient() {
    for (row, role, heal) in [(Front, 1203, 806.), (Back, 120302, 406.4)] {
        let mut s = raw(row, 1);
        s.allies[0].initial_hp = 4906.;
        s.max_av = 101.;
        s.max_actions = 6;
        let mut s = install(s, build(role));
        if row == Front {
            s.mechanics
                .dynamic_values
                .entry(LUOCHA)
                .or_default()
                .insert("luocha.cooldown".into(), 1.);
        }
        let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
        s.mechanics.register_trigger(Trigger::new(
            PATIENT_A,
            BattleEvent::BattleStart,
            vec![hide],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(LUOCHA.into()),
            ..Trigger::new(
                PATIENT_A,
                BattleEvent::TurnEnd,
                vec![Effect::RevokeModifier {
                    id: "cw/status/hide".into(),
                }],
            )
        });
        let r = simulate(&s, 42).unwrap();
        close(state(&r, PATIENT_A).hp, 4906. + heal);
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn phase_rescue_locks_the_first_loss_after_full_recovery() {
    let mut s = raw(Front, 1);
    super::phase_first_enemy(&mut s, 100000., true);
    s.waves[0][0].stats.speed = 500.;
    s.waves[0][0].actions = vec![action(
        "hit",
        vec![
            hit(0, 5100.),
            Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 1. },
                minimum_hp: 0.,
                target: Target::SelfUnit,
            },
        ],
    )];
    s.max_av = 21.;
    s.max_actions = 6;
    let mut s = install(s, build(120302));
    heal_after_first_enemy_action(&mut s);
    // 阶段监听早于下一个调度边界。甲已经被治好，新一轮先打乙再打甲。
    s.mechanics.register_trigger(Trigger::new(
        FIRST_FOE,
        BattleEvent::EnemyPhaseChanged,
        vec![hit(1, 5900.), hit(0, 200.)],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, PATIENT_A).hp, 4900.);
    close(state(&r, PATIENT_B).hp, 4906.);
    assert_eq!(r.actions, 1);
}

#[test]
fn changing_manual_patient_does_not_reuse_the_previous_eidolon_branch() {
    let mut s = raw(Front, 1);
    s.allies[0].initial_hp = 4999.;
    s.allies[1].initial_hp = 5000.;
    let mut b = build(1203);
    b.eidolons = 2;
    let s = install(s, b);
    for patient in [PATIENT_B, PATIENT_A, PATIENT_B] {
        let r = play(&s, &[(2, Skill, Some(patient))]);
        close(
            state(&r, PATIENT_A).hp,
            4999. + if patient == PATIENT_A { 806. * 1.3 } else { 0. },
        );
        close(state(&r, PATIENT_A).shield, 0.);
        close(
            state(&r, PATIENT_B).hp,
            5000. + if patient == PATIENT_B { 806. } else { 0. },
        );
        close(
            state(&r, PATIENT_B).shield,
            if patient == PATIENT_B { 241.8 } else { 0. },
        );
    }
}
