//! 4.8 S2 后台。面板攻击 10，零防零抗，禁用幸运一击。
use super::quantum_scene;
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::*;

fn party(n: usize, stars: u8, rank: u8, energy: f64) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 100.), Back), (unit(UnitId(1), 10.), Front)],
        n,
    );
    let mut build = CharacterBuild::new(UnitId(0), 150402);
    build.stars = stars;
    build.eidolons = rank;
    build.initial_energy = Some(energy);
    s.install_lineup_with_fixed_allies(&[build], TeamBuild::default())
        .unwrap();
    s
}

fn attack(s: &mut Scenario) {
    let u = &mut s.allies[1];
    u.stats.speed = 1000.;
    u.actions = vec![action(
        "double",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(1., Target::AllEnemies),
                damage(2., Target::AllEnemies),
            ],
        }],
    )];
}

#[test]
fn back_skill_has_no_point_precheck_and_ultimate_uses_damage_priority() {
    let mut s = party(1, 1, 0, 0.);
    s.ally_skill_points.initial = 0;
    s.mechanics
        .auto_profiles
        .entry(UnitId(1))
        .or_default()
        .tags
        .insert(AutoTag::AdvancedReserve);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 30.);
    assert_eq!(r.ally_skill_points, 0);
    assert_eq!(s.mechanics.ultimate_priority[&UnitId(0)], 30);
}

#[test]
fn three_stars_apply_speed_panel_and_mark_before_the_first_turn() {
    for (stars, speed, hit) in [(1, 160., 150.), (2, 200., 300.), (3, 240., 15000.)] {
        let mut s = party(1, stars, 0, 0.);
        s.max_actions = 1;
        let mut session = BattleSession::new(&s, 42).unwrap();
        while let BattleStep::Decision(d) = session.advance().unwrap() {
            assert!(d.legal.is_empty(), "{d:?}");
            let id = d.id;
            session.submit(id, None).unwrap();
        }
        let r = session.into_result().unwrap();
        close(r.elapsed_av, 10000. / speed);
        close(state(&r, UnitId(0)).energy, 30.);
        close(state(&r, UnitId(2)).hp, 100000. - hit);
    }
}

#[test]
fn one_follow_up_per_front_attack_then_only_fixed_energy_when_empty() {
    let mut s = party(2, 1, 0, 0.);
    attack(&mut s);
    s.waves[0][1].initial_hp = 90000.;
    for (count, energy, attacks, follow) in [
        (1, 8., 1., 0.),
        (2, 18., 1., 162.),
        (4, 36., 2., 342.),
        (5, 44., 3., 342.),
    ] {
        s.max_actions = count;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).energy, energy);
        close(state(&r, UnitId(2)).hp, 100000. - 3. * attacks);
        close(state(&r, UnitId(3)).hp, 90000. - 3. * attacks - follow);
    }
}

#[test]
fn mark_reduces_defense_for_the_entire_team_and_all_targets() {
    for (stars, reduction) in [(1, 0.3), (2, 0.4), (3, 0.5)] {
        let mut s = party(2, stars, 0, 0.);
        attack(&mut s);
        for enemy in &mut s.waves[0] {
            enemy.stats.defense = 210.;
        }
        let r = simulate(&s, 42).unwrap();
        for id in [UnitId(2), UnitId(3)] {
            close(state(&r, id).hp, 100000. - 3. / (2. - reduction));
        }
    }
}

#[test]
fn normal_crit_receives_only_the_unconditional_team_bonus() {
    let mut s = party(1, 1, 0, 0.);
    attack(&mut s);
    let u = &mut s.allies[1];
    u.stats.crit_rate = 1.;
    u.actions[0].effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 1.,
        flat: 0.,
        hits: 1,
        can_crit: true,
        target: Target::AllEnemies,
    }];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 100000. - 24.);
}

