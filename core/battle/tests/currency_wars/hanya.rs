//! 寒鸦 4.8。攻击10，关闭暴击和幸运一击，按实际施放次数核对承负。
use super::target_loss as loss;
use crate::common::*;
use battle_core::{
    content::*,
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::{Back, Front};
const HANYA: UnitId = UnitId(0);
const ALLY_A: UnitId = UnitId(1);
const ALLY_B: UnitId = UnitId(2);
const FIRST: UnitId = UnitId(3);
const SECOND: UnitId = UnitId(4);
const THIRD: UnitId = UnitId(5);
fn build(id: u32) -> CharacterBuild {
    super::build_at(HANYA, id, Some(0.))
}
fn raw(war: bool, n: usize) -> Scenario {
    let row = if war { Back } else { Front };
    let mut s = super::quantum_scene(
        vec![
            (unit(HANYA, 100.), row),
            (unit(ALLY_A, 90.), Front),
            (unit(ALLY_B, 1.), Front),
        ],
        n,
    );
    if !war {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id, 10.);
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s.allies[1].actions = vec![action("double", vec![damage(10., Target::AllEnemies); 2])];
    for f in &s.waves[0] {
        s.mechanics
            .natural_weaknesses
            .insert(f.id, vec![Element::Physical]);
    }
    s
}
fn base(b: CharacterBuild, n: usize) -> Scenario {
    let mut s = raw(false, n);
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn manual(s: &Scenario, kind: ActionKind, target: UnitId) -> BattleResult {
    manual_after(s, kind, target, 0.)
}

fn manual_after(s: &Scenario, kind: ActionKind, target: UnitId, earliest_av: f64) -> BattleResult {
    let mut session = BattleSession::new(s, 42).unwrap();
    let mut used = false;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        if d.point == DecisionPoint::Insert
            && (used || kind != ActionKind::Ultimate || d.observation.now < earliest_av)
        {
            session.submit(id, None).unwrap();
        } else if !used && (kind != ActionKind::Ultimate || d.point == DecisionPoint::Insert) {
            let op = d
                .legal
                .iter()
                .find(|o| o.actor == 0 && s.allies[0].actions[o.action].kind == kind)
                .unwrap()
                .clone();
            session.submit_targeted(id, op, target).unwrap();
            used = true;
        } else {
            let op = d.legal.first().unwrap().clone();
            if matches!(
                s.allies[op.actor].actions[op.action].effects.first(),
                Some(Effect::Damage {
                    target: Target::AbilityTarget,
                    ..
                })
            ) {
                session.submit_targeted(id, op, FIRST).unwrap();
            } else {
                session.submit(id, Some(op)).unwrap();
            }
        }
    }
    assert!(used);
    session.into_result().unwrap()
}
#[test]
fn basic_and_skill_hit_the_selected_target_and_pay_correct_resources() {
    let s = base(build(1215), 2);
    for (kind, amount, energy, sp) in [
        (ActionKind::Basic, 10., 20., 4),
        (ActionKind::Skill, 24., 30., 2),
    ] {
        let r = manual(&s, kind, SECOND);
        close(loss(&r, FIRST), 0.);
        close(loss(&r, SECOND), amount);
        close(state(&r, HANYA).energy, energy);
        assert_eq!(r.ally_skill_points, sp);
    }
}
#[test]
fn applying_skill_counts_once_and_an_all_target_multihit_counts_once() {
    let mut s = base(build(1215), 2);
    s.max_actions = 2;
    let r = manual(&s, ActionKind::Skill, SECOND);
    assert_eq!(r.ally_skill_points, 3);
    close(loss(&r, SECOND), 24. + 26.);
    close(loss(&r, FIRST), 26.);
    close(state(&r, HANYA).energy, 30.);
}
#[test]
fn ultimate_selects_a_teammate_and_snapshots_the_casters_speed() {
    let mut b = build(1215);
    b.initial_energy = Some(140.);
    let s = base(b, 1);
    let r = manual(&s, ActionKind::Ultimate, ALLY_B);
    close(state(&r, ALLY_B).speed, 21.);
    close(state(&r, ALLY_A).speed, 90.);
    close(state(&r, HANYA).energy, 5.);
    close(r.elapsed_av, 0.);
}
#[test]
fn only_war_variant_is_backline_and_automatic() {
    let variants: Vec<_> = character_forms(1215)
        .map(|v| (v.id, v.row, v.element))
        .collect();
    assert!(variants.contains(&(1215, Front, Element::Physical)));
    assert!(variants.contains(&(121502, Back, Element::Physical)));
    let s = base(build(1215), 1);
    assert!(!s.mechanics.automatic_allies.contains(&HANYA));
}
fn war(stars: u8, eidolons: u8, energy: f64, n: usize) -> Scenario {
    let mut s = raw(true, n);
    let mut b = build(121502);
    b.stars = stars;
    b.eidolons = eidolons;
    b.initial_energy = Some(energy);
    s.install_lineup_with_fixed_allies(
        &[b],
        TeamBuild {
            level_base_attack: 100.,
            ..Default::default()
        },
    )
    .unwrap();
    s
}

#[test]
fn trace_refund_and_energy_use_the_sp_payout() {
    let mut b = build(1215);
    b.traces.b3 = true;
    let mut s = base(b, 1);
    s.max_actions = 2;
    let r = manual(&s, ActionKind::Skill, FIRST);
    close(state(&r, HANYA).energy, 32.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn technique_marks_before_the_first_attack_and_rank_six_includes_talent_levels() {
    for (rank, expected) in [(0, 13.), (6, 11. * 1.43)] {
        let mut b = build(1215);
        b.technique = true;
        b.eidolons = rank;
        let s = base(b, 1);
        let r = manual(&s, ActionKind::Basic, FIRST);
        close(loss(&r, FIRST), expected);
        assert_eq!(r.ally_skill_points, 4);
    }
}

#[test]
fn hitting_a_different_enemy_does_not_count() {
    let mut s = base(build(1215), 2);
    s.max_actions = 2;
    s.allies[1].actions[0].effects = vec![damage(10., Target::AbilityTarget)];
    let r = manual(&s, ActionKind::Skill, SECOND);
    assert_eq!(r.ally_skill_points, 2);
    close(loss(&r, FIRST), 10.);
}

#[test]
fn automatic_back_skill_prefers_lower_current_hp_at_equal_rank() {
    let mut s = war(1, 0, 0., 2);
    s.waves[0][0].stats.max_hp = 200_000.;
    s.waves[0][1].initial_hp = 90_000.;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, FIRST), 105.);
    close(90_000. - state(&r, SECOND).hp, 168.);
}

#[test]
fn back_skill_keeps_elite_priority_over_low_hp() {
    let mut s = war(1, 0, 0., 2);
    s.waves[0][0].initial_hp = 60_000.;
    s.mechanics.elite_enemies.insert(SECOND);
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, SECOND), 168.);
    close(60_000. - state(&r, FIRST).hp, 105.);
}

