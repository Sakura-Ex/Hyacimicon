//! 4.8 018 刃。固定生命上限 1000，排除暴击、抗性、幸运一击，分别核对三种形态。
use super::enemy_loss as loss;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

fn build(id: u32) -> CharacterBuild {
    super::build_at(UnitId(1), id, Some(0.))
}
fn draft(b: &CharacterBuild, row: BattleRow, n: usize) -> Scenario {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), row)],
        n,
    );
    super::add_elements(&mut s, &[Element::Wind]);
    if b.id == 1205 {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    s
}
fn scene(b: CharacterBuild, row: BattleRow, n: usize) -> Scenario {
    let mut s = draft(&b, row, n);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn pay(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 1.,
        target: Target::SelfUnit,
    }
}
fn peer(s: &mut Scenario, effects: Vec<Effect>) {
    s.allies[0].stats.speed = 250.;
    s.allies[0].actions = vec![action("peer_turn", effects)];
}

#[test]
fn automatic_hellscape_compares_health_then_retargets_the_enhanced_basic() {
    for id in [1205, 120502] {
        for (hp, after) in [(200., 2), (800., 0)] {
            let mut s = scene(build(id), Front, 3);
            s.allies[1].initial_hp = hp;
            s.ally_skill_points.initial = 1;
            assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 0);
            s.mechanics
                .auto_profiles
                .get_mut(&UnitId(1))
                .unwrap()
                .tags
                .remove(&battle_core::model::AutoTag::PreferSkill);
            let r = simulate(&s, 42).unwrap();
            assert_eq!(r.ally_skill_points, after, "{id} {hp}");
            if hp > 500. {
                s.max_actions = 2;
                let r = simulate(&s, 42).unwrap();
                assert!(loss(&r, 1) > loss(&r, 0));
                assert!(loss(&r, 2) > 0.);
            }
        }
    }
}

#[test]
fn shard_sword_scales_from_hp_and_recovers_a_point() {
    let mut s = scene(build(1205), Front, 2);
    s.allies[1].stats.attack = 12345.;
    let r = play(&s, &[(1, Basic, Some(UnitId(3)))]);
    close(loss(&r, 0), 0.);
    close(loss(&r, 1), 500.);
    close(state(&r, UnitId(1)).energy, 20.);
    close(state(&r, UnitId(1)).hp, 1000.);
    assert_eq!(r.ally_skill_points, 4);
}

#[test]
fn hellscape_keeps_the_turn_and_enhances_three_basics_only() {
    for n in 1..=4 {
        let mut s = scene(build(1205), Front, 4);
        s.max_actions = n + 1;
        let mut steps = vec![(1, Skill, None)];
        steps.extend(vec![(1, Basic, Some(UnitId(3))); n as usize]);
        let r = play(&s, &steps);
        let enhanced = f64::from(n.min(3));
        close(r.elapsed_av, f64::from(n) * 100.);
        close(state(&r, UnitId(1)).hp, 700. - 100. * enhanced);
        close(
            state(&r, UnitId(1)).energy,
            30. * enhanced + if n == 4 { 20. } else { 0. },
        );
        close(
            loss(&r, 1),
            enhanced * 1300. * 1.4 + if n == 4 { 500. } else { 0. },
        );
        close(loss(&r, 0), enhanced * 520. * 1.4);
        close(loss(&r, 2), loss(&r, 0));
        close(loss(&r, 3), 0.);
        assert_eq!(r.ally_skill_points, if n == 4 { 3 } else { 2 });
    }
}

#[test]
fn low_health_costs_stop_at_one_and_only_count_actual_loss() {
    let mut s = scene(build(1205), Front, 1);
    s.allies[1].initial_hp = 125.;
    s.max_actions = 2;
    let r = play(&s, &[(1, Skill, None), (1, Basic, Some(UnitId(2)))]);
    let u = state(&r, UnitId(1));
    close(u.hp, 1.);
    close(u.accumulated_hp_loss, 124.);
}