#[test]
fn ultimate_at_full_energy_includes_free_follow_up_and_finisher() {
    let mut s = party(2, 1, 0, 150.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 10.);
    // 终结技先加两层，两次追击群伤都吃两层，追击结束才加另两层。
    for id in [UnitId(2), UnitId(3)] {
        close(state(&r, id).hp, 100000. - 90. - 2. * 180.);
    }
}

#[test]
fn normal_follow_up_uses_its_own_crit_bonus_and_existing_stacks() {
    let mut s = party(1, 1, 0, 0.);
    attack(&mut s);
    s.allies[0].stats.crit_rate = 1.;
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 100000. - 3. - 162. * 3.2);
}

#[test]
fn first_eidolon_checks_each_targets_hp_including_exactly_half() {
    let mut s = party(2, 1, 1, 0.);
    s.waves[0][1].initial_hp = 50000.;
    attack(&mut s);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 100000. - 3. * 1.24);
    close(state(&r, UnitId(3)).hp, 50000. - 3. * 1.36);
}

#[test]
fn charged_ultimate_spends_four_before_the_extra_pair_and_preserves_remaining_stacks() {
    let mut s = party(1, 1, 0, 114.);
    attack(&mut s);
    s.max_actions = 6;
    let r = simulate(&s, 42).unwrap();
    // 两次追击后正好满能。终结技将四层加至六层，首击后扣四层。
    let before = 100000. - 6. - 162. - 180.;
    close(
        state(&r, UnitId(2)).hp,
        before - 90. - 90. * 2.4 - 60. * 2. - 90. * 2.,
    );
    close(state(&r, UnitId(0)).energy, 10.);
}

#[test]
fn enhanced_follow_up_cannot_spill_into_the_next_wave() {
    let mut s = party(2, 1, 0, 150.);
    s.waves[0][0].initial_hp = 120.;
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 0.);
    close(state(&r, UnitId(3)).hp, 100000.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn saved_back_row_replays_with_the_same_triggers() {
    let mut s = party(2, 3, 6, 114.);
    attack(&mut s);
    s.max_actions = 9;
    let bytes = serde_json::to_vec(&s).unwrap();
    let copy = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
    let run = |scene| serde_json::to_value(simulate(scene, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&copy.battle));
}

#[test]
fn only_real_enemy_losses_feed_gluttony_and_the_back_row_has_its_own_rank_cap() {
    for (rank, cap) in [(0, 16.), (1, 16.), (2, 24.), (6, 24.)] {
        let mut s = party(14, 1, rank, 0.);
        attack(&mut s);
        for enemy in &mut s.waves[0][..13] {
            enemy.initial_hp = 1.;
        }
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
            cap,
        );
    }
    let mut s = party(1, 1, 0, 0.);
    s.waves[0][0].initial_hp = 1.;
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    attack(&mut s);
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
        0.,
    );
    assert_eq!(state(&r, UnitId(2)).revivals_left, 0);
}

#[test]
fn the_next_target_gets_bait_on_both_reinforcement_and_wave_change() {
    for queue in [false, true] {
        let mut s = party(2, 1, 0, 0.);
        s.waves[0][0].initial_hp = 1.;
        if queue {
            s.mechanics.queue_capacity = Some(1);
        } else {
            let next = s.waves[0].pop().unwrap();
            s.waves.push(vec![next]);
        }
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).hp, 100000. - 150.);
        close(
            state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
            4.,
        );
    }
}

#[test]
fn replacing_front_with_another_back_row_attacker_prevents_the_trigger() {
    let mut s = party(2, 1, 0, 0.);
    attack(&mut s);
    s.mechanics.currency_wars[1].row = Back;
    s.mechanics.ally_positions = vec![
        BattlePosition::Line { row: Back, slot: 0 },
        BattlePosition::Line { row: Back, slot: 1 },
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 0.);
    close(
        state(&r, UnitId(0)).dynamic_values[&ASHVEIL_CHARGE.into()],
        2.,
    );
}