#[test]
fn invalid_enemy_score_is_rejected_before_the_first_command() {
    for invalid in [0, 1, 2, 3] {
        let mut s = war(1, 0, 0., 2);
        let rules = s.mechanics.enemy_scores.get_mut(&HANYA).unwrap();
        let rule = rules.get_mut("hanya.back.skill").unwrap();
        match invalid {
            0 => rule.strength[1] = f64::NAN,
            1 => rule.ranges = vec![[1., 1., 0., 1.]],
            2 => rule.ranges = vec![[1., 2., 0., 1.], [1., 3., 0., 1.]],
            _ => rule.modifier = "missing".into(),
        }
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn three_star_tables_distinguish_primary_and_all_other_targets() {
    for (stars, spd, strong, primary, splash, combo) in [
        (1, 160., 1.75, 3.2, 2., 0.15),
        (2, 200., 2.8, 4., 2.5, 0.2),
        (3, 240., 5., 5.76, 3.6, 0.3),
    ] {
        let s = war(stars, 0, 0., 3);
        assert!(s.mechanics.automatic_allies.contains(&HANYA));
        let r = simulate(&s, 42).unwrap();
        let mut losses = [FIRST, SECOND, THIRD].map(|id| loss(&r, id));
        losses.sort_by(f64::total_cmp);
        for (v, k) in losses.into_iter().zip([splash, splash, primary]) {
            close(v, 10. * strong * 3. * k);
        }
        close(state(&r, HANYA).speed, spd);
        close(state(&r, HANYA).energy, 30.);
        close(
            state(&r, HANYA).dynamic_values[&CURRENCY_WARS_BASE_COMBO_RATE.into()],
            combo,
        );
        assert_eq!(r.ally_skill_points, 3);
    }
}

#[test]
fn only_the_direct_hit_uses_vulnerability_before_the_stage_payout() {
    let mut s = war(1, 0, 0., 1);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 4);
    close(loss(&r, FIRST), 168. + 20. * 1.3 * 1.3 + 100. * 3.2);
}

#[test]
fn auto_ultimate_splits_speed_between_front_target_and_others() {
    for (stars, spd, pct, combo) in [
        (1, 160., 0.2, 0.3),
        (2, 200., 0.28, 0.45),
        (3, 240., 0.36, 0.6),
    ] {
        let s = war(stars, 0, 140., 1);
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 0.);
        let mut gains = [state(&r, ALLY_A).speed - 90., state(&r, ALLY_B).speed - 1.];
        gains.sort_by(f64::total_cmp);
        close(gains[0], spd * pct / 2.);
        close(gains[1], spd * pct);
        close(state(&r, HANYA).speed, spd + spd * pct / 2.);
        let total: f64 = [ALLY_A, ALLY_B]
            .into_iter()
            .filter_map(|id| {
                state(&r, id)
                    .dynamic_values
                    .get(&CURRENCY_WARS_COMBO_RATE.into())
            })
            .sum();
        close(total, combo);
    }
}