#[test]
fn ultimate_uses_its_own_cost_then_clears_the_ledger() {
    for (id, stars, power, rate, cost) in [
        (1205, 1, 1., 1., 500.),
        (120502, 1, 1.75 * 1.5, 1., 200.),
        (120502, 2, 2.45 * 1.5, 1.25, 200.),
        (120502, 3, 4. * 1.5, 1.8, 200.),
    ] {
        let mut b = build(id);
        b.initial_energy = Some(130.);
        b.stars = stars;
        let s = scene(b, Front, 4);
        let r = play(&s, &[(1, Ultimate, Some(UnitId(3)))]);
        let u = state(&r, UnitId(1));
        close(u.hp, 1000. - cost);
        close(u.energy, 5.);
        close(u.accumulated_hp_loss, 0.);
        close(loss(&r, 1), (1500. + 1.2 * cost) * rate * power);
        close(loss(&r, 0), (600. + 0.6 * cost) * rate * power);
        close(loss(&r, 2), loss(&r, 0));
        close(loss(&r, 3), 0.);
    }
}

#[test]
fn low_health_ultimate_sets_half_hp_without_adding_a_loss() {
    let mut b = build(1205);
    b.initial_energy = Some(130.);
    let mut s = scene(b, Front, 1);
    s.allies[1].initial_hp = 100.;
    let r = play(&s, &[(1, Ultimate, Some(UnitId(2)))]);
    close(state(&r, UnitId(1)).hp, 500.);
    close(loss(&r, 0), 1500.);
}

#[test]
fn five_separate_attacks_charge_one_follow_up_even_with_two_hits_each() {
    let mut s = scene(build(1205), Front, 2);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 600.;
    foe.actions = vec![action(
        "double",
        vec![Effect::AttackInstance {
            effects: vec![damage(40., Target::AllEnemies); 2],
        }],
    )];
    s.max_actions = 5;
    let before = simulate(&s, 42).unwrap();
    close(loss(&before, 0), 0.);
    close(state(&before, UnitId(1)).hp, 600.);
    s.max_actions = 6;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0), 1300.);
    close(loss(&r, 1), 1300.);
    close(state(&r, UnitId(1)).hp, 850.);
}

#[test]
fn front_turns_heal_and_shield_into_costs_with_a_per_effect_cap() {
    let mut s = scene(build(120502), Front, 1);
    peer(
        &mut s,
        vec![
            Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 200.,
                target: Target::AllAllies,
            },
            Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 800.,
                max_total: 900.,
                duration_turns: 3,
                target: Target::AllAllies,
            },
        ],
    );
    let r = simulate(&s, 42).unwrap();
    let u = state(&r, UnitId(1));
    close(u.shield, 0.);
    close(u.hp, 650.);
    close(u.dynamic_values[&"blade.charge".into()], 1.);
    close(state(&r, UnitId(0)).shield, 800.);
}

#[test]
fn front_converts_reduction_to_damage_without_mitigating_incoming_hits() {
    let mut s = scene(build(120502), Front, 1);
    s.allies[1].stats.damage_reduction = 0.25;
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 150.;
    foe.actions = vec![action("strike", vec![damage(120., Target::AllEnemies)])];
    let incoming = simulate(&s, 42).unwrap();
    s.waves[0][0].stats.speed = 1.;
    let r = play(&s, &[(1, Basic, Some(UnitId(2)))]);
    close(state(&incoming, UnitId(1)).hp, 880.);
    close(loss(&r, 0), 500. * 1.75 * 1.5 * 1.25);
}

