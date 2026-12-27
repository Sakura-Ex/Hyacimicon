//! 强化版卡芙卡和货币战争 S2 前台。固定攻击 10，关闭暴击与幸运一击。
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession},
    model::*,
};

const KAFKA: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FIRST_FOE: UnitId = UnitId(2);
const SECOND_FOE: UnitId = UnitId(3);
const THIRD_FOE: UnitId = UnitId(4);
const FOURTH_FOE: UnitId = UnitId(5);

fn build(id: u32) -> CharacterBuild {
    let mut b = CharacterBuild::new(KAFKA, id);
    b.initial_energy = Some(0.);
    b.traces = Traces {
        b1: false,
        b2: false,
        b3: false,
    };
    b
}

fn scene(b: CharacterBuild, n: usize) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(KAFKA, 100.), BattleRow::Front),
            (unit(ALLY, 1.), BattleRow::Front),
        ],
        n,
    );
    if b.id == 1005 {
        s.mechanics.currency_wars.clear();
    }
    for foe in &mut s.waves[0] {
        foe.stats.max_hp = 1e6;
        foe.initial_hp = 1e6;
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}

fn cast(s: &Scenario, kind: ActionKind, primary: Option<UnitId>) -> BattleResult {
    super::play_steps(
        s,
        battle_core::engine::BattleSession::new(s, 42).unwrap(),
        &[(0, kind, primary)],
    )
}

fn ally_hit(s: &mut Scenario, speed: f64) {
    s.allies[1].stats.speed = speed;
    s.allies[1].actions = vec![action(
        "strike",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(1., Target::AbilityTarget),
                damage(2., Target::AbilityTarget),
            ],
        }],
    )];
}

#[test]
fn basic_and_skill_respect_manual_targets_and_resource_costs() {
    let mut s = scene(build(1005), 4);
    let r = cast(&s, ActionKind::Basic, Some(FOURTH_FOE));
    close(state(&r, FOURTH_FOE).hp, 1e6 - 9.);
    close(state(&r, KAFKA).energy, 20.);
    assert_eq!(r.ally_skill_points, 1);
    s.ally_skill_points.initial = 1;
    let r = cast(&s, ActionKind::Skill, Some(THIRD_FOE));
    close(state(&r, KAFKA).energy, 30.);
    assert_eq!(r.ally_skill_points, 0);
    for (id, loss) in [
        (FIRST_FOE, 0.),
        (SECOND_FOE, 5.25),
        (THIRD_FOE, 14.),
        (FOURTH_FOE, 5.25),
    ] {
        close(state(&r, id).hp, 1e6 - loss);
    }
}

#[test]
fn ultimate_applies_and_detonates_its_new_shock_once_per_target() {
    for (level, direct, shock, ratio) in [
        (1, 4.8, 11.6, 1.),
        (8, 7.2, 22.475, 1.15),
        (10, 8., 29., 1.2),
    ] {
        let mut b = build(1005);
        b.initial_energy = Some(120.);
        b.levels.ultimate = level;
        let s = scene(b, 2);
        let r = cast(&s, ActionKind::Ultimate, None);
        for id in [FIRST_FOE, SECOND_FOE] {
            close(1e6 - state(&r, id).hp, direct + shock * ratio);
            assert!(state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.remaining_ticks == Some(2)));
        }
        close(state(&r, KAFKA).energy, 5.);
    }
}

#[test]
fn base_follow_up_is_single_target_and_two_charges_do_not_refresh_on_ally_turns() {
    let mut s = scene(build(1005), 2);
    ally_hit(&mut s, 400.);
    s.waves[0][1].initial_hp = 90000.;
    for (n, attacks, follows) in [(1, 1., 0.), (2, 1., 1.), (4, 2., 2.), (5, 3., 2.)] {
        s.max_actions = n;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, KAFKA).energy, 10. * follows);
        close(
            state(&r, SECOND_FOE).hp,
            90000. - 3. * attacks - 11.55 * follows,
        );
        close(state(&r, FIRST_FOE).hp, 1e6);
    }
}

