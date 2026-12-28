//! 后台型移到前台时安装角色本体，保留玩法场景、普通行动和手动选人。
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};

const MAIN: UnitId = UnitId(0);
const PEER: UnitId = UnitId(1);
const FIRST: UnitId = UnitId(2);
const SECOND: UnitId = UnitId(3);
const THIRD: UnitId = UnitId(4);
fn setup(role: u32, energy: f64, eid: u8) -> Scenario {
    setup_with_waves(role, energy, eid, 1)
}
fn setup_with_waves(role: u32, energy: f64, eid: u8, waves: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(MAIN, 110.), BattleRow::Front),
            (unit(PEER, 100.), BattleRow::Front),
        ],
        3 * waves,
    );
    for wave in 1..waves {
        let next = s.waves[wave - 1].split_off(3);
        s.waves.push(next);
    }
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s.allies[1].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
    let mut b = CharacterBuild::new(MAIN, role);
    b.eidolons = eid;
    b.initial_energy = Some(energy);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

#[test]
fn manual_jade_bonus_is_a_blast_and_contract_costs_the_collector_hp() {
    let s = setup(131402, 0., 0);
    let r = play(&s, &[(0, Basic, Some(SECOND))]);
    let loss = |i: usize| s.waves[0][i].initial_hp - state(&r, s.waves[0][i].id).hp;
    // 三名敌人入场各一层当品，额外行迹每层提升白值的 0.5%。
    close(loss(0), 2.7 * 1.015);
    close(loss(0), loss(2));
    close(loss(1), 3. * loss(0));
    close(state(&r, MAIN).energy, 20.);
    let mut s = setup(1314, 0., 0);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some(PEER)), (1, Basic, None)]);
    close(state(&r, PEER).hp, 980.);
    close(state(&r, MAIN).energy, 30.);
}

#[test]
fn ashveil_skill_refunds_only_against_existing_bait() {
    let s = setup(150402, 0., 0);
    let outcomes: Vec<_> = [FIRST, SECOND, THIRD]
        .map(|target| {
            let r = play(&s, &[(0, Skill, Some(target))]);
            close(state(&r, MAIN).energy, 30.);
            let expected = if r.ally_skill_points == 3 {
                26.25
            } else {
                17.5
            };
            close(100000. - state(&r, target).hp, expected);
            r.ally_skill_points
        })
        .into();
    assert_eq!(outcomes.iter().filter(|&&sp| sp == 3).count(), 1);
    assert_eq!(outcomes.iter().filter(|&&sp| sp == 2).count(), 2);
}

#[test]
fn base_and_off_position_match_for_all_ranks_and_automatic_play() {
    for (base, war, energy) in [
        (1314, 131402, 140.),
        (1504, 150402, 150.),
        (1215, 121502, 140.),
    ] {
        for eid in 0..=6 {
            let mut a = setup(base, energy, eid);
            let mut b = setup(war, energy, eid);
            a.max_actions = 15;
            b.max_actions = 15;
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
            let r = simulate(&b, 42).unwrap();
            assert!(state(&r, FIRST).hp < b.waves[0][0].initial_hp);
        }
    }
}

#[test]
fn manual_ultimates_spend_normal_energy() {
    for (role, energy, target) in [(131402, 140., None), (150402, 150., Some(FIRST))] {
        let s = setup(role, energy, 0);
        let r = play(&s, &[(0, Ultimate, target)]);
        assert!(state(&r, MAIN).energy < energy);
        assert!(state(&r, FIRST).hp < s.waves[0][0].initial_hp);
    }
}