#[test]
fn back_opens_at_half_and_uses_enhanced_basic_without_spending_points() {
    for (stars, power, main, near) in [
        (1, 1.75, 1.7, 0.7),
        (2, 2.45, 2.125, 0.875),
        (3, 4., 3.06, 1.26),
    ] {
        let mut b = build(120502);
        b.stars = stars;
        let s = scene(b, Back, 2);
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, UnitId(1));
        close(u.hp, 400.);
        close(
            loss(&r, 0) + loss(&r, 1),
            1000. * power * 1.5 * 1.4 * (main + near),
        );
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn back_mirrors_once_per_action_with_a_quarter_hp_ceiling() {
    for (ratio, hp) in [(0.1, 350.), (0.4, 250.)] {
        let mut s = scene(build(120502), Back, 1);
        peer(&mut s, vec![pay(ratio), pay(0.05)]);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, hp);
    }
}

#[test]
fn automatic_fixed_seed_all_forms_and_eidolons() {
    for (id, row) in [(1205, Front), (120502, Front), (120502, Back)] {
        for stars in 1..=if id == 1205 { 1 } else { 3 } {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new(UnitId(1), id);
                b.eidolons = rank;
                b.stars = stars;
                let mut s = scene(b, row, 3);
                s.max_actions = 16;
                s.allies[0].stats.speed = 110.;
                s.allies[0].actions = vec![action("pay", vec![pay(0.12)])];
                for foe in &mut s.waves[0] {
                    foe.initial_hp = 1e7;
                    foe.stats.max_hp = 1e7;
                }
                let r = simulate(&s, 42).unwrap();
                assert!(
                    state(&r, UnitId(2)).hp + state(&r, UnitId(3)).hp + state(&r, UnitId(4)).hp
                        < 3e7,
                    "{id} {row:?} E{rank} {stars}"
                );
                assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 42).unwrap()));
            }
        }
    }
}

#[test]
fn first_eidolon_adds_lost_hp_to_the_primary_target_only() {
    let mut b = build(1205);
    b.eidolons = 1;
    let mut s = scene(b, Front, 2);
    s.max_actions = 2;
    let r = play(&s, &[(1, Skill, None), (1, Basic, Some(UnitId(2)))]);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 400.);
    close(loss(&r, 0), (1300. + 1.5 * 400.) * 1.4);
    close(loss(&r, 1), 520. * 1.4);
}

#[test]
fn technique_pays_once_and_hits_every_enemy_before_the_first_turn() {
    let mut b = build(1205);
    b.technique = true;
    let mut s = scene(b, Front, 3);
    s.max_av = 1.;
    let r = simulate(&s, 42).unwrap();
    for i in 0..3 {
        close(loss(&r, i), 400.);
    }
    close(state(&r, UnitId(1)).hp, 800.);
    close(state(&r, UnitId(1)).accumulated_hp_loss, 200.);
}

#[test]
fn healing_trace_feeds_the_ultimate_without_lowering_current_hp() {
    let mut b = build(1205);
    b.traces.b2 = true;
    b.initial_energy = Some(130.);
    let mut s = scene(b, Front, 1);
    s.allies[1].initial_hp = 200.;
    peer(
        &mut s,
        vec![Effect::Heal {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            target: Target::AllAllies,
        }],
    );
    let r = play(&s, &[(0, Basic, None)]);
    close(state(&r, UnitId(1)).hp, 320.);
    s.max_actions = 2;
    let r = play(&s, &[(0, Basic, None), (1, Ultimate, Some(UnitId(2)))]);
    close(loss(&r, 0), 1500. + 1.2 * 30.);
    close(state(&r, UnitId(1)).hp, 500.);
}