#[test]
fn splash_on_burden_buffs_the_entire_cast() {
    let mut s = base(build(1215), 3);
    s.max_actions = 2;
    s.allies[1].actions[0].effects = vec![
        damage(10., Target::AbilityTarget),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Splash,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(10., Target::ContextTarget)],
        },
    ];
    let r = manual(&s, ActionKind::Skill, SECOND);
    close(loss(&r, FIRST), 13.);
    close(loss(&r, SECOND), 24. + 13.);
    close(loss(&r, THIRD), 0.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn follow_up_alone_cannot_cash_in_burden() {
    let mut s = base(build(1215), 1);
    s.max_actions = 3;
    let mut follow = action("follow", vec![damage(10., Target::AllEnemies)]);
    follow.kind = ActionKind::FollowUp;
    s.allies[1].actions = vec![
        action(
            "call",
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("follow".into()),
                target: Target::SelfUnit,
            }],
        ),
        follow,
    ];
    let r = manual(&s, ActionKind::Skill, FIRST);
    close(loss(&r, FIRST), 34.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn two_refunds_exhaust_the_base_mark() {
    let mut b = build(1215);
    b.traces.b3 = true;
    let mut s = base(b, 1);
    s.max_actions = 6;
    s.allies[1].actions[0].effects.push(Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: None,
        target: Target::SelfUnit,
    });
    let r = manual(&s, ActionKind::Skill, FIRST);
    assert_eq!(r.ally_skill_points, 4);
    close(state(&r, HANYA).energy, 34.);
}

#[test]
fn early_death_with_trace_returns_one_additional_point() {
    for trace in [false, true] {
        let mut b = build(1215);
        b.traces.b2 = trace;
        let mut s = base(b, 1);
        s.max_actions = 2;
        s.waves[0][0].initial_hp = 30.;
        let r = manual(&s, ActionKind::Skill, FIRST);
        assert_eq!(r.ally_skill_points, 2 + u8::from(trace));
    }
}

#[test]
fn self_haste_needs_only_hanyas_own_speed_base() {
    for war in [false, true] {
        let mut s = raw(war, 1);
        s.mechanics.base_speed.clear();
        let mut b = build(if war { 121502 } else { 1215 });
        b.eidolons = 2;
        if war {
            b.stars = 2;
            s.allies[0].stats.speed = 200. * 1.43;
        }
        s.install_lineup_with_fixed_allies(
            &[b],
            TeamBuild {
                level_base_attack: 100.,
                ..Default::default()
            },
        )
        .unwrap();
        let r = if war {
            simulate(&s, 42).unwrap()
        } else {
            manual(&s, ActionKind::Skill, FIRST)
        };
        close(
            state(&r, HANYA).speed,
            if war { (200. + 22.) * 1.43 * 2. } else { 122. },
        );
        assert_eq!(s.mechanics.base_speed.len(), 1);
    }
}

#[test]
fn second_eidolon_haste_starts_after_skill() {
    let mut b = build(1215);
    b.eidolons = 2;
    let s = base(b, 1);
    let r = manual(&s, ActionKind::Skill, FIRST);
    close(state(&r, HANYA).speed, 120.);
}

#[test]
fn changing_targets_replaces_the_old_mark() {
    let mut b = build(1215);
    b.technique = true;
    let mut s = base(b, 2);
    s.max_actions = 2;
    s.allies[1].actions[0].effects = vec![damage(10., Target::AbilityTarget)];
    let r = manual(&s, ActionKind::Skill, SECOND);
    assert_eq!(r.ally_skill_points, 2);
    close(loss(&r, FIRST), 10.);
}