#[test]
fn third_and_fifth_eidolons_share_one_independent_bonus() {
    for (rank, factor) in [(2, 1.), (3, 1.08), (4, 1.08), (5, 1.16)] {
        let s = party(1, 1, rank, 0.);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).hp, 100000. - 150. * 1.24 * factor);
    }
}

#[test]
fn party_follow_up_crit_bonus_is_scoped_to_the_hit() {
    use battle_core::{elements::Element, expression::Expression};
    let mut s = party(1, 1, 0, 0.);
    attack(&mut s);
    let u = &mut s.allies[1];
    u.stats.crit_rate = 1.;
    let hit = |attack_type| Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element: battle_core::elements::DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type,
        can_crit: true,
        target: Target::AllEnemies,
    };
    u.actions[0].effects = vec![Effect::AttackInstance {
        effects: vec![
            hit(AttackType::Insert),
            Effect::WithAttackTypeAlias {
                original: AttackType::Direct,
                regarded_as: AttackType::Insert,
                effects: vec![hit(AttackType::Direct)],
            },
            hit(AttackType::Direct),
        ],
    }];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 100000. - 32. - 32. - 24.);
}

#[test]
fn enemy_that_did_not_have_bait_cannot_trigger_the_follow_up() {
    let mut s = party(2, 1, 0, 0.);
    attack(&mut s);
    s.waves[0][0].initial_hp = 90000.;
    s.waves[0][0].stats.taunt = 0.;
    s.allies[1].actions[0].effects = vec![Effect::AttackInstance {
        effects: vec![damage(1., Target::EnemyRandomTaunt)],
    }];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(3)).hp, 99999.);
    close(state(&r, UnitId(0)).energy, 0.);
}

#[test]
fn sixth_eidolon_resistance_applies_to_every_enemy_even_before_wolfs_first_turn() {
    let mut s = party(2, 1, 6, 0.);
    attack(&mut s);
    let r = simulate(&s, 42).unwrap();
    for id in [UnitId(2), UnitId(3)] {
        close(state(&r, id).hp, 100000. - 3. * 1.24 * 1.2);
    }
}

#[test]
fn a_lethal_ultimate_does_not_start_a_new_follow_up_in_the_next_wave() {
    let mut s = party(2, 1, 0, 150.);
    s.waves[0][0].initial_hp = 1.;
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(3)).hp, 100000. - 150.);
    close(state(&r, UnitId(0)).energy, 30.);
}

#[test]
fn mark_uses_hp_in_points_and_keeps_priority_over_hp_ratio() {
    let mut s = party(2, 1, 0, 0.);
    s.waves[0][0].initial_hp = 50000.;
    s.waves[0][1].stats.max_hp = 40000.;
    s.waves[0][1].initial_hp = 40000.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(3)).hp, 40000. - 150.);
    close(state(&r, UnitId(2)).hp, 50000.);
}

#[test]
fn enhanced_follow_up_refunds_consumed_stacks_once_and_keeps_three_charges() {
    for (rank, remaining) in [(0, 4.), (2, 5.)] {
        let mut s = party(1, 1, rank, 114.);
        attack(&mut s);
        s.max_actions = 6;
        let r = simulate(&s, 42).unwrap();
        let wolf = state(&r, UnitId(0));
        close(wolf.dynamic_values[&ASHVEIL_GLUTTONY.into()], remaining);
        close(wolf.dynamic_values[&ASHVEIL_CHARGE.into()], 3.);
    }
}