#[test]
fn back_recovery_waits_for_the_action_end_and_is_not_a_heal() {
    for locked in [false, true] {
        let mut s = scene(build(120502), Back, 1);
        let mut effects = vec![pay(0.6), pay(0.1)];
        if locked {
            effects.insert(
                0,
                restrict_turn(&mut s, "lock", Permission::Action, Target::SelfUnit, None),
            );
        }
        s.mechanics.register_trigger(Trigger {
            subject: Some(EventId::Unit(UnitId(0))),
            ..Trigger::new(UnitId(1), BattleEvent::ActionEnd, effects)
        });
        s.mechanics.register_trigger(Trigger {
            subject: Some(EventId::Unit(UnitId(1))),
            ..Trigger::new(
                UnitId(1),
                BattleEvent::Heal,
                vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
            )
        });
        peer(&mut s, vec![]);
        s.max_actions = 1;
        let r = simulate(&s, 42).unwrap();
        let blade = state(&r, UnitId(1));
        // 开场先扣 500，第一次耗血停在 1。第二次耗血尚未回满，无生命可再扣。
        close(blade.accumulated_hp_loss, 999.);
        close(blade.hp, 1000.);
        close(
            blade.dynamic_values[&"blade.back.pending_ultimate".into()],
            1.,
        );
        close(blade.energy, 0.);
        assert_eq!(r.actions, 1);
    }
}

#[test]
fn back_low_hp_recovers_then_uses_a_free_ultimate_and_resets_loss() {
    for energy in [0., 130.] {
        let mut b = build(120502);
        b.initial_energy = Some(energy);
        let mut s = scene(b, Back, 1);
        peer(&mut s, vec![pay(0.25)]);
        s.allies[0].stats.speed = 500.;
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, UnitId(1));
        close(u.hp, 1000.);
        close(u.accumulated_hp_loss, 0.);
        close(loss(&r, 0), (2000. + 1.6 * 1000.) * 1.75 * 1.5 * 1.5);
        close(u.energy, energy);
    }
}

#[test]
fn front_wave_start_rechecks_low_hp_before_an_ally_moves() {
    for (hp, expected) in [(10.1, 900.), (10.2, 10.2)] {
        let mut s = scene(build(120502), Front, 1);
        s.allies[1].initial_hp = hp;
        peer(&mut s, vec![damage(1., Target::AllEnemies)]);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, expected);
    }
}

#[test]
fn front_takes_the_full_hit_before_it_spends_a_free_recovery_attack() {
    let mut s = scene(build(120502), Front, 1);
    s.allies[1].stats.damage_reduction = 0.5;
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 200.;
    foe.actions = vec![action("fatal", vec![damage(999., Target::AllEnemies)])];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    let u = state(&r, UnitId(1));
    close(u.hp, 900.);
    close(u.dynamic_values[&"blade.extra_remaining".into()], 1.);
    close(u.dynamic_values[&"blade.charge".into()], 1.);
    close(loss(&r, 0), 1300. * 1.3 * 1.75 * 1.5 * 1.6);
}

#[test]
fn combined_reductions_convert_once_and_leave_team_defense_in_place() {
    let mut s = scene(build(120502), Front, 1);
    for i in 0..2 {
        s.allies[i].stats.damage_reduction = 0.25;
        s.mechanics.currency_wars[i].reductions = vec![0.2];
    }
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 150.;
    foe.actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
    let incoming = simulate(&s, 42).unwrap();
    s.waves[0][0].stats.speed = 1.;
    let r = play(&s, &[(1, Basic, Some(UnitId(2)))]);
    close(state(&incoming, UnitId(1)).hp, 900.);
    close(state(&incoming, UnitId(0)).hp, 940.);
    close(loss(&r, 0), 500. * 1.75 * 1.5 * 1.4);
}