#[test]
fn trace_three_detonates_the_new_shock_on_follow_up() {
    let mut b = build(1005);
    b.traces.b3 = true;
    let mut s = scene(b, 1);
    ally_hit(&mut s, 400.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, FIRST_FOE).hp, 1e6 - 3. - 11.55 - 22.475 * 0.8);
}

fn control_scene(stars: u8, n: usize) -> Scenario {
    let mut b = build(100502);
    b.stars = stars;
    let mut s = scene(b, n);
    for foe in &mut s.waves[0] {
        foe.actions = vec![action("original", vec![damage(70., Target::AllEnemies)])];
    }
    s
}

#[test]
fn mutual_control_acts_immediately_and_uses_kafkas_panel_and_highest_absolute_hp() {
    for (stars, power, mult) in [(1, 2., 8.), (2, 3.2, 10.), (3, 200., 80.)] {
        let mut s = control_scene(stars, 3);
        s.mechanics
            .mind_control_resistant
            .extend([SECOND_FOE, THIRD_FOE]);
        s.waves[0][0].stats.attack = 999.;
        s.waves[0][0].initial_hp = 400000.;
        s.waves[0][1].initial_hp = 900000.;
        s.waves[0][2].stats.max_hp = 500000.;
        s.waves[0][2].initial_hp = 500000.;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 0.);
        close(state(&r, KAFKA).hp, 1000.);
        close(state(&r, SECOND_FOE).hp, 900000. - 10. * mult * power * 5.);
        close(state(&r, THIRD_FOE).hp, 500000.);
        assert!(state(&r, FIRST_FOE)
            .modifiers
            .iter()
            .any(|m| m.id == KAFKA_MIND_CONTROL));
    }
}

#[test]
fn resistant_enemy_takes_self_damage_on_turn_start_then_uses_its_own_action() {
    let mut s = control_scene(1, 1);
    s.mechanics.mind_control_resistant.insert(FIRST_FOE);
    s.waves[0][0].stats.speed = 200.;
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 50.);
    close(state(&r, FIRST_FOE).hp, 1e6 - 800.);
    close(state(&r, KAFKA).hp, 930.);
    assert!(state(&r, FIRST_FOE)
        .modifiers
        .iter()
        .any(|m| m.id == KAFKA_MIND_BOMB));
}

#[test]
fn front_follow_up_uses_both_talent_level_and_star_and_rolls_shock_per_enemy() {
    use battle_core::modifiers::Property;
    for (stars, level, power, ratio) in [
        (1, 1, 2., 1.5),
        (1, 8, 2., 2.625),
        (2, 10, 3.2, 3.75),
        (3, 10, 200., 30.),
    ] {
        let mut b = build(100502);
        b.stars = stars;
        b.levels.talent = level;
        let mut s = scene(b, 2);
        s.mechanics
            .mind_control_excluded
            .extend([FIRST_FOE, SECOND_FOE]);
        ally_hit(&mut s, 400.);
        s.waves[0][0].initial_hp = 900000.;
        let resist = timed_status(
            &mut s,
            "resist",
            StatusKind::Buff,
            3,
            &[Property::EffectRes],
            None,
            Target::AbilityTarget,
        )
        .unwrap();
        s.allies[1].actions[0].effects.insert(0, resist);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        let loss = 10. * power * 5. * ratio;
        close(state(&r, FIRST_FOE).hp, 900000. - 3. - loss);
        close(state(&r, SECOND_FOE).hp, 1e6 - loss);
        close(state(&r, KAFKA).energy, 10.);
        let from_k = |id| {
            state(&r, id)
                .modifiers
                .iter()
                .filter(|m| m.source == EventId::Unit(KAFKA) && m.remaining_ticks == Some(2))
                .count()
        };
        assert_eq!(from_k(FIRST_FOE), 0);
        assert_eq!(from_k(SECOND_FOE), 1);
    }
}

#[test]
fn technique_shock_and_skill_blast_detonate_with_separate_ratios() {
    let mut b = build(1005);
    b.technique = true;
    let mut s = scene(b, 4);
    s.ally_skill_points.initial = 1;
    let r = cast(&s, ActionKind::Skill, Some(SECOND_FOE));
    for (id, direct, ratio) in [
        (FIRST_FOE, 5.25, 0.475),
        (SECOND_FOE, 14., 0.7125),
        (THIRD_FOE, 5.25, 0.475),
        (FOURTH_FOE, 0., 0.),
    ] {
        close(state(&r, id).hp, 1e6 - 5. - direct - 22.475 * ratio);
    }
}