#[test]
fn malformed_target_priority_is_rejected_at_session_start() {
    for (action, mark) in [("unknown", ASHVEIL_BAIT), (ASHVEIL_SKILL, "missing")] {
        let mut s = party(1, 1, 0, 0.);
        s.mechanics
            .enemy_target_modifiers
            .get_mut(&UnitId(0))
            .unwrap()
            .insert(action.into(), mark.into());
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn thunder_break_uses_split_weights_and_skips_enemies_without_weakness() {
    use battle_core::elements::Element;
    for (energy, actions, remaining) in [(0., 1, 30.), (150., 2, 20.)] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 100.), Back), (unit(UnitId(1), 10.), Front)],
            2,
        );
        for foe in &mut s.waves[0] {
            foe.stats.toughness_broken = false;
            s.mechanics.toughness.insert(foe.id, 50.);
            s.mechanics.max_toughness.insert(foe.id, 50.);
        }
        s.mechanics
            .natural_weaknesses
            .insert(UnitId(3), vec![Element::Quantum]);
        s.mechanics
            .natural_weaknesses
            .insert(UnitId(2), vec![Element::Thunder]);
        s.waves[0][0].initial_hp = 90000.;
        let mut b = CharacterBuild::new(UnitId(0), 150402);
        b.initial_energy = Some(energy);
        b.break_damage = Some(BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        });
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).toughness, remaining);
        close(state(&r, UnitId(3)).toughness, 50.);
    }
}

#[test]
fn fourth_eidolon_buffs_ultimate_and_expires_after_three_personal_turns() {
    let mut s = party(1, 1, 4, 150.);
    let mut previous = 100000.;
    for (i, base) in [
        90. * 1.4,
        360. * 1.4,
        150. * 1.4,
        150. * 1.4,
        150. * 1.4,
        150.,
    ]
    .into_iter()
    .enumerate()
    {
        s.max_actions = (i + 1) as u32;
        let r = simulate(&s, 42).unwrap();
        let hp = state(&r, UnitId(2)).hp;
        close(previous - hp, base * 1.24 * 1.08);
        previous = hp;
    }
}

#[test]
fn front_kill_remembers_the_original_bait_and_transfers_the_follow_up() {
    let mut s = party(2, 1, 0, 0.);
    s.waves[0][0].initial_hp = 1.;
    attack(&mut s);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 18.);
    close(state(&r, UnitId(3)).hp, 100000. - 3. - 180.);
    close(
        state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
        4.,
    );
}

#[test]
fn distinct_attacks_share_one_pending_follow_up_but_each_restores_energy() {
    let mut s = party(1, 1, 0, 0.);
    attack(&mut s);
    let hits = &mut s.allies[1].actions[0].effects;
    hits.push(hits[0].clone());
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    // 前台两次攻击，追击一次，再轮到前台两次攻击。
    close(state(&r, UnitId(0)).energy, 4. * 8. + 10.);
    close(
        state(&r, UnitId(0)).dynamic_values[&ASHVEIL_CHARGE.into()],
        1.,
    );
    close(state(&r, UnitId(2)).hp, 100000. - 12. - 162.);
}

#[test]
fn sixth_eidolon_keeps_spent_layers_in_its_lifetime_total() {
    let mut s = party(1, 1, 6, 114.);
    attack(&mut s);
    s.allies[1].stats.speed = 330.;
    s.max_actions = 6;
    let before = simulate(&s, 42).unwrap();
    s.max_actions = 7;
    let after = simulate(&s, 42).unwrap();
    // 两次追击、终结技、强化追击、返还和战技累计十层，其中四层已消耗。
    close(
        state(&after, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
        6.,
    );

    close(
        state(&before, UnitId(2)).hp - state(&after, UnitId(2)).hp,
        150. * 1.4 * 1.24 * 1.2 * 1.16 * (1. + 0.04 * 10.),
    );
}

#[test]
fn changing_bait_only_grants_extra_skill_damage_on_the_next_cast() {
    let mut s = party(2, 1, 0, 0.);
    s.waves[0][0].initial_hp = 50000.;
    s.waves[0][1].stats.max_hp = 40000.;
    s.waves[0][1].initial_hp = 40000.;
    // 同时取消饲饵偏好和后台单体评分，让默认选敌命中生命比例较低的未标记目标。
    s.mechanics
        .break_blast_targets
        .get_mut(&UnitId(0))
        .unwrap()
        .remove(ASHVEIL_SKILL);
    s.mechanics
        .enemy_target_modifiers
        .get_mut(&UnitId(0))
        .unwrap()
        .remove(ASHVEIL_SKILL);
    for (count, damage) in [(1, 90.), (2, 240.)] {
        s.max_actions = count;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).hp, 50000. - damage);
        close(state(&r, UnitId(3)).hp, 40000.);
    }
}