#[test]
fn free_ultimate_request_neither_spends_energy_nor_requires_a_full_bar() {
    let mut s = quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 1);
    let mut ult = action("ult", vec![damage(55., Target::AllEnemies)]);
    ult.kind = Ultimate;
    ult.energy_cost = 100.;
    ult.sp_cost = 2;
    s.allies[0].actions.push(ult);
    s.allies[0].initial_energy = 12.;
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Request {
            kind: RequestKind::FreeUltimate,
            action: Some("ult".into()),
            target: Target::SelfUnit,
        }],
    });
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0), 55.);
    close(state(&r, UnitId(0)).energy, 12.);
    close(r.elapsed_av, 0.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn sixth_eidolon_launches_after_four_hits_with_extra_damage() {
    let mut b = build(1205);
    b.eidolons = 6;
    b.traces.b3 = true;
    let mut s = scene(b, Front, 1);
    let foe = &mut s.waves[0][0];
    foe.stats.speed = 500.;
    foe.actions = vec![action("tap", vec![damage(10., Target::AllEnemies)])];
    s.max_actions = 5;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, 0), (1430. + 500.) * 1.2);
    close(r.elapsed_av, 80.);
    close(state(&r, UnitId(1)).hp, 1000.);
}

#[test]
fn skill_returns_to_the_same_decision_without_starting_another_turn() {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
    };
    for extra in [false, true] {
        let mut s = scene(build(1205), Front, 1);
        s.max_actions = 2;
        if extra {
            s.mechanics.triggers.push(Trigger {
                owner: EventId::Unit(UnitId(1)),
                event: BattleEvent::BattleStart,
                subject: None,
                action: None,
                uses: 1,
                expires_on: None,
                duration: 0,
                effects: vec![Effect::Request {
                    kind: RequestKind::ExtraTurn,
                    action: None,
                    target: Target::SelfUnit,
                }],
            });
        }
        s.mechanics.triggers.push(Trigger {
            owner: EventId::Unit(UnitId(1)),
            event: BattleEvent::ExtraTurnStart,
            subject: Some(EventId::Unit(UnitId(1))),
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![damage(11., Target::AllEnemies)],
        });
        let mut session = BattleSession::new(&s, 42).unwrap();
        let point = if extra {
            DecisionPoint::ExtraTurn
        } else {
            DecisionPoint::NormalTurn
        };
        for kind in [Skill, Basic] {
            let d = loop {
                let BattleStep::Decision(d) = session.advance().unwrap() else {
                    panic!("expected {kind:?}")
                };
                if d.point != DecisionPoint::Insert {
                    break d.clone();
                }
                let id = d.id;
                session.submit(id, None).unwrap();
            };
            assert_eq!(d.point, point);
            let id = d.id;
            let action_kind = |i: usize| s.allies[1].actions[i].kind;
            if kind == Basic {
                assert!(!d.legal.iter().any(|op| action_kind(op.action) == Skill));
            }
            let op = d
                .legal
                .iter()
                .find(|op| op.actor == 1 && action_kind(op.action) == kind)
                .unwrap()
                .clone();
            session.submit(id, Some(op)).unwrap();
        }
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let r = session.into_result().unwrap();
        close(loss(&r, 0), 1820. + if extra { 11. } else { 0. });
        close(r.elapsed_av, if extra { 0. } else { 100. });
    }
}

#[test]
fn first_trace_keeps_half_the_capped_loss_after_ultimate() {
    let mut b = build(1205);
    b.traces.b1 = true;
    b.initial_energy = Some(130.);
    let s = scene(b, Front, 1);
    let r = play(&s, &[(1, Ultimate, Some(UnitId(2)))]);
    close(
        state(&r, UnitId(1)).dynamic_values[&"blade.loss".into()],
        250.,
    );
    close(state(&r, UnitId(1)).accumulated_hp_loss, 0.);
}

#[test]
fn back_ultimate_requires_the_health_trigger_even_at_full_energy() {
    let mut b = build(120502);
    b.initial_energy = Some(130.);
    let s = scene(b, Back, 1);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 400.);
    close(loss(&r, 0), 1700. * 1.75 * 1.5 * 1.4);
}