#[test]
fn shocked_enemy_rewards_a_real_kill_and_not_a_phase_change() {
    let mut b = build(1005);
    b.technique = true;
    b.traces.b2 = true;
    let mut s = scene(b, 1);
    s.waves[0][0].initial_hp = 10.;
    let r = cast(&s, ActionKind::Basic, Some(FIRST_FOE));
    close(state(&r, KAFKA).energy, 25.);
    s.mechanics.enemy_phases.insert(
        FIRST_FOE,
        vec![EnemyPhase {
            max_hp: 1000.,
            ..Default::default()
        }],
    );
    let r = cast(&s, ActionKind::Basic, Some(FIRST_FOE));
    close(state(&r, KAFKA).energy, 20.);
    assert_eq!(state(&r, FIRST_FOE).phase, 2);
}

fn opening(s: &mut Scenario, owner: UnitId, effect: Effect) {
    s.mechanics.triggers.push(Trigger {
        owner: owner.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![effect],
        expires_on: None,
        duration: 0,
    });
}

fn ally_dot(s: &mut Scenario) {
    use battle_core::{elements::Element, modifiers::Property};
    super::add_elements(s, &[Element::Wind]);
    s.allies[1].stats.attack = 17.;
    let wind = timed_status(
        s,
        "wind",
        StatusKind::Debuff,
        3,
        &[Property::Dot(Element::Wind)],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/wind")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .event = BattleEvent::NormalTurnStartEnd;
    opening(s, ALLY, wind);
}

#[test]
fn control_detonation_preserves_a_different_sources_damage_and_duration() {
    for (stars, instant, ratio) in [(1, 800., 4.), (2, 1600., 5.), (3, 800000., 10.)] {
        let mut s = control_scene(stars, 2);
        s.mechanics.mind_control_resistant.insert(SECOND_FOE);
        ally_dot(&mut s);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, SECOND_FOE).hp, 1e6 - instant - 17. * ratio);
        let w = state(&r, SECOND_FOE)
            .modifiers
            .iter()
            .find(|m| m.source == EventId::Unit(ALLY))
            .unwrap();
        assert_eq!(w.remaining_ticks, Some(3));
    }
}

#[test]
fn effect_hit_trace_checks_each_recipients_threshold() {
    use battle_core::{expression::Expression, modifiers::Property};
    for (hit, expected) in [(0.749, 9.), (0.75, 18.)] {
        let mut b = build(1005);
        b.traces.b1 = true;
        let mut s = scene(b, 1);
        let effect = timed_status(
            &mut s,
            "accuracy",
            StatusKind::Buff,
            3,
            &[Property::EffectHit],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        s.mechanics
            .modifier_definitions
            .get_mut("cw/status/accuracy")
            .unwrap()
            .properties[0]
            .value = Expression::Constant { value: hit };
        opening(&mut s, KAFKA, effect);
        let r = cast(&s, ActionKind::Basic, Some(FIRST_FOE));
        close(state(&r, FIRST_FOE).hp, 1e6 - expected);
    }
}

#[test]
fn enhanced_ranks_raise_levels_apply_dot_bonus_and_regenerate_only_on_own_shock() {
    for (rank, base, shock, ratio, regen) in [
        (0, 7.2, 22.475, 1.15, 5.),
        (2, 7.2, 22.475, 1.15, 5.),
        (4, 7.2, 22.475, 1.15, 7.),
        (5, 8., 29., 1.2, 7.),
        (6, 8., 44.6, 1.2, 7.),
    ] {
        let mut b = build(1005);
        b.eidolons = rank;
        b.initial_energy = Some(120.);
        let mut s = scene(b, 1);
        s.waves[0][0].initial_hp = 10000.;
        ally_dot(&mut s);
        let r = cast(&s, ActionKind::Ultimate, None);
        let target = state(&r, FIRST_FOE);
        let bonus = if rank >= 2 { 1.33 } else { 1. };
        close(
            target.hp,
            10000. - base - (shock + 17.) * ratio * bonus * if rank >= 1 { 1.3 } else { 1. },
        );
        close(state(&r, KAFKA).energy, regen);
        assert!(target
            .modifiers
            .iter()
            .any(|m| m.source == EventId::Unit(KAFKA)
                && m.remaining_ticks == Some(if rank == 6 { 3 } else { 2 })));
    }
}

#[test]
fn first_eidolon_makes_only_dot_damage_vulnerable() {
    let mut b = build(1005);
    b.eidolons = 1;
    b.traces.b3 = true;
    let mut s = scene(b, 1);
    ally_hit(&mut s, 400.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, FIRST_FOE).hp,
        1e6 - 3. - 11.55 - 22.475 * 0.8 * 1.3,
    );
}