#[test]
fn inactive_slots_do_not_act_receive_damage_or_trigger_defeat() {
    for role in [151112, 151122, 151132, 140202, 100502, 121302, 121402] {
        let mut s = quantum_scene(
            vec![
                (unit(MAIN, 200.), BattleRow::Back),
                (unit(PEER, 100.), BattleRow::Front),
            ],
            1,
        );
        s.max_actions = 3;
        s.allies[1].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
        s.waves[0][0].stats.speed = 110.;
        s.waves[0][0].actions = vec![action("aoe", vec![damage(1., Target::AllEnemies)])];
        s.install_lineup_with_fixed_allies(
            &[CharacterBuild::new(MAIN, role)],
            TeamBuild::default(),
        )
        .unwrap();
        assert!(s.mechanics.roster_only.contains(&0));
        assert!(s.mechanics.finale.is_none() && s.mechanics.memosprites.is_empty());
        let r = simulate(&s, 11).unwrap();
        assert_eq!(r.units[0].id, MAIN);
        assert!(r.units[0].absent && r.units[0].alive);
        close(r.units[0].hp, s.allies[0].initial_hp);
        close(r.units[0].speed, 0.);
        close(state(&r, PEER).hp, 998.);
        s.waves[0][0].actions = vec![action("lethal", vec![damage(100000., Target::AllEnemies)])];
        assert_eq!(simulate(&s, 11).unwrap().outcome, Outcome::Defeat);
    }
}

#[test]
fn only_two_backline_exceptions_are_rejected_alongside_front_phainon() {
    for role in [604202, 141402] {
        let mut s = quantum_scene(
            vec![
                (unit(UnitId(0), 100.), BattleRow::Front),
                (unit(UnitId(1), 100.), BattleRow::Front),
            ],
            1,
        );
        let before = format!("{s:?}");
        let e = s
            .install_lineup(
                &[
                    CharacterBuild::new(UnitId(0), 140802),
                    CharacterBuild::new(UnitId(1), role),
                ],
                TeamBuild::default(),
            )
            .unwrap_err();
        assert!(e.contains("back row required"));
        assert_eq!(before, format!("{s:?}"));
    }
}

#[test]
fn ashveil_spends_one_charge_on_a_teammates_multi_target_attack() {
    for row in [BattleRow::Front, BattleRow::Back] {
        let mut s = setup(150402, 0., 0);
        s.mechanics.currency_wars[1].row = row;
        s.allies[1].actions = vec![action(
            "burst",
            vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies); 2],
            }],
        )];
        s.max_actions = 3;
        let r = play(&s, &[(0, Basic, Some(FIRST)), (1, Basic, None)]);
        close(state(&r, MAIN).energy, 20. + 8. + 5.);
    }
}

#[test]
fn jade_converts_eight_charge_into_a_single_follow_up() {
    let mut s = setup(131402, 0., 0);
    s.mechanics
        .dynamic_values
        .get_mut(&MAIN)
        .unwrap()
        .insert("jade.charge".into(), 5.);
    s.max_actions = 2;
    let r = play(&s, &[(0, Basic, Some(SECOND))]);
    close(state(&r, MAIN).energy, 20. + 10.);
}

// AvatarSkillConfig 131401、150401、121501，5 级普攻与星魂提升后的 6 级。
#[test]
fn front_bases_use_independent_basic_multipliers_at_the_correct_rank() {
    for (role, rank, center, splash) in [
        (131402, 0, 8.1 * 1.015, 2.7 * 1.015),
        (131402, 5, 9. * 1.015, 3. * 1.015),
        (150402, 0, 9., 0.),
        (150402, 3, 10. * 1.24, 0.),
        (121502, 0, 9., 0.),
        (121502, 3, 10., 0.),
    ] {
        let s = setup(role, 0., rank);
        let r = play(&s, &[(0, Basic, Some(SECOND))]);
        close(100000. - state(&r, SECOND).hp, center);
        close(100000. - state(&r, THIRD).hp, splash);
        close(state(&r, MAIN).energy, 20.);
        assert_eq!(r.ally_skill_points, 4);
    }
}
#[test]
fn burden_counts_application_then_refunds_on_the_next_attack() {
    for (rank, damage) in [(0, 21.), (3, 24.)] {
        let mut s = setup(121502, 0., rank);
        let skill = (0, Skill, Some(SECOND));
        let one = play(&s, &[skill]);
        close(100000. - state(&one, SECOND).hp, damage);
        close(state(&one, MAIN).energy, 30.);
        assert_eq!(one.ally_skill_points, 2);
        s.max_actions = 2;
        let two = play(&s, &[skill, (1, Basic, None)]);
        assert_eq!(two.ally_skill_points, 3);
        close(
            state(&two, SECOND).dynamic_values[&"hanya.burden_remaining".into()],
            1.,
        );
    }
}