#[test]
fn a_boss_gives_two_layers_per_transition_and_two_more_on_final_defeat() {
    for clear in [false, true] {
        let mut s = party(1, 1, 0, 0.);
        s.waves[0][0].initial_hp = 1.;
        s.mechanics.enemy_phases.insert(
            UnitId(2),
            vec![EnemyPhase {
                max_hp: 145.,
                toughness: None,
                actions: None,
                clear_modifiers: clear,
            }],
        );
        for (count, layers) in [(1, 3.), (2, 6.)] {
            s.max_actions = count;
            let r = simulate(&s, 42).unwrap();
            let boss = state(&r, UnitId(2));
            assert_eq!(boss.phase, 2);
            close(
                state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
                layers,
            );
            if count == 1 {
                close(boss.hp, 145.);
                assert!(boss.modifiers.iter().any(|m| m.id == ASHVEIL_BAIT));
            } else {
                assert_eq!(r.outcome, Outcome::Victory);
            }
        }
    }
}

#[test]
fn empowered_hits_do_not_cross_into_the_next_health_bar() {
    let mut s = party(1, 1, 0, 150.);
    s.waves[0][0].initial_hp = 120.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 1000.);
    close(
        state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
        6.,
    );
}

#[test]
fn phase_change_preserves_hidden_bait_on_another_enemy() {
    let mut s = party(2, 1, 0, 0.);
    s.waves[0][0].initial_hp = 1.;
    s.waves[0][1].initial_hp = 2.;
    s.mechanics.enemy_phases.insert(
        UnitId(3),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    attack(&mut s);
    let hide = restrict_turn(
        &mut s,
        "hidden",
        Permission::Target,
        Target::EnemyLowestHp,
        None,
    );
    s.allies[1].actions[0].effects = vec![
        hide,
        Effect::AttackInstance {
            effects: vec![damage(3., Target::AllEnemies)],
        },
    ];
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, UnitId(3)).phase, 2);
    let bait = |id| state(&r, id).modifiers.iter().any(|m| m.id == ASHVEIL_BAIT);
    assert!(bait(UnitId(2)));
    assert!(!bait(UnitId(3)));
}

#[test]
fn simultaneous_phase_change_and_minion_defeat_do_not_duplicate_bait() {
    for boss in [0, 1] {
        for clear in [false, true] {
            let mut s = party(3, 1, 0, 0.);
            let id = s.waves[0][boss].id;
            s.waves[0][boss].initial_hp = 1.;
            s.waves[0][1 - boss].initial_hp = 2.;
            s.mechanics.enemy_phases.insert(
                id,
                vec![EnemyPhase {
                    max_hp: 1000.,
                    toughness: None,
                    actions: None,
                    clear_modifiers: clear,
                }],
            );
            attack(&mut s);
            s.allies[1].actions[0].effects = vec![Effect::AttackInstance {
                effects: vec![damage(3., Target::AllEnemies)],
            }];
            let r = simulate(&s, 42).unwrap();
            let marked: Vec<_> = r
                .units
                .iter()
                .filter(|u| u.alive && u.modifiers.iter().any(|m| m.id == ASHVEIL_BAIT))
                .map(|u| u.id)
                .collect();
            assert_eq!(marked, [id]);
            close(
                state(&r, UnitId(0)).dynamic_values[&ASHVEIL_GLUTTONY.into()],
                4.,
            );
        }
    }
}