#[test]
fn ready_ultimate_can_interrupt_hellscape_then_resume_enhanced_basic() {
    let mut b = build(1205);
    b.initial_energy = Some(130.);
    let mut s = scene(b, Front, 1);
    s.max_actions = 3;
    let r = play(
        &s,
        &[
            (1, Skill, None),
            (1, Ultimate, Some(UnitId(2))),
            (1, Basic, Some(UnitId(2))),
        ],
    );
    close(r.elapsed_av, 100.);
    close(state(&r, UnitId(1)).hp, 400.);
    close(state(&r, UnitId(1)).energy, 35.);
    close(loss(&r, 0), (1500. + 1.2 * 500. + 1300.) * 1.4);
}

#[test]
fn fourth_rank_triggers_when_hp_reaches_half_from_above() {
    let mut b = build(1205);
    b.eidolons = 4;
    b.initial_energy = Some(130.);
    let s = scene(b, Front, 1);
    let r = play(&s, &[(1, Ultimate, Some(UnitId(2)))]);
    close(state(&r, UnitId(1)).max_hp, 1200.);
}

#[test]
fn front_charged_attack_after_five_actions_costs_hp_and_cannot_charge_itself() {
    let mut b = build(120502);
    b.traces.b3 = true;
    let mut s = scene(b, Front, 1);
    s.waves[0][0].stats.speed = 600.;
    s.waves[0][0].actions = vec![action("multi", vec![damage(5., Target::AllEnemies); 3])];
    s.max_actions = 6;
    let r = simulate(&s, 42).unwrap();
    let u = state(&r, UnitId(1));
    close(u.hp, 825.);
    close(u.dynamic_values[&"blade.charge".into()], 0.);
    close(loss(&r, 0), 1300. * 1.75 * 1.5 * 1.2);
}

#[test]
fn back_charge_counts_entry_and_four_enhanced_basics_then_follows_before_another_turn() {
    let mut s = scene(build(120502), Back, 1);
    s.max_actions = 5;
    let r = simulate(&s, 42).unwrap();
    let u = state(&r, UnitId(1));
    // 四次普攻后剩 100 生命，追击先耗血至 1。三段伤害结束后才回满并获得增伤。
    close(u.hp, 1000.);
    close(loss(&r, 0), (4. * 1700. + 1800.) * 1.4 * 1.75 * 1.5);
    assert!(u.modifiers.iter().any(|m| m.id == "blade.back.revive"));
    close(u.dynamic_values[&"blade.back.pending_ultimate".into()], 1.);
    close(u.dynamic_values[&"blade.charge".into()], 0.);
    close(r.elapsed_av, 250.);
}

#[test]
fn front_rechecks_full_charge_without_interrupting_an_open_turn() {
    for control in [false, true] {
        let mut b = build(120502);
        b.traces.b3 = true;
        let mut s = scene(b, Front, 1);
        s.max_av = 85.;
        s.max_actions = 20;
        s.allies[1].initial_hp = 800.;
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(1))
            .unwrap()
            .insert("blade.charge".into(), 4.);
        s.waves[0][0].stats.speed = 500.;
        s.waves[0][0].actions = vec![action("multi", vec![damage(5., Target::AllEnemies)])];
        if control {
            let mut lock = s.register_restraint().unwrap();
            if let Effect::AddModifier { target, .. } = &mut lock {
                *target = Target::EnemyLowestHp;
            }
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                subject: Some(EventId::Unit(UnitId(2))),
                ..Trigger::new(UnitId(2), BattleEvent::ActionEnd, vec![lock])
            });
            s.mechanics.register_trigger(Trigger {
                subject: Some(EventId::Unit(UnitId(2))),
                ..Trigger::new(
                    UnitId(0),
                    BattleEvent::TurnStart,
                    vec![Effect::RemoveModifier {
                        id: "cw/status/restraint".into(),
                        from_any_source: true,
                        target: Target::ParticipantRoster,
                    }],
                )
            });
        }
        let r = simulate(&s, 42).unwrap();
        // 第二次敌方回合开始时解控。已开始的自然回合先执行，追击随后消费满层。
        assert_eq!(r.actions, 5);
        close(
            state(&r, UnitId(1)).dynamic_values[&"blade.charge".into()],
            if control { 2. } else { 3. },
        );
        close(loss(&r, 0), 4095.);
    }
}