#[test]
fn third_eidolon_adds_one_basic_level_and_two_skill_levels() {
    let mut b = build(1005);
    b.eidolons = 3;
    let mut s = scene(b, 2);
    s.ally_skill_points.initial = 1;
    let r = cast(&s, ActionKind::Basic, Some(FIRST_FOE));
    close(state(&r, FIRST_FOE).hp, 1e6 - 10.);
    let r = cast(&s, ActionKind::Skill, Some(FIRST_FOE));
    close(state(&r, FIRST_FOE).hp, 1e6 - 16.);
    close(state(&r, SECOND_FOE).hp, 1e6 - 6.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn assembled_control_battles_replay_without_account_data() {
    let mut b = CharacterBuild::new(KAFKA, 100502);
    b.eidolons = 6;
    b.technique = true;
    let mut s = scene(b, 3);
    ally_hit(&mut s, 220.);
    s.max_actions = 15;
    let bytes = serde_json::to_vec(&s).unwrap();
    let copy = battle_core::diagnostics::ScenarioFile::from_slice(&bytes).unwrap();
    for seed in [1, 42, 123] {
        let run = |scene| serde_json::to_value(simulate(scene, seed).unwrap()).unwrap();
        assert_eq!(run(&s), run(&copy.battle));
    }
}

#[test]
fn mind_control_prevents_an_enemy_ultimate_and_replaces_the_normal_action_twice() {
    let mut s = control_scene(1, 2);
    s.mechanics.mind_control_resistant.insert(SECOND_FOE);
    s.waves[0][0].initial_energy = 100.;
    s.waves[0][0].stats.speed = 220.;
    s.waves[0][0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("ult", vec![damage(500., Target::AllEnemies)])
    });
    for n in 1..=3 {
        s.max_actions = n;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, KAFKA).hp, 1000.);
        close(state(&r, FIRST_FOE).energy, 100.);
        close(state(&r, SECOND_FOE).hp, 1e6 - f64::from(n) * 800.);
        close(r.elapsed_av, if n == 1 { 0. } else { 10000. / 220. });
    }
}

#[test]
fn a_lone_controllable_enemy_takes_just_one_self_hit_and_cannot_cast_its_original_attack() {
    let s = control_scene(1, 1);
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 0.);
    close(state(&r, FIRST_FOE).hp, 1e6 - 800.);
    close(state(&r, KAFKA).hp, 1000.);
    assert_eq!(r.actions, 1);
}

#[test]
fn control_is_reacquired_when_a_reserve_enters_after_its_predecessor_dies() {
    let mut s = control_scene(1, 2);
    s.mechanics.queue_capacity = Some(1);
    s.waves[0][0].initial_hp = 100.;
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, FIRST_FOE).alive);
    close(state(&r, SECOND_FOE).hp, 1e6 - 800.);
    close(r.elapsed_av, 0.);
}

#[test]
fn forced_boss_phase_is_resolved_before_the_next_control_action() {
    let mut s = control_scene(1, 2);
    s.mechanics.mind_control_resistant.insert(SECOND_FOE);
    s.mechanics.mind_control_hits.insert(FIRST_FOE, 4);
    ally_dot(&mut s);
    s.waves[0][1].initial_hp = 250.;
    s.mechanics.enemy_phases.insert(
        SECOND_FOE,
        vec![EnemyPhase {
            max_hp: 1500.,
            ..Default::default()
        }],
    );
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, SECOND_FOE).phase, 2);
    close(state(&r, SECOND_FOE).hp, 1500.);
    assert_eq!(r.waves_cleared, 0);
    close(r.elapsed_av, 0.);
}