#[test]
fn backline_independent_bonus_and_talent_do_not_scale_stage_damage() {
    for (rank, independent, talent) in [(3, 1.03, 1.3), (5, 1.06, 1.3), (6, 1.06, 1.6)] {
        let mut s = war(1, rank, 0., 1);
        s.max_actions = 2;
        s.allies[1].stats.speed = 150.;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 4);
        close(
            loss(&r, FIRST),
            168. * independent + 20. * talent * independent * 1.3 + 320.,
        );
    }
}

#[test]
fn missing_stage_attack_cannot_silently_disable_the_payout() {
    let mut s = raw(true, 1);
    assert!(s
        .install_lineup_with_fixed_allies(&[build(121502)], TeamBuild::default())
        .is_err());
    assert_eq!(s.allies[0].max_energy, 100.);
}

#[test]
fn successful_combo_spends_only_the_temporary_chance() {
    let mut s = war(1, 0, 0., 1);
    s.mechanics
        .dynamic_values
        .get_mut(&HANYA)
        .unwrap()
        .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, HANYA).energy, 60.);
    close(
        state(&r, HANYA).dynamic_values[&CURRENCY_WARS_BASE_COMBO_RATE.into()],
        0.15,
    );
    close(
        state(&r, HANYA).dynamic_values[&CURRENCY_WARS_COMBO_RATE.into()],
        0.,
    );
}

#[test]
fn auto_spends_based_on_enemy_rank_health_and_ally_reserve() {
    for (elite, reserve, left) in [(false, false, 2), (true, false, 0), (true, true, 2)] {
        let mut s = base(build(1215), 1);
        s.ally_skill_points.initial = 1;
        s.waves[0][0].initial_hp *= 0.1;
        if elite {
            s.mechanics.elite_enemies.insert(FIRST);
        }
        if reserve {
            s.mechanics
                .auto_profiles
                .entry(ALLY_A)
                .or_default()
                .tags
                .insert(AutoTag::AlwaysNeedsPoint);
        }
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
    }
}

#[test]
fn back_ultimate_draws_from_squared_carry_tags() {
    let mut s = raw(true, 1);
    let mut b = build(121502);
    b.initial_energy = Some(140.);
    let mut team = TeamBuild {
        level_base_attack: 100.,
        ..Default::default()
    };
    for (id, damage_carry) in [(ALLY_A, 1.), (ALLY_B, 2.)] {
        team.scores.insert(
            id,
            AllyScore {
                damage_carry,
                ..Default::default()
            },
        );
    }
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    assert_eq!(s.mechanics.ultimate_priority[&HANYA], 10);
    let weights = &s.mechanics.target_scores[&HANYA];
    close(weights[&ALLY_A], 0.25);
    close(weights[&ALLY_B], 1.);
    let count = (0..64)
        .filter(|&seed| state(&simulate(&s, seed).unwrap(), ALLY_B).speed > 30.)
        .count();
    assert!((32..64).contains(&count), "{count}");
}

#[test]
fn backline_ultimate_prefers_the_weighted_front_unit_and_buffs_attack() {
    let mut s = raw(true, 1);
    let mut b = build(121502);
    b.initial_energy = Some(140.);
    let mut team = TeamBuild {
        level_base_attack: 100.,
        ..Default::default()
    };
    team.scores.insert(
        ALLY_B,
        AllyScore {
            carry_weight: 3.,
            ..Default::default()
        },
    );
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY_B).speed, 33.);
    close(state(&r, ALLY_A).speed, 106.);
    close(state(&r, HANYA).energy, 5.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, FIRST), 168. * 1.8);
}

#[test]
fn third_and_last_backline_payout_exhausts_burden() {
    let mut s = war(1, 0, 0., 1);
    s.ally_skill_points.maximum = 10;
    s.max_actions = 8;
    s.allies[1].actions[0].effects.push(Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: None,
        target: Target::SelfUnit,
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 6);
}

#[test]
fn first_eidolon_advances_the_caster_when_the_buff_recipient_kills() {
    for (rank, expected) in [(0, 100.), (1, 10000. / 110.)] {
        let mut b = build(1215);
        b.initial_energy = Some(140.);
        b.eidolons = rank;
        let mut s = base(b, 2);
        s.max_actions = 3;
        s.waves[0][0].initial_hp = 5.;
        let r = manual(&s, ActionKind::Ultimate, ALLY_A);
        close(r.elapsed_av, expected);
    }
}