#[test]
fn front_waits_for_the_last_restriction_then_follows_without_another_hit() {
    use battle_core::modifiers::{Lifetime, Property, TickUnit};
    let mut b = build(120502);
    b.eidolons = 6;
    let mut s = scene(b, Front, 1);
    s.max_av = 45.;
    s.max_actions = 10;
    s.allies[1].initial_hp = 800.;
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(1))
        .unwrap()
        .insert("blade.charge".into(), 3.);
    s.waves[0][0].stats.speed = 333.;
    s.waves[0][0].actions = vec![action("hit", vec![damage(5., Target::AllEnemies)])];
    let mut lock = s.register_restraint().unwrap();
    if let Effect::AddModifier { target, .. } = &mut lock {
        *target = Target::EnemyLowestHp;
    }
    let mut silence = s.mechanics.modifier_definitions["cw/status/restraint"].clone();
    silence.properties.truncate(1);
    silence.properties[0].property = Property::Restrict(Permission::FollowUp);
    silence.lifetime = None;
    s.mechanics
        .modifier_definitions
        .insert("block_follow".into(), silence);
    let mut block = lock.clone();
    if let Effect::AddModifier { id, target, .. } = &mut block {
        *target = Target::AllyLowestHp;
        *id = "block_follow".into();
    }
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(EventId::Unit(UnitId(2))),
        ..Trigger::new(UnitId(0), BattleEvent::ActionEnd, vec![block])
    });
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(EventId::Unit(UnitId(2))),
        ..Trigger::new(UnitId(2), BattleEvent::ActionEnd, vec![lock])
    });
    peer(
        &mut s,
        vec![Effect::RemoveModifier {
            id: "cw/status/restraint".into(),
            from_any_source: true,
            target: Target::ParticipantRoster,
        }],
    );
    let blocked = simulate(&s, 42).unwrap();
    assert_eq!(blocked.actions, 2);
    close(loss(&blocked, 0), 0.);
    close(
        state(&blocked, UnitId(1)).dynamic_values[&"blade.charge".into()],
        4.,
    );
    // 第二份限制在敌方回合结束后仍生效，到队友行动结束时才解除。
    s.mechanics
        .modifier_definitions
        .get_mut("block_follow")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Source,
        ticks: 1,
    });
    let recovered = simulate(&s, 42).unwrap();
    assert_eq!(recovered.actions, 3);
    close(
        state(&recovered, UnitId(1)).dynamic_values[&"blade.charge".into()],
        0.,
    );
    assert!(loss(&recovered, 0) > 0.);

    // 解控时唯一敌人仍不可选，等其第二回合结束后再兑现。避免后续再次上控。
    let mut hidden = s.mechanics.modifier_definitions["block_follow"].clone();
    hidden.properties[0].property = Property::Restrict(Permission::Target);
    hidden.lifetime = Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Owner,
        ticks: 2,
    });
    s.mechanics
        .modifier_definitions
        .insert("hidden".into(), hidden);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(EventId::Unit(UnitId(2))),
        ..Trigger::new(
            UnitId(2),
            BattleEvent::ActionEnd,
            vec![Effect::AddModifier {
                id: "hidden".into(),
                target: Target::SelfUnit,
                stacks: battle_core::expression::Expression::Constant { value: 1. },
            }],
        )
    });
    let waiting = simulate(&s, 42).unwrap();
    assert_eq!(waiting.actions, 2);
    close(
        state(&waiting, UnitId(1)).dynamic_values[&"blade.charge".into()],
        4.,
    );
    s.max_av = 65.;
    let visible = simulate(&s, 42).unwrap();
    assert_eq!(visible.actions, 4);
    close(
        state(&visible, UnitId(1)).dynamic_values[&"blade.charge".into()],
        0.,
    );
    assert!(loss(&visible, 0) > 0.);
}