#[test]
fn jade_counts_only_new_arrivals_after_a_boss_phase_and_refill() {
    for clear in [false, true] {
        let mut s = setup(1314, 0., 0);
        s.mechanics.queue_capacity = Some(2);
        super::phase_first_enemy(&mut s, 1., clear);
        s.waves[0][1].initial_hp = 1.;
        s.allies[1].stats.speed = 500.;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, FIRST).hp, 100000.);
        assert!(!state(&r, SECOND).alive);
        close(state(&r, MAIN).dynamic_values[&"jade.pawn".into()], 3.);
    }
}

#[test]
fn jade_counts_an_enemy_that_is_unselectable_at_entry() {
    let mut s = setup(1314, 0., 0);
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(FIRST, BattleEvent::BattleStart, vec![hide]));
    s.mechanics.register_trigger(Trigger::new(
        FIRST,
        BattleEvent::WaveStart,
        vec![Effect::RevokeModifier {
            id: "cw/status/hide".into(),
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, MAIN).dynamic_values[&"jade.pawn".into()], 3.);
}

#[test]
fn jade_counts_an_arrival_even_if_an_earlier_listener_breaks_the_first_hp_bar() {
    for clear in [true, false] {
        let mut s = setup(1314, 0., 0);
        super::phase_first_enemy(&mut s, 1., clear);
        s.mechanics.triggers.insert(
            0,
            Trigger {
                uses: 1,
                ..Trigger::new(
                    PEER,
                    BattleEvent::WaveStart,
                    vec![damage(5., Target::EnemyLowestHp)],
                )
            },
        );
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, FIRST).hp > 1.);
        close(state(&r, MAIN).dynamic_values[&"jade.pawn".into()], 3.);
    }
}

#[test]
fn entry_pawn_survives_immediate_kill_in_phase_listener() {
    for clear in [false, true] {
        for early in [false, true] {
            let mut s = setup(1314, 0., 0);
            super::phase_first_enemy(&mut s, 1., clear);
            s.mechanics.enemy_phases.get_mut(&FIRST).unwrap()[0].max_hp = 1.;
            s.mechanics.triggers.insert(
                0,
                Trigger {
                    uses: 1,
                    ..Trigger::new(
                        PEER,
                        BattleEvent::WaveStart,
                        vec![damage(5., Target::EnemyLowestHp)],
                    )
                },
            );
            let finish = Trigger {
                uses: 1,
                ..Trigger::new(
                    PEER,
                    BattleEvent::EnemyPhaseChanged,
                    vec![damage(5., Target::EventTarget)],
                )
            };
            if early {
                s.mechanics.triggers.insert(0, finish);
            } else {
                s.mechanics.register_trigger(finish);
            }
            let r = simulate(&s, 42).unwrap();
            assert!(!state(&r, FIRST).alive);
            close(state(&r, MAIN).dynamic_values[&"jade.pawn".into()], 3.);
        }
    }
}