#[test]
fn first_eidolon_recognizes_an_ultimate_inserted_on_the_killers_turn() {
    let mut b = build(1215);
    b.initial_energy = Some(140.);
    b.eidolons = 1;
    let mut s = base(b, 2);
    s.max_actions = 5;
    s.allies[1].stats.speed = 125.;
    s.mechanics.base_speed.insert(ALLY_A, 125.);
    s.allies[1].actions = vec![action("strike", vec![damage(100., Target::AllEnemies)])];
    s.waves[0][0].initial_hp = 180.;
    // 队友第二次出手击杀，寒鸦的下一动从 200 提前至 185。
    let result = manual_after(&s, ActionKind::Ultimate, ALLY_A, 80.);
    close(result.elapsed_av, 185.);
}

#[test]
fn ultimate_inserted_after_recipient_attack_keeps_all_future_turns() {
    for (rank, turns) in [(0, 2), (4, 3)] {
        let mut b = build(1215);
        b.initial_energy = Some(140.);
        b.eidolons = rank;
        let mut s = base(b, 1);
        s.max_actions = 20;
        s.allies[1].stats.speed = 125.;
        s.mechanics.base_speed.insert(ALLY_A, 125.);
        // 目标在 80 AV 出手后插入终结技，本回合不扣时。参考 https://hsr.keqingmains.com/hanya/
        let last = 80. + f64::from(turns) * 10000. / 145.;
        for (end, speed) in [(last - 1., 145.), (last + 1., 125.)] {
            s.max_av = end;
            let result = manual_after(&s, ActionKind::Ultimate, ALLY_A, 80.);
            close(state(&result, ALLY_A).speed, speed);
        }
    }
}

#[test]
fn fourth_eidolon_extends_the_ultimate_past_the_second_recipient_turn() {
    for (rank, expected) in [(0, 90.), (4, 110.)] {
        let mut b = build(1215);
        b.initial_energy = Some(140.);
        b.eidolons = rank;
        let mut s = base(b, 1);
        s.max_actions = 5;
        let r = manual(&s, ActionKind::Ultimate, ALLY_A);
        close(state(&r, ALLY_A).speed, expected);
    }
}

#[test]
fn reapplying_to_the_same_enemy_carries_the_odd_count() {
    let mut s = base(build(1215), 1);
    s.max_actions = 2;
    s.allies[1].stats.speed = 1.;
    let r = manual(&s, ActionKind::Skill, FIRST);
    assert_eq!(r.ally_skill_points, 2);
    close(loss(&r, FIRST), 24. + 24. * 1.3);
}

#[test]
fn trace_attack_bonus_applies_to_the_ally_who_completed_a_pair() {
    let mut b = build(1215);
    b.traces.b1 = true;
    let mut s = base(b, 1);
    s.max_actions = 3;
    s.allies[1].actions[0].effects = vec![
        Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.,
            flat: 0.,
            hits: 1,
            can_crit: false,
            target: Target::AllEnemies,
        },
        Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: None,
            target: Target::SelfUnit,
        },
    ];
    let r = manual(&s, ActionKind::Skill, FIRST);
    close(loss(&r, FIRST), 24. + (10. + 11.) * 1.3);
}

#[test]
fn lethal_skill_does_not_redirect_burden_to_a_survivor() {
    let mut s = base(build(1215), 2);
    s.max_actions = 2;
    s.waves[0][1].initial_hp = 5.;
    let r = manual(&s, ActionKind::Skill, SECOND);
    close(loss(&r, FIRST), 20.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn bounce_uses_the_possible_target_list_even_if_no_hit_lands_on_burden() {
    let mut s = base(build(1215), 5);
    s.max_actions = 2;
    s.allies[1].actions[0].effects = vec![
        damage(10., Target::AbilityTarget),
        Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 2. },
            repeat_factor: 1.,
            effects: vec![damage(10., Target::ContextTarget)],
        },
    ];
    let mut misses = 0;
    for target in [SECOND, THIRD, UnitId(6), UnitId(7)] {
        let r = manual(&s, ActionKind::Skill, target);
        if (loss(&r, target) - 24.).abs() < 1e-6 {
            misses += 1;
        }
        assert_eq!(r.ally_skill_points, 3);
        close(
            [FIRST, SECOND, THIRD, UnitId(6), UnitId(7)]
                .into_iter()
                .map(|id| loss(&r, id))
                .sum(),
            24. + 3. * 13.,
        );
    }
    assert!(misses >= 2);
}