#[test]
fn an_independent_follow_up_can_run_after_the_front_attacker_finishes() {
    let mut s = party(1, 1, 0, 0.);
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: true,
        }],
    );
    attack(&mut s);
    let before = simulate(&s, 42).unwrap();
    close(state(&before, UnitId(0)).energy, 8.);
    close(state(&before, UnitId(2)).hp, 1000.);
    s.max_actions = 2;
    let after = simulate(&s, 42).unwrap();
    close(state(&after, UnitId(0)).energy, 18.);
    close(state(&after, UnitId(2)).hp, 820.);
    close(
        state(&after, UnitId(0)).dynamic_values[&ASHVEIL_CHARGE.into()],
        1.,
    );
}

#[test]
fn an_ultimate_can_schedule_a_separate_empowered_attack_after_a_phase_change() {
    let mut s = party(1, 1, 0, 150.);
    s.waves[0][0].initial_hp = 1.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    // 终结技与转阶段各加两层，独立追击消耗四层后继续尾击。
    close(
        state(&r, UnitId(2)).hp,
        1000. - 90. * 2.2 - 60. * 1.8 - 90. * 1.8,
    );
    close(state(&r, UnitId(0)).energy, 10.);
}

#[test]
fn an_empowered_attack_still_finishes_on_survivors_while_bait_is_changing_phase() {
    let mut s = party(2, 1, 0, 150.);
    s.waves[0][0].initial_hp = 120.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, UnitId(3)).hp, 100000. - 90. - 180. - 180.);
}

#[test]
fn follow_up_bonus_belongs_to_front_trace_or_back_kit() {
    for (row, b2, boosted) in [
        (Front, false, false),
        (Front, true, true),
        (Back, false, true),
        (Back, true, true),
    ] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 100.), row), (unit(UnitId(1), 10.), Front)],
            1,
        );
        let mut b = super::build_at(UnitId(0), 150402, Some(0.));
        b.traces.b2 = b2;
        s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
            .unwrap();
        attack(&mut s);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, UnitId(0));
        assert_eq!(
            u.modifiers.iter().any(|m| m.id == "ashveil.follow_bonus"),
            boosted
        );
        assert!(state(&r, UnitId(2)).hp < 100000. - 3.);
    }
}

#[test]
fn back_charge_and_gluttony_are_independent_after_fork_for_every_rank() {
    for rank in 0..=6 {
        let mut s = party(2, 1, rank, 0.);
        attack(&mut s);
        s.waves[0][1].initial_hp = 90000.;
        s.max_actions = 2;
        let mut original = BattleSession::new(&s, 42).unwrap();
        let _ = super::next_decision(&mut original);
        let fork = original.fork().unwrap();
        let run = |session| super::play_steps(&s, session, &[(1, ActionKind::Basic, None)]);
        let first = run(fork);
        let second = run(original);
        let auto = simulate(&s, 42).unwrap();
        for r in [&first, &second] {
            let wolf = state(r, UnitId(0));
            for key in ["ashveil.charge", "ashveil.gluttony"] {
                close(
                    wolf.dynamic_values[&key.into()],
                    state(&auto, UnitId(0)).dynamic_values[&key.into()],
                );
            }
            close(wolf.energy, 18.);
            close(state(r, UnitId(3)).hp, state(&auto, UnitId(3)).hp);
            assert!(state(r, UnitId(3)).hp < 89997.);
        }
    }
}

#[test]
fn back_skill_without_bait_bonus_uses_absolute_health_instead_of_ratio() {
    let mut s = party(2, 1, 0, 0.);
    s.mechanics.auto_target_priorities.remove(ASHVEIL_BAIT);
    s.mechanics
        .enemy_target_modifiers
        .get_mut(&UnitId(0))
        .unwrap()
        .remove(ASHVEIL_SKILL);
    s.waves[0][0].initial_hp = 50000.;
    s.waves[0][1].stats.max_hp = 40000.;
    s.waves[0][1].initial_hp = 40000.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 50000.);
    close(state(&r, UnitId(3)).hp, 39850.);
}