#[test]
fn restored_collector_loses_speed_when_contract_expires() {
    for lock in [false, true] {
        let mut s = setup(1314, 0., 0);
        s.allies[1].stats.speed = 1.;
        s.mechanics.base_speed.insert(PEER, 1.);
        if lock {
            let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
            s.mechanics.register_trigger(Trigger {
                subject: Some(MAIN.into()),
                uses: 1,
                ..Trigger::new(PEER, BattleEvent::ActionEnd, vec![hide])
            });
        }
        // 角色自己的到期检查已经结束。每次出手前复查契约，解除收债人的临时选敌限制。
        s.mechanics.register_trigger(Trigger {
            subject: Some(MAIN.into()),
            ..Trigger::new(
                PEER,
                BattleEvent::BeforeSkillUse,
                vec![Effect::Conditional {
                    condition: Condition::HasModifier {
                        id: "jade.contract".into(),
                        target: Target::EventSource,
                    },
                    then_effects: vec![],
                    else_effects: vec![Effect::RemoveModifier {
                        id: "cw/status/hidden".into(),
                        target: Target::SelfUnit,
                        from_any_source: true,
                    }],
                }],
            )
        });
        s.max_actions = 4;
        let r = play(
            &s,
            &[
                (0, Skill, Some(PEER)),
                (0, Basic, Some(FIRST)),
                (0, Basic, Some(FIRST)),
                (0, Basic, Some(FIRST)),
            ],
        );
        let u = state(&r, PEER);
        assert!(!u.modifiers.iter().any(|m| m.id == "cw/status/hidden"));
        assert!(!state(&r, MAIN)
            .modifiers
            .iter()
            .any(|m| m.id == "jade.contract"));
        assert!(!u.modifiers.iter().any(|m| m.id == "jade.collector"));
        close(u.speed, 1.);
    }
}

#[test]
fn entry_pawn_counts_each_instance_in_consecutive_waves() {
    let mut s = setup_with_waves(1314, 0., 0, 2);
    s.mechanics.triggers.insert(
        0,
        Trigger {
            uses: 1,
            ..Trigger::new(
                PEER,
                BattleEvent::WaveStart,
                vec![damage(200000., Target::AllEnemies)],
            )
        },
    );
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.waves_cleared, 1);
    close(state(&r, MAIN).dynamic_values[&"jade.pawn".into()], 6.);
}

#[test]
fn ashveil_reserves_points_even_if_attacking_bait_would_refund_one() {
    for id in [1504, 150402] {
        let mut s = setup(id, 0., 0);
        assert_eq!(s.mechanics.ultimate_priority[&MAIN], 30);
        s.mechanics
            .auto_profiles
            .entry(PEER)
            .or_default()
            .tags
            .insert(AutoTag::AdvancedReserve);
        let auto = simulate(&s, 42).unwrap();
        assert_eq!(auto.ally_skill_points, 4);
        let manual = play(&s, &[(0, Skill, None)]);
        assert_eq!(manual.ally_skill_points, 3);
    }
}

#[test]
fn ashveil_default_basic_prefers_bait_but_manual_can_target_another_enemy() {
    let mut s = setup(150402, 0., 0);
    s.waves[0][0].stats.max_hp = 200000.;
    s.waves[0][0].initial_hp = 30000.;
    s.waves[0][1].initial_hp = 20000.;
    s.waves[0][1].stats.max_hp = 20000.;
    s.ally_skill_points.initial = 0;
    let auto = simulate(&s, 42).unwrap();
    close(state(&auto, FIRST).hp, 30000.);
    assert!(state(&auto, SECOND).hp < 20000.);
    // 只移除公共优先级时，普攻改按生命比例评分，战技仍有独立的饲饵加分。
    s.mechanics.auto_target_priorities.remove(ASHVEIL_BAIT);
    let ordinary = simulate(&s, 42).unwrap();
    assert!(state(&ordinary, FIRST).hp < 30000.);
    close(state(&ordinary, SECOND).hp, 20000.);
    let manual = play(&s, &[(0, Basic, Some(THIRD))]);
    close(state(&manual, FIRST).hp, 30000.);
    assert!(state(&manual, THIRD).hp < 100000.);
    s.ally_skill_points.initial = 3;
    let skill = simulate(&s, 42).unwrap();
    assert!(state(&skill, SECOND).hp < 20000.);
}