#[test]
fn natural_turn_and_trace_ultimate_each_restore_one_charge() {
    for trace in [true, false] {
        let mut b = build(1005);
        b.traces.b3 = trace;
        b.initial_energy = Some(100.);
        let mut s = scene(b, 1);
        ally_hit(&mut s, 280.);
        s.max_actions = 5;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, KAFKA).energy, 5.);
        close(
            state(&r, KAFKA).dynamic_values[&KAFKA_CHARGE.into()],
            if trace { 1. } else { 0. },
        );
        s.max_actions = 7;
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, KAFKA).dynamic_values[&KAFKA_CHARGE.into()],
            if trace { 2. } else { 1. },
        );
    }
}

#[test]
fn multiple_attacks_in_one_action_cannot_spend_more_than_the_available_charges() {
    let mut s = scene(build(1005), 1);
    ally_hit(&mut s, 220.);
    let hit = s.allies[1].actions[0].effects[0].clone();
    s.allies[1].actions[0].effects.extend([hit.clone(), hit]);
    for (actions, energy) in [(2, 10.), (3, 10.), (4, 20.)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, KAFKA).energy, energy);
    }
}

#[test]
fn self_harm_is_a_kafka_thunder_dot_for_rank_four() {
    let mut b = build(100502);
    b.eidolons = 4;
    let mut s = scene(b, 1);
    s.mechanics.mind_control_resistant.insert(FIRST_FOE);
    s.waves[0][0].stats.speed = 200.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, KAFKA).energy, 2.);
}

#[test]
fn mutual_control_uses_the_enemys_hit_source_but_own_shock_detonation_still_refunds_energy() {
    for with_shock in [false, true] {
        let mut b = build(100502);
        b.eidolons = 4;
        b.technique = with_shock;
        let mut s = scene(b, 2);
        s.mechanics.mind_control_resistant.insert(SECOND_FOE);
        let r = simulate(&s, 42).unwrap();
        // 秘技给双方挂触电。受控者开局自然跳伤一次，受击者被引爆一次。
        close(state(&r, KAFKA).energy, if with_shock { 4. } else { 0. });
    }
}

#[test]
fn wrong_or_duplicate_control_owners_fail_before_any_action() {
    let mut s = control_scene(1, 2);
    s.mechanics.mind_control.as_mut().unwrap().owner = UnitId(s.allies.len() + s.waves[0].len());
    assert!(BattleSession::new(&s, 42).is_err());
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 100.), BattleRow::Front),
            (unit(UnitId(1), 100.), BattleRow::Front),
        ],
        1,
    );
    let before = format!("{s:?}");
    assert!(s
        .install_lineup_with_fixed_allies(
            &[
                CharacterBuild::new(UnitId(0), 100502),
                CharacterBuild::new(UnitId(1), 100502)
            ],
            TeamBuild::default()
        )
        .is_err());
    assert_eq!(before, format!("{s:?}"));
}

#[test]
fn skill_reduces_only_thunder_weakness_on_center_and_neighbors() {
    let mut b = build(1005);
    b.break_damage = Some(BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    });
    let mut s = scene(b, 4);
    s.ally_skill_points.initial = 1;
    for (i, enemy) in s.waves[0].iter_mut().enumerate() {
        enemy.stats.toughness_broken = false;
        s.mechanics.toughness.insert(enemy.id, 50.);
        s.mechanics.max_toughness.insert(enemy.id, 50.);
        use battle_core::elements::Element;
        s.mechanics.natural_weaknesses.insert(
            enemy.id,
            vec![if i == 0 {
                Element::Wind
            } else {
                Element::Thunder
            }],
        );
    }
    let r = cast(&s, ActionKind::Skill, Some(SECOND_FOE));
    for (id, remaining) in [
        (FIRST_FOE, 50.),
        (SECOND_FOE, 30.),
        (THIRD_FOE, 40.),
        (FOURTH_FOE, 50.),
    ] {
        close(state(&r, id).toughness, remaining);
    }
}