#[test]
fn backline_speed_with_a_team_aura_is_independent_of_lineup_order() {
    for reverse in [false, true] {
        let mut s = raw(true, 1);
        s.max_av = 1.;
        s.allies[0].stats.speed = 143.;
        s.allies[1].actions.clear();
        s.mechanics.base_speed.clear();
        super::add_elements(&mut s, &[Element::Wind]);
        let (hanya, healer) = if reverse {
            (UnitId(1), UnitId(0))
        } else {
            (UnitId(0), UnitId(1))
        };
        let mut h = super::build_at(hanya, 121502, Some(0.));
        h.eidolons = 2;
        let mut hyacine = super::build_at(healer, 140902, Some(0.));
        hyacine.levels.memosprite_skill = 6;
        hyacine.levels.memosprite_talent = 6;
        let mut lineup = [h, hyacine];
        s.mechanics.ally_positions = [(Back, 0), (Front, 0), (Front, 1)]
            .map(|(row, slot)| BattlePosition::Line { row, slot })
            .into();
        if reverse {
            s.allies.swap(0, 1);
            s.allies[0].id = healer;
            s.allies[1].id = hanya;
            s.mechanics.ally_positions.swap(0, 1);
            s.mechanics.currency_wars.swap(0, 1);
            lineup.swap(0, 1);
        }
        s.install_lineup_with_fixed_allies(
            &lineup,
            TeamBuild {
                level_base_attack: 100.,
                ..Default::default()
            },
        )
        .unwrap();
        for revive in [false, true] {
            if revive {
                // 关闭寒鸦的保命监听，确保这次致命伤确实消耗复活次数。
                s.mechanics
                    .triggers
                    .retain(|t| t.owner != hanya.into() || t.event != BattleEvent::HpLost);
                s.allies[hanya.index()].revival = Some(Revival {
                    charges: 1,
                    hp_fraction: 0.5,
                    av_penalty: 0.,
                });
                s.mechanics.triggers.push(Trigger {
                    owner: hanya.into(),
                    event: BattleEvent::WaveStart,
                    subject: None,
                    action: None,
                    uses: 1,
                    effects: vec![damage(10000., Target::SelfUnit)],
                    expires_on: None,
                    duration: 0,
                });
            }
            let r = simulate(&s, 42).unwrap();
            let h = state(&r, hanya);
            assert!(h.alive);
            if revive {
                assert_eq!(h.revivals_left, 0);
                close(h.hp, h.max_hp * 0.5);
            }
            assert_eq!(
                h.modifiers
                    .iter()
                    .filter(|m| m.id == "hanya.back.stage")
                    .count(),
                1
            );
            close(h.speed, (143. + 110. * 0.2) * 1.6);
        }
    }
}

fn two_star_e2_scene() -> Scenario {
    // 米游社 79522204。输入面板已含二星速度倍率，白值另传。
    let mut s = raw(true, 1);
    s.allies[0].stats.speed = 200. * 1.43;
    s.mechanics.base_speed.insert(HANYA, 110.);
    let mut b = build(121502);
    b.stars = 2;
    b.eidolons = 2;
    b.initial_energy = Some(110.);
    s.install_lineup_with_fixed_allies(
        &[b],
        TeamBuild {
            level_base_attack: 100.,
            ..Default::default()
        },
    )
    .unwrap();
    s
}

#[test]
fn two_star_e2_haste_matches_the_public_200_speed_example() {
    let mut s = two_star_e2_scene();
    let r = simulate(&s, 42).unwrap();
    let speed = (200. + 110. * 0.2) * 1.43 * 2.;
    close(state(&r, HANYA).speed, speed);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    let full = (state(&r, ALLY_A).speed - 90.).max(state(&r, ALLY_B).speed - 1.);
    close(full, speed * 0.28);
}

#[test]
fn talent_skips_the_granting_turn_then_lasts_two_turns() {
    let mut s = base(build(1215), 2);
    s.waves[0][0].initial_hp = 30.;
    // 首次战技后等待，队友首轮打死带印目标，此后没有刷新增益的机会。
    s.allies[0].actions.insert(0, idle());
    for (limit, expected) in [(6, 78.), (8, 98.)] {
        s.max_actions = limit;
        let r = manual(&s, ActionKind::Skill, FIRST);
        close(loss(&r, SECOND), expected);
    }
}