#[test]
fn back_charge_resumes_after_unlock_before_the_next_turn() {
    let mut s = scene(build(120502), Back, 1);
    // 开场和队友耗血的镜像各贡献一点，合计满五点。
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(1))
        .unwrap()
        .insert("blade.charge".into(), 3.);
    peer(&mut s, vec![pay(0.1)]);
    s.max_av = 41.;
    s.max_actions = 5;
    super::block_follow_until(&mut s, UnitId(1), BattleEvent::BattleStart, None, UnitId(0));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(
        state(&r, UnitId(1)).dynamic_values[&"blade.charge".into()],
        0.,
    );
    assert!(loss(&r, 0) > 0.);
}

#[test]
fn back_free_ultimate_precedes_the_charged_attack_when_targets_return() {
    for early in [false, true] {
        let mut s = scene(build(120502), Back, 1);
        s.allies[1].initial_hp = 750.;
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(1))
            .unwrap()
            .insert("blade.charge".into(), 3.);
        let hide = restrict_turn(
            &mut s,
            "hidden",
            Permission::Target,
            Target::AllEnemies,
            None,
        );
        peer(&mut s, vec![hide, pay(0.25)]);
        let show = Trigger {
            subject: Some(EventId::Unit(UnitId(0))),
            ..Trigger::new(
                UnitId(0),
                BattleEvent::ActionEnd,
                vec![Effect::RevokeModifier {
                    id: "cw/status/hidden".into(),
                }],
            )
        };
        if early {
            s.mechanics.triggers.insert(0, show);
        } else {
            s.mechanics.register_trigger(show);
        }
        // 先用开场和镜像合计的 750 点失血开大，再把追击的 100 点耗血留给下一次。
        s.max_av = 41.;
        for limit in [2, 5] {
            s.max_actions = limit;
            let r = simulate(&s, 42).unwrap();
            let blade = state(&r, UnitId(1));
            close(
                blade.dynamic_values[&"blade.back.pending_ultimate".into()],
                0.,
            );
            if limit == 2 {
                close(loss(&r, 0), (2000. + 1.6 * 750.) * 1.75 * 1.5 * 1.5);
                close(blade.dynamic_values[&"blade.charge".into()], 5.);
                close(blade.accumulated_hp_loss, 0.);
            } else {
                assert_eq!(r.actions, 3);
                close(blade.dynamic_values[&"blade.charge".into()], 0.);
                close(blade.accumulated_hp_loss, 100.);
                close(blade.hp, 900.);
            }
        }
    }
}

#[test]
fn hellscape_branch_keeps_loss_and_charge_on_the_original_instance() {
    use battle_core::engine::BattleSession;
    let mut s = scene(build(1205), Front, 1);
    let owner = UnitId(1);
    let values = s.mechanics.dynamic_values.get_mut(&owner).unwrap();
    values.insert("blade.loss".into(), 25.);
    values.insert("blade.charge".into(), 1.);
    s.mechanics
        .dynamic_values
        .entry(UnitId(0))
        .or_default()
        .insert("blade.loss".into(), 71.);
    let mut parent = BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut parent);
    let child = parent.fork().unwrap();
    let skill = super::play_steps(&s, child, &[(1, Skill, None)]);
    let basic = super::play_steps(&s, parent, &[(1, Basic, Some(UnitId(2)))]);
    for (result, loss, charge) in [(&skill, 325., 2.), (&basic, 25., 1.)] {
        let values = &state(result, owner).dynamic_values;
        close(values[&"blade.loss".into()], loss);
        close(values[&"blade.charge".into()], charge);
        close(
            state(result, UnitId(0)).dynamic_values[&"blade.loss".into()],
            71.,
        );
    }
}