#[test]
fn s2_personal_correction_adds_ten_points_per_eidolon() {
    for rank in [0, 1, 2, 3, 4, 5, 6] {
        let mut b = build(100502);
        b.eidolons = rank;
        let mut s = scene(b, 1);
        s.mechanics.mind_control_excluded.insert(FIRST_FOE);
        let r = cast(&s, ActionKind::Basic, Some(FIRST_FOE));
        let basic = if rank >= 3 { 10. } else { 9. };
        close(
            state(&r, FIRST_FOE).hp,
            1e6 - basic * 2. * (5. + 0.1 * f64::from(rank)),
        );
    }
}

#[test]
fn allies_keep_their_own_base_attack_when_the_effect_hit_threshold_is_met() {
    use battle_core::modifiers::Property;
    let mut b = build(1005);
    b.traces.b1 = true;
    let mut s = scene(b, 1);
    let effect = timed_status(
        &mut s,
        "accuracy",
        StatusKind::Buff,
        3,
        &[Property::EffectHit],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    opening(&mut s, ALLY, effect);
    ally_dot(&mut s);
    s.ally_skill_points.initial = 1;
    let r = cast(&s, ActionKind::Skill, Some(FIRST_FOE));
    close(state(&r, FIRST_FOE).hp, 1e6 - 14. - 34. * 0.7125);
}

#[test]
fn mutual_hits_use_the_controlled_enemy_and_detonate_only_once() {
    let mut s = control_scene(1, 2);
    s.mechanics.mind_control_resistant.insert(SECOND_FOE);
    s.mechanics.mind_control_hits.insert(FIRST_FOE, 4);
    ally_dot(&mut s);
    s.mechanics.triggers.push(Trigger {
        owner: ALLY.into(),
        subject: Some(FIRST_FOE.into()),
        event: BattleEvent::DamageResolved,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 1.,
            target: Target::SelfUnit,
        }],
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, SECOND_FOE).hp, 1e6 - 800. - 17. * 4.);
    close(state(&r, ALLY).energy, 4.);
    s.mechanics.mind_control_hits.insert(FIRST_FOE, 0);
    assert!(BattleSession::new(&s, 42).is_err());
}
#[test]
fn auto_compares_thunder_weakness_with_points_and_neighbors() {
    for id in [1005, 100502] {
        for (n, sp, energy) in [(1, 1, 20.), (1, 2, 20.), (1, 3, 30.), (3, 1, 30.)] {
            let mut s = scene(build(id), n);
            for enemy in &mut s.waves[0] {
                enemy.stats.toughness_broken = false;
                if id == 100502 {
                    s.mechanics.mind_control_resistant.insert(enemy.id);
                }
            }
            s.ally_skill_points.initial = sp;
            s.mechanics
                .natural_weaknesses
                .insert(FIRST_FOE, vec![battle_core::elements::Element::Thunder]);
            assert_eq!(s.mechanics.ultimate_priority[&KAFKA], 30);
            close(state(&simulate(&s, 42).unwrap(), KAFKA).energy, 30.);
            s.mechanics
                .auto_profiles
                .get_mut(&KAFKA)
                .unwrap()
                .tags
                .remove(&battle_core::model::AutoTag::PreferSkill);
            close(state(&simulate(&s, 42).unwrap(), KAFKA).energy, energy);
        }
    }
}

#[test]
fn auto_uses_skill_against_an_unbroken_nonweak_enemy_at_one_point() {
    for (sp, energy) in [(0, 20.), (1, 30.)] {
        let mut s = scene(build(1005), 1);
        s.waves[0][0].stats.toughness_broken = false;
        s.ally_skill_points.initial = sp;
        close(state(&simulate(&s, 42).unwrap(), KAFKA).energy, energy);
    }
}