#[test]
fn team_bonus_precedes_the_next_allies_opening_hit() {
    let hit = |rank| {
        let mut s = raw(true, 1);
        s.max_av = 1.;
        s.allies[1].actions.clear();
        super::add_elements(&mut s, &[Element::Thunder]);
        let mut h = build(121502);
        h.eidolons = rank;
        let mut serval = super::build_at(ALLY_A, 1103, Some(0.));
        serval.technique = true;
        s.install_lineup_with_fixed_allies(
            &[h, serval],
            TeamBuild {
                level_base_attack: 100.,
                ..Default::default()
            },
        )
        .unwrap();
        let r = simulate(&s, 42).unwrap();
        loss(&r, FIRST)
    };
    let base = hit(2);
    assert!(base > 0.);
    close(hit(3), base * 1.03);
    close(hit(5), base * 1.06);
}

#[test]
fn team_buffs_precede_technique_damage_and_the_speed_snapshot() {
    for (row, id) in [(Front, 1217), (Back, 121702)] {
        let mut s = raw(true, 1);
        s.max_av = 1.;
        s.allies[1].actions.clear();
        s.mechanics.ally_positions = [(Back, 0), (Front, 0), (row, 1)]
            .map(|(row, slot)| BattlePosition::Line { row, slot })
            .into();
        super::add_elements(&mut s, &[Element::Thunder, Element::Wind]);
        let mut h = build(121502);
        h.eidolons = 3;
        let mut serval = super::build_at(ALLY_A, 1103, Some(0.));
        serval.technique = true;
        let mut huohuo = super::build_at(ALLY_B, id, Some(0.));
        huohuo.eidolons = 1;
        huohuo.traces.b1 = true;
        s.install_lineup_with_fixed_allies(
            &[h, serval, huohuo],
            TeamBuild {
                level_base_attack: 100.,
                ..Default::default()
            },
        )
        .unwrap();
        let r = simulate(&s, 42).unwrap();
        // 寒鸦增伤和藿藿加速先于希露瓦秘技，寒鸦随后按加速后的面板取快照。
        close(loss(&r, FIRST), 5. * 1.03);
        close(state(&r, HANYA).speed, (100. + 100. * 0.12) * 1.6);
    }
}

#[test]
fn revival_keeps_backline_haste_out_of_the_permanent_snapshot() {
    for replace_stage in [false, true] {
        for remove_haste in [false, true] {
            let mut s = two_star_e2_scene();
            s.max_actions = 1;
            s.mechanics
                .triggers
                .retain(|t| t.owner != HANYA.into() || t.event != BattleEvent::HpLost);
            s.allies[0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            let mut effects = vec![Effect::ConsumeHp {
                cost: HpCost::Max { ratio: 1. },
                minimum_hp: 0.,
                target: Target::SelfUnit,
            }];
            if replace_stage {
                effects.insert(
                    0,
                    Effect::RemoveModifier {
                        id: "hanya.back.stage".into(),
                        target: Target::SelfUnit,
                        from_any_source: false,
                    },
                );
            }
            if remove_haste {
                effects.push(Effect::RemoveModifier {
                    id: "hanya.e2".into(),
                    target: Target::SelfUnit,
                    from_any_source: false,
                });
            }
            s.mechanics.triggers.push(Trigger {
                event: BattleEvent::ActionEnd,
                owner: HANYA.into(),
                subject: Some(HANYA.into()),
                action: None,
                uses: 1,
                expires_on: None,
                duration: 0,
                effects,
            });
            let r = simulate(&s, 42).unwrap();
            let h = state(&r, HANYA);
            assert_eq!(h.revivals_left, 0);
            assert_eq!(
                h.modifiers.iter().any(|m| m.id == "hanya.e2"),
                !remove_haste
            );
            let haste = if remove_haste { 0. } else { 110. * 0.2 };
            close(h.speed, (200. + haste) * 1.43 * 2.);
        }
    }
}

#[test]
fn burden_settles_on_the_attack_that_phases_its_target() {
    for clear in [false, true] {
        let mut b = build(1215);
        b.traces.b2 = true;
        let mut s = base(b, 2);
        super::phase_first_enemy(&mut s, 30., clear);
        let mut steps = [
            (0, ActionKind::Skill, Some(FIRST)),
            (1, ActionKind::Basic, None),
            (0, ActionKind::Basic, Some(SECOND)),
        ];
        for turns in [2, 3] {
            s.max_actions = turns;
            let r = super::play(&s, &steps[..turns as usize]);
            let foe = state(&r, FIRST);
            close(foe.hp, 100000.);
            assert_eq!(r.ally_skill_points, if turns == 2 { 3 } else { 4 });
            assert!(!foe
                .modifiers
                .iter()
                .any(|m| matches!(m.id.as_str(), "hanya.announced" | "hanya.counted")));
            close(
                foe.dynamic_values[&"hanya.burden_remaining".into()],
                if clear { 0. } else { 1. },
            );
            close(foe.dynamic_values[&"hanya.burden_hits".into()], 0.);
        }
        // 下一阶段真正被击杀时，只有保留承负的敌人能再触发击杀行迹。
        s.mechanics.enemy_phases.get_mut(&FIRST).unwrap()[0].max_hp = 1.;
        steps[2].2 = Some(FIRST);
        let r = super::play(&s, &steps);
        assert_eq!(r.ally_skill_points, if clear { 4 } else { 5 });
    }
}

#[test]
fn burden_counts_separate_attack_instances_once_and_consumes_the_last_use_before_phase_change() {
    let mut s = base(build(1215), 1);
    s.max_actions = 4;
    // 战技、两次独立攻击组成的一招、普攻、再一招。只有最后一招触发转阶段。
    s.allies[1].actions[0].effects = vec![
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AllEnemies)]
        };
        2
    ];
    super::phase_first_enemy(&mut s, 70., false);
    let r = super::play(
        &s,
        &[
            (0, ActionKind::Skill, Some(FIRST)),
            (1, ActionKind::Basic, None),
            (0, ActionKind::Basic, Some(FIRST)),
            (1, ActionKind::Basic, None),
        ],
    );
    let foe = state(&r, FIRST);
    close(foe.hp, 100000.);
    close(foe.dynamic_values[&"hanya.burden_remaining".into()], 0.);
    assert!(!foe.modifiers.iter().any(|m| m.id == "hanya.burden"));
    assert_eq!(r.ally_skill_points, 5);
}

#[test]
fn back_burden_bonus_damage_phasing_the_target_does_not_block_the_next_use() {
    let mut s = war(1, 0, 0., 1);
    // 承负回点附伤跨阶段，下一次队友普攻应从零重新计数。
    super::phase_first_enemy(&mut s, 300., false);
    s.max_actions = 3;
    s.allies[1].stats.speed = 150.;
    s.allies[1].actions[0].effects.push(Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: None,
        target: Target::SelfUnit,
    });
    let r = simulate(&s, 42).unwrap();
    let foe = state(&r, FIRST);
    close(foe.dynamic_values[&"hanya.burden_remaining".into()], 2.);
    close(foe.dynamic_values[&"hanya.burden_hits".into()], 1.);
    assert_eq!(r.ally_skill_points, 4);
}

#[test]
fn burden_checks_the_actual_mark_when_a_phase_listener_empties_another_hp_bar() {
    for (clear, last) in [(false, false), (true, true), (true, false), (false, true)] {
        for early in [true, false] {
            let mut b = build(1215);
            b.traces.b2 = true;
            let mut s = base(b, 2);
            super::phase_first_enemy(&mut s, 30., clear);
            let phases = s.mechanics.enemy_phases.get_mut(&FIRST).unwrap();
            if !last {
                phases.push(phases[0].clone());
            }
            phases[0].max_hp = 1.;
            let hit = Trigger {
                uses: 1,
                ..Trigger::new(
                    ALLY_A,
                    BattleEvent::EnemyPhaseChanged,
                    vec![damage(10., Target::EventTarget)],
                )
            };
            if early {
                s.mechanics.triggers.insert(0, hit);
            } else {
                s.mechanics.register_trigger(hit);
            }
            s.max_actions = 2;
            let r = super::play(
                &s,
                &[
                    (0, ActionKind::Skill, Some(FIRST)),
                    (1, ActionKind::Basic, None),
                ],
            );
            let foe = state(&r, FIRST);
            assert_eq!(foe.alive, !last);
            assert_eq!(r.ally_skill_points, if last && !clear { 4 } else { 3 });
            if !last {
                assert_eq!(foe.modifiers.iter().any(|m| m.id == "hanya.burden"), !clear);
                close(
                    foe.dynamic_values[&"hanya.burden_remaining".into()],
                    if clear { 0. } else { 1. },
                );
            }
        }
    }
}