#[test]
fn every_rank_forks_before_choosing_the_follow_up_target_and_spends_one_charge() {
    for id in [1005, 100502] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            let mut s = scene(b, 3);
            // 排除开场魅惑行动，固定第二次行动为卡芙卡追击。
            s.mechanics
                .mind_control_excluded
                .extend([FIRST_FOE, SECOND_FOE, THIRD_FOE]);
            ally_hit(&mut s, 400.);
            s.max_actions = 2;
            let mut original = BattleSession::new(&s, 42).unwrap();
            let d = super::next_decision(&mut original);
            close(
                super::observed(&d, KAFKA).dynamic_values[&"kafka.charge".into()],
                2.,
            );
            let fork = original.fork().unwrap();
            let run =
                |session, t| super::play_steps(&s, session, &[(1, ActionKind::Basic, Some(t))]);
            let left = run(fork, FIRST_FOE);
            let right = run(original, THIRD_FOE);
            for r in [&left, &right] {
                assert_eq!(
                    state(r, KAFKA).dynamic_values[&"kafka.charge".into()],
                    1.,
                    "id={id} rank={rank} k={:?}",
                    state(r, KAFKA)
                );
                close(state(r, KAFKA).energy, 10.);
            }
            close(state(&left, FIRST_FOE).hp, state(&right, THIRD_FOE).hp);
            close(state(&left, THIRD_FOE).hp, state(&right, FIRST_FOE).hp);
            close(state(&left, SECOND_FOE).hp, state(&right, SECOND_FOE).hp);
            assert_eq!(state(&left, SECOND_FOE).hp < 1e6, id == 100502);
        }
    }
}

#[test]
fn boss_and_fallback_filtering_distinguish_self_harm_from_exclusion() {
    for ordinary in [true, false] {
        let mut s = control_scene(1, 3);
        for id in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
            s.mechanics.boss_enemies.insert(id);
        }
        s.mechanics.mind_control_fallback.insert(FIRST_FOE);
        s.mechanics.mind_control_excluded.insert(THIRD_FOE);
        if !ordinary {
            s.mechanics.mind_control_excluded.insert(SECOND_FOE);
        }
        for seed in 0..8 {
            let r = simulate(&s, seed).unwrap();
            for id in [FIRST_FOE, SECOND_FOE, THIRD_FOE] {
                let has = |key| state(&r, id).modifiers.iter().any(|m| m.id == key);
                assert_eq!(
                    has(KAFKA_MIND_BOMB),
                    id == if ordinary { SECOND_FOE } else { FIRST_FOE }
                );
                assert!(!has(KAFKA_MIND_CONTROL));
            }
        }
    }
}

#[test]
fn self_harm_fallback_is_still_eligible_for_mutual_control() {
    let mut s = control_scene(1, 2);
    s.mechanics.mind_control_fallback.insert(FIRST_FOE);
    s.mechanics.boss_enemies.insert(SECOND_FOE);
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, FIRST_FOE)
        .modifiers
        .iter()
        .any(|m| m.id == KAFKA_MIND_CONTROL));
    assert!(state(&r, SECOND_FOE).hp < 1e6);
}

#[test]
fn reconfiguring_a_monster_replaces_control_class_and_hit_count() {
    let mut s = control_scene(1, 2);
    let m = &mut s.mechanics;
    let hits = std::num::NonZeroU8::new(3);
    for uid in 300303..=300305 {
        m.configure_kafka_enemy(FIRST_FOE, 123, uid, 4, hits);
        assert!(m.mind_control_resistant.contains(&FIRST_FOE));
        assert!(m.mind_control_fallback.contains(&FIRST_FOE));
        assert!(!m.mind_control_hits.contains_key(&FIRST_FOE));
        m.configure_kafka_enemy(FIRST_FOE, 123, 1, 1, hits);
        assert_eq!(m.mind_control_hits[&FIRST_FOE], 3);
        assert!(!m.mind_control_fallback.contains(&FIRST_FOE));
        assert!(!m.mind_control_resistant.contains(&FIRST_FOE));
        assert!(!m.mind_control_excluded.contains(&FIRST_FOE));
        m.configure_kafka_enemy(FIRST_FOE, 3012033, uid, 1, hits);
        assert!(m.mind_control_excluded.contains(&FIRST_FOE));
        assert!(!m.mind_control_hits.contains_key(&FIRST_FOE));
        assert!(!m.mind_control_fallback.contains(&FIRST_FOE));
    }
}
