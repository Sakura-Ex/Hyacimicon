//! 饮月。攻击力 10，远端靶区分扩散和全体攻击。
use super::enemy_loss as loss;
use crate::common::*;
use battle_core::decision::{Decision, DecisionPoint, Operation};
use battle_core::{
    content::*,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

const MOON: UnitId = UnitId(0);
const FRIEND: UnitId = UnitId(1);
const TERRA: UnitId = UnitId(2);
#[test]
fn standard_battle_ignores_currency_wars_combo_even_with_a_matching_variable() {
    let mut s = scene(build(1213), 3, TeamBuild::default());
    s.max_actions = 2;
    s.max_av = 101.;
    s.mechanics
        .dynamic_values
        .entry(MOON)
        .or_default()
        .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    assert_eq!(r.ally_skill_points, 0);
    close(
        state(&r, MOON).dynamic_values[&CURRENCY_WARS_COMBO_RATE.into()],
        1.,
    );
}

fn current_basic(s: &Scenario, d: &Decision) -> Operation {
    let mut basics = d
        .legal
        .iter()
        .filter(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == ActionKind::Basic);
    let current = basics.next().expect("one current basic");
    assert!(
        basics.next().is_none(),
        "future tiers must not be directly selectable"
    );
    current.clone()
}

#[test]
fn standard_battle_offers_only_the_current_basic_and_one_step_of_enhancement() {
    let s = scene(build(1213), 3, TeamBuild::default());
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = next_turn(&mut session);
    let op = current_basic(&s, &d);
    assert_eq!(s.allies[0].actions[op.action].sp_cost, 0);
    assert_eq!(d.legal.len(), 2);
}

#[test]
fn cancellation_and_illegal_targets_do_not_pay_or_trigger_actions() {
    let mut s = war(1, 2, ImbibitorLunaePath::Combo);
    // 用另一位队员的能量分别统计行动和实际支出事件。
    for (event, amount) in [
        (BattleEvent::ActionStart, 1.),
        (BattleEvent::SkillPointsSpent, 10.),
    ] {
        s.mechanics.triggers.push(Trigger {
            owner: FRIEND.into(),
            event,
            subject: Some(MOON.into()),
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Energy {
                target: Target::SelfUnit,
                amount,
            }],
        });
    }
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = enhance(&s, &mut session, 4, DecisionPoint::NormalTurn);
    let cancel = d
        .legal
        .iter()
        .find(|op| {
            s.allies[0].actions[op.action].id == s.mechanics.basic_enhancements[&MOON].cancel
        })
        .unwrap()
        .clone();
    let old = current_basic(&s, &d);
    assert!(session
        .submit_targeted(d.id, cancel.clone(), s.waves[0][2].id)
        .is_err());
    session.submit(d.id, Some(cancel)).unwrap();
    let reset = next_turn(&mut session);
    assert_eq!(
        s.allies[0].actions[current_basic(&s, &reset).action].sp_cost,
        0
    );
    assert_eq!(reset.observation.ally_skill_points, 2);
    let moon = reset
        .observation
        .units
        .iter()
        .find(|u| u.id == MOON)
        .unwrap();
    assert_eq!(
        moon.modifiers
            .iter()
            .find(|m| m.id == s.mechanics.skill_point_substitutes[&MOON])
            .unwrap()
            .stacks,
        2
    );
    assert!(session.submit(reset.id, Some(old)).is_err());
    strike(&s, &mut session, 4, DecisionPoint::NormalTurn);
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let r = session.into_result().unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, FRIEND).energy, 11.);
    close(state(&r, MOON).energy, 40.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn exhaustion_and_new_turn_reset_the_preview() {
    let mut s = scene(build(1213), 2, TeamBuild::default());
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    strike(&s, &mut session, 2, DecisionPoint::NormalTurn);
    let d = next_turn(&mut session);
    assert_eq!(d.observation.ally_skill_points, 0);
    assert_eq!(d.legal.len(), 1);
    let basic = current_basic(&s, &d);
    assert_eq!(s.allies[0].actions[basic.action].sp_cost, 0);
    session.submit(d.id, Some(basic)).unwrap();
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let r = session.into_result().unwrap();
    close(state(&r, MOON).energy, 55.);
    assert_eq!(r.ally_skill_points, 1);
}

#[test]
fn inserted_ultimate_resumes_the_same_preview_and_reprices_with_new_scales() {
    let mut b = build(1213);
    b.initial_energy = Some(140.);
    let mut s = scene(b, 2, TeamBuild::default());
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = enhance(&s, &mut session, 2, DecisionPoint::NormalTurn);
    let ult = d
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].kind == ActionKind::Ultimate)
        .unwrap()
        .clone();
    session
        .submit_targeted(d.id, ult, s.waves[0][2].id)
        .unwrap();
    let resumed = next_turn(&mut session);
    assert_eq!(resumed.point, DecisionPoint::NormalTurn);
    close(resumed.observation.now, d.observation.now);
    let basic = current_basic(&s, &resumed);
    assert_eq!(s.allies[0].actions[basic.action].sp_cost, 2);
    assert_eq!(resumed.observation.ally_skill_points, 2);
    session
        .submit_targeted(resumed.id, basic, s.waves[0][2].id)
        .unwrap();
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let r = session.into_result().unwrap();
    assert_eq!(r.ally_skill_points, 2);
    close(state(&r, MOON).energy, 40.);
}

#[test]
fn combo_waits_for_the_confirmed_basic_even_when_already_guaranteed() {
    let mut s = war(1, 1, ImbibitorLunaePath::Combo);
    s.mechanics
        .dynamic_values
        .get_mut(&MOON)
        .unwrap()
        .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    strike(&s, &mut session, 3, DecisionPoint::NormalTurn);
    let d = next_turn(&mut session);
    assert_eq!(d.point, DecisionPoint::ExtraTurn);
    let moon = d.observation.units.iter().find(|u| u.id == MOON).unwrap();
    close(moon.dynamic_values[&CURRENCY_WARS_COMBO_RATE.into()], 0.);
    assert_eq!(d.observation.ally_skill_points, 0);
    close(moon.energy, 40.);
    assert_eq!(s.allies[0].actions[current_basic(&s, &d).action].sp_cost, 0);
}

#[test]
fn policy_sees_each_step_and_can_stop_short_of_the_maximum() {
    let s = scene(build(1213), 3, TeamBuild::default());
    let mut seen = Vec::new();
    let mut policy = |point, obs: &battle_core::decision::Observation, legal: &[Operation]| {
        if point == DecisionPoint::Insert {
            return None;
        }
        let basic = legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].kind == ActionKind::Basic)
            .unwrap();
        let tier = s.allies[0].actions[basic.action].sp_cost;
        seen.push((tier, obs.ally_skill_points));
        if tier == 2 {
            Some(basic.clone())
        } else {
            legal.first().cloned()
        }
    };
    let r = battle_core::engine::simulate_with_policy(&s, 42, &mut || false, &mut policy).unwrap();
    assert_eq!(seen, [(0, 3), (1, 3), (2, 3)]);
    assert_eq!(r.ally_skill_points, 1);
    assert_eq!(r.actions, 1);
    close(state(&r, MOON).energy, 35.);
}

#[test]
fn malformed_selection_cannot_cycle_or_skip_tiers() {
    for fault in 0..3 {
        let mut s = scene(build(1213), 3, TeamBuild::default());
        let controls = &s.mechanics.basic_enhancements[&MOON];
        let actions = &mut s.allies[0].actions;
        let cancel = actions
            .iter()
            .position(|a| a.id == controls.cancel)
            .unwrap();
        match fault {
            0 => actions.swap(0, cancel),
            1 => actions.retain(|a| a.sp_cost != 2),
            _ => actions[cancel].energy_gain = 5.,
        }
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn twin_dragons_and_substitute_costs_survive_scenario_replay() {
    let mut s = paired(1, 3, vec![ImbibitorLunaePath::Summon], 160.);
    s.max_actions = 18;
    for foe in &mut s.waves[0] {
        foe.stats.max_hp = 1e8;
        foe.initial_hp = 1e8;
    }
    let file = battle_core::diagnostics::ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap())
        .unwrap();
    for seed in [1, 42, 123] {
        let r = simulate(&s, seed).unwrap();
        assert_eq!(r.actions, 18);
        let replay = simulate(&file.battle, seed).unwrap();
        assert_eq!(
            serde_json::to_value(r).unwrap(),
            serde_json::to_value(replay).unwrap()
        );
    }
}

#[test]
fn imaginary_weakness_crit_bonus_is_decided_per_enemy() {
    let mut b = build(1213);
    b.traces.b3 = true;
    let mut s = scene(b, 3, TeamBuild::default());
    s.allies[0].stats.crit_rate = 1.;
    for f in &s.waves[0] {
        let weaknesses = if f.id == s.waves[0][1].id {
            vec![battle_core::elements::Element::Imaginary]
        } else {
            vec![]
        };
        s.mechanics.natural_weaknesses.insert(f.id, weaknesses);
    }
    let mut session = BattleSession::new(&s, 42).unwrap();
    strike(&s, &mut session, 3, DecisionPoint::NormalTurn);
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let r = session.into_result().unwrap();
    close(loss(&r, 1) - loss(&r, 3), 26.1 * 0.24);
    close(loss(&r, 2), 143.1904);
}

#[test]
fn fourth_eidolon_keeps_roar_until_the_end_of_the_next_turn() {
    let second = |rank| {
        let mut b = build(1213);
        b.eidolons = rank;
        let mut s = scene(b, 3, TeamBuild::default());
        s.allies[0].stats.crit_rate = 1.;
        let first = simulate(&s, 42).unwrap();
        s.max_actions = 2;
        let both = simulate(&s, 42).unwrap();
        (0..5)
            .map(|i| loss(&both, i) - loss(&first, i))
            .sum::<f64>()
    };
    close(second(4) - second(3), 11. * 1.14 * 4. * 0.132);
}

#[test]
fn extra_rank_tracks_team_spending_and_preserves_multiple_thresholds() {
    for points in [4, 5, 10] {
        let mut b = build(1213);
        b.ex_rank = true;
        let mut s = scene(b, 0, TeamBuild::default());
        s.ally_skill_points = SkillPoints {
            initial: points,
            maximum: 10,
        };
        s.allies[1].stats.speed = 200.;
        s.allies[1].actions = vec![Action {
            kind: ActionKind::Skill,
            sp_cost: points,
            ..idle()
        }];
        s.max_av = 55.;
        s.max_actions = 10;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1 + u32::from(points / 5));
        close(state(&r, MOON).energy, f64::from(points / 5) * 5.);
        assert_eq!(r.ally_skill_points, 0);
        assert_eq!(loss(&r, 4) > 0., points >= 5);
    }
}

#[test]
fn teammate_ultimate_only_amplifies_the_next_full_basic_at_e6() {
    let with = |rank, charged| {
        let mut b = build(1213);
        b.eidolons = rank;
        let mut s = scene(b, 3, TeamBuild::default());
        if charged {
            s.allies[1].initial_energy = 100.;
            s.allies[1].actions.push(Action {
                id: "ally_ult".into(),
                kind: ActionKind::Ultimate,
                energy_cost: 100.,
                ..idle()
            });
            s.max_actions = 2;
        }
        let r = simulate(&s, 42).unwrap();
        (0..5).map(|i| loss(&r, i)).sum::<f64>()
    };
    close(with(5, true), with(5, false));
    close(with(6, true) / with(6, false), 1.2);
}

#[test]
fn healing_branch_increases_the_companions_speed_and_front_shield() {
    let first = |path| {
        let s = paired(1, 0, vec![path], 160.);
        let r = simulate(&s, 42).unwrap();
        (s.allies[2].stats.speed, state(&r, FRIEND).shield)
    };
    let normal = first(ImbibitorLunaePath::Counter);
    let healed = first(ImbibitorLunaePath::Healing);
    assert!(normal.1 > 0.);
    assert!(healed.0 > normal.0);
    close(healed.1, 604.4 * 0.8 * 3.);
}

fn enhance(
    s: &Scenario,
    session: &mut BattleSession<'_>,
    layers: u8,
    point: DecisionPoint,
) -> Decision {
    let mut d = next_turn(session);
    let before = d.observation.clone();
    for tier in 0..=layers {
        assert_eq!(d.point, point);
        let basic = current_basic(s, &d);
        assert_eq!(s.allies[0].actions[basic.action].sp_cost, tier);
        assert_eq!(d.observation.ally_skill_points, before.ally_skill_points);
        close(d.observation.now, before.now);
        assert_eq!(d.observation.units.len(), before.units.len());
        for (a, b) in d.observation.units.iter().zip(&before.units) {
            assert_eq!(a.id, b.id);
            close(a.hp, b.hp);
            close(a.energy, b.energy);
            assert_eq!(
                a.dynamic_values.get(&CURRENCY_WARS_COMBO_RATE.into()),
                b.dynamic_values.get(&CURRENCY_WARS_COMBO_RATE.into())
            );
            assert_eq!(
                a.dynamic_values.get(&"twin_dragons.charge".into()),
                b.dynamic_values.get(&"twin_dragons.charge".into())
            );
        }
        if tier == layers {
            break;
        }
        let step = d.legal[0].clone();
        assert_ne!(step, basic);
        session.submit(d.id, Some(step)).unwrap();
        let BattleStep::Decision(next) = session.advance().unwrap() else {
            panic!("enhancement ended the turn")
        };
        assert_ne!(d.id, next.id);
        d = next.clone();
    }
    d
}

fn strike(s: &Scenario, session: &mut BattleSession<'_>, layers: u8, point: DecisionPoint) {
    let d = enhance(s, session, layers, point);
    session
        .submit_targeted(d.id, current_basic(s, &d), s.waves[0][2].id)
        .unwrap();
}

fn next_turn(session: &mut BattleSession<'_>) -> Decision {
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        if d.point != battle_core::decision::DecisionPoint::Insert {
            return d.clone();
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    panic!("missing turn")
}

#[test]
fn ten_paid_points_guarantee_a_combo_and_six_fresh_scales_before_selection() {
    let mut s = war(3, 5, ImbibitorLunaePath::Combo);
    for f in &mut s.waves[0] {
        f.stats.max_hp = 1e8;
        f.initial_hp = 1e8;
    }
    s.max_actions = 2;
    let mut session = BattleSession::new(&s, 42).unwrap();
    strike(&s, &mut session, 13, DecisionPoint::NormalTurn);
    strike(&s, &mut session, 6, DecisionPoint::ExtraTurn);
    assert!(!matches!(
        session.advance().unwrap(),
        BattleStep::Decision(_)
    ));
    let r = session.into_result().unwrap();
    close(
        state(&r, MOON).dynamic_values[&CURRENCY_WARS_COMBO_RATE.into()],
        0.,
    );
    assert_eq!(r.ally_skill_points, 0);
    close(r.elapsed_av, 100.);
}

#[test]
fn two_actions_charge_the_joint_attack_once_and_shield_only_the_front() {
    for (path, shield) in [
        (ImbibitorLunaePath::Counter, 300.),
        (ImbibitorLunaePath::Summon, 550.),
    ] {
        let mut s = war(1, 0, path);
        assert_eq!(s.allies.len(), 3);
        let back = s.allies[2].id;
        assert!(s.mechanics.automatic_allies.contains(&back));
        let before = simulate(&s, 42).unwrap();
        close(state(&before, FRIEND).shield, 0.);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, FRIEND).shield, shield);
        close(state(&r, back).shield, 0.);
        close(
            state(&r, back).dynamic_values[&"twin_dragons.charge".into()],
            0.,
        );
        assert!((0..5).all(|i| loss(&r, i) > 0.));
    }
}

#[test]
fn imbibitor_alone_does_not_add_units_or_infer_paths_from_stars() {
    let mut b = build(121302);
    b.stars = 3;
    let s = scene(b, 0, TeamBuild::default());
    assert_eq!(s.allies.len(), 2);
    assert!(s.mechanics.traditional_summons.is_empty());
    assert!(!s
        .mechanics
        .dynamic_values
        .get(&MOON)
        .is_some_and(|v| v.contains_key(&CURRENCY_WARS_COMBO_RATE.into())));
    assert!(s.allies[0]
        .actions
        .iter()
        .all(|a| a.kind != ActionKind::FollowUp));
    assert_eq!(simulate(&s, 42).unwrap().actions, 1);
}

fn pair(imbibitor: UnitId, companion: UnitId) -> TwinDragonsBuild {
    TwinDragonsBuild {
        imbibitor,
        companion,
        level_base_attack: 1.,
    }
}

#[test]
fn missing_companion_is_rejected_instead_of_synthesized() {
    let mut s = super::quantum_scene(vec![(unit(MOON, 100.), BattleRow::Front)], 1);
    let before = format!("{s:?}");
    assert!(s
        .install_lineup(
            &[build(121302)],
            TeamBuild {
                twin_dragons: Some(pair(MOON, TERRA)),
                ..Default::default()
            }
        )
        .is_err());
    assert_eq!(format!("{s:?}"), before);
}

#[test]
fn skill_point_limit_overflow_leaves_the_lineup_reusable() {
    let mut s = super::quantum_scene(vec![(unit(MOON, 100.), BattleRow::Front)], 1);
    let mut moon = build(121302);
    moon.stars = 3;
    let roster = [moon];
    // 三星先给五点上限，强化层数还要容纳八层逆鳞。
    for (limit, error) in [
        (u8::MAX - 4, "skill point maximum overflow"),
        (u8::MAX - 5, "too many enhanced basic tiers"),
    ] {
        s.ally_skill_points.maximum = limit;
        let before = format!("{s:?}");
        assert_eq!(
            s.install_lineup(&roster, TeamBuild::default()).unwrap_err(),
            error
        );
        assert_eq!(format!("{s:?}"), before);
    }
    s.ally_skill_points.maximum = 5;
    s.install_lineup(&roster, TeamBuild::default()).unwrap();
    assert_eq!(s.ally_skill_points.maximum, 10);
}

#[test]
fn two_roster_members_without_an_active_bond_do_not_gain_joint_charge() {
    let (terra, moon) = (UnitId(0), UnitId(1));
    let mut s = super::quantum_scene(
        vec![
            (unit(terra, 1.), BattleRow::Back),
            (unit(moon, 100.), BattleRow::Front),
        ],
        1,
    );
    let roster = [
        super::build_at(moon, 121302, Some(0.)),
        CharacterBuild::new(terra, 141402),
    ];
    s.install_lineup(&roster, TeamBuild::default()).unwrap();
    assert_eq!(s.allies.len(), 2);
    assert!(s.mechanics.automatic_allies.contains(&terra));
    close(s.allies[0].max_energy, 135.);
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, terra)
        .dynamic_values
        .contains_key(&"twin_dragons.charge".into()));
}

fn paired(stars: u8, sp: u8, paths: Vec<ImbibitorLunaePath>, speed: f64) -> Scenario {
    let mut b = build(121302);
    b.stars = stars;
    let mut back = CharacterBuild::new(TERRA, 141402);
    back.stars = stars;
    let mut s = super::quantum_scene(
        vec![
            (unit(MOON, 100.), BattleRow::Front),
            (unit(FRIEND, 1.), BattleRow::Front),
            (unit(TERRA, speed), BattleRow::Back),
        ],
        5,
    );
    s.ally_skill_points.initial = sp;
    let team = TeamBuild {
        imbibitor_lunae: paths,
        twin_dragons: Some(pair(MOON, TERRA)),
        ..Default::default()
    };
    s.install_lineup_with_fixed_allies(&[back, b], team)
        .unwrap();
    s
}
fn war(stars: u8, sp: u8, path: ImbibitorLunaePath) -> Scenario {
    paired(stars, sp, vec![path], 1.)
}

#[test]
fn preselected_extra_turn_can_use_scales_before_the_affordability_check() {
    let mut s = war(1, 0, ImbibitorLunaePath::Counter);
    let basic = s.allies[0]
        .actions
        .iter()
        .find(|a| a.sp_cost == 3)
        .unwrap()
        .id
        .clone();
    s.mechanics.triggers.push(Trigger {
        owner: MOON.into(),
        event: BattleEvent::BattleStart,
        subject: None,
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some(basic),
            target: Target::SelfUnit,
        }],
    });
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 0.);
    close(state(&r, MOON).energy, 40.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn all_four_explicit_paths_apply_together() {
    use ImbibitorLunaePath::*;
    for paths in [
        vec![Summon, Combo, Counter, Healing],
        vec![Counter, Healing, Combo, Summon],
    ] {
        let mut s = paired(3, 0, paths, 9.6);
        assert!(s.mechanics.dynamic_values[&MOON].contains_key(&CURRENCY_WARS_COMBO_RATE.into()));
        assert!(s.allies[0]
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::FollowUp));
        close(s.allies[2].stats.speed, 14.4);
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e8;
            foe.initial_hp = 1e8;
        }
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, FRIEND).shield, 800.);
    }
}

#[test]
fn legal_costs_include_start_of_turn_scales_but_only_real_points_leave_the_pool() {
    for (stars, sp, max_cost, chosen, left) in [
        (1, 2, 4, 1, 2),
        (1, 2, 4, 4, 0),
        (2, 5, 7, 5, 2),
        (3, 5, 13, 12, 1),
    ] {
        let s = war(stars, sp, ImbibitorLunaePath::Counter);
        assert_eq!(s.ally_skill_points.maximum, if stars == 3 { 10 } else { 5 });
        assert_eq!(s.ally_skill_points.initial, sp);
        assert_eq!(
            (s.enemy_skill_points.initial, s.enemy_skill_points.maximum),
            (0, 5)
        );
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = enhance(&s, &mut session, chosen, DecisionPoint::NormalTurn);
        assert_eq!(
            d.legal.first() == Some(&current_basic(&s, &d)),
            chosen == max_cost
        );
        session
            .submit_targeted(d.id, current_basic(&s, &d), s.waves[0][2].id)
            .unwrap();
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let r = session.into_result().unwrap();
        assert_eq!(r.ally_skill_points, left);
        assert_eq!(loss(&r, 0) > 0., chosen > 3);
        if chosen == 4 {
            // 六级主倍率 500% + 90%，副倍率 180% + 45%。亢心按各段权重折算。
            close(loss(&r, 2) / loss(&r, 0), 5.9 * 1.3018 / (2.25 * 1.45));
        }
    }
}

#[test]
fn counter_counts_complete_attacks_and_returns_fire_to_the_fifth_attacker() {
    for count in [4, 5, 6, 10] {
        let mut s = war(1, 0, ImbibitorLunaePath::Counter);
        let f = &mut s.waves[0][3];
        f.stats.speed = 200.;
        f.actions = vec![action(
            "flurry",
            vec![
                Effect::AttackInstance {
                    effects: vec![damage(1., Target::AllEnemies); 3]
                };
                count
            ],
        )];
        s.max_av = 55.;
        s.max_actions = 20;
        let r = simulate(&s, 42).unwrap();
        if count == 4 {
            close(loss(&r, 3), 0.);
        } else {
            // 第二次反击使双龙吟从 8 到 12，所有目标额外受到 15 + 15。
            let joint = if count == 10 { 30. } else { 0. };
            close((loss(&r, 3) - joint) / (loss(&r, 0) - joint), 640. / 240.);
            assert!(loss(&r, 0) > 0.);
            close(loss(&r, 0), loss(&r, 4));
        }
        assert_eq!(r.actions, 1 + (count / 5) as u32);
    }
}

#[test]
fn fourth_hit_already_uses_the_first_crit_damage_stack() {
    let mut s = scene(build(1213), 3, TeamBuild::default());
    s.allies[0].stats.crit_rate = 1.;
    let r = simulate(&s, 42).unwrap();
    let main = (0..5).map(|i| loss(&r, i)).fold(0., f64::max);
    // 叱咤在第 4 至 7 段攻击前依次增加 12%、24%、36%、48%。
    close(main, 65.09 * 2. + 13.0104);
}

#[test]
fn ultimate_scales_pay_first_without_inventing_a_skill_point() {
    for (rank, sp, left, energy) in [(0, 0, 0, 40.), (0, 2, 1, 45.), (2, 2, 2, 45.)] {
        let mut b = build(1213);
        b.eidolons = rank;
        b.initial_energy = Some(140.);
        let mut s = scene(b, sp, TeamBuild::default());
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 2);
        assert_eq!(r.ally_skill_points, left);
        close(state(&r, MOON).energy, energy);
    }
}

#[test]
fn technique_supplies_a_scale_and_opening_trace_adds_energy() {
    let mut b = build(1213);
    b.technique = true;
    b.traces.b1 = true;
    let r = simulate(&scene(b, 0, TeamBuild::default()), 42).unwrap();
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, MOON).energy, 45.);
    assert!((0..5).all(|i| loss(&r, i) >= 11.99999));
}

#[test]
fn back_row_keeps_imbibitor_without_actions_or_skill_point_substitutes() {
    let mut s = super::quantum_scene(vec![(unit(MOON, 100.), BattleRow::Back)], 1);
    s.mechanics.ally_positions = vec![BattlePosition::Line {
        row: BattleRow::Back,
        slot: 0,
    }];
    s.install_lineup(&[build(121302)], TeamBuild::default())
        .unwrap();
    assert_eq!(s.allies.len(), 1);
    assert!(s.mechanics.roster_only.contains(&0));
    assert!(s.allies[0].actions.is_empty());
    assert!(s.mechanics.skill_point_substitutes.is_empty());
}

fn build(id: u32) -> CharacterBuild {
    super::build_at(MOON, id, Some(0.))
}
fn scene(b: CharacterBuild, sp: u8, team: TeamBuild) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(MOON, 100.), BattleRow::Front),
            (unit(FRIEND, 1.), BattleRow::Front),
        ],
        5,
    );
    if b.id == 1213 {
        s.mechanics.currency_wars.clear();
    }
    s.ally_skill_points.initial = sp;
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    s
}
#[test]
fn war_unenhanced_basic_applies_the_correction_once() {
    for (stars, strength) in [(1, 2.), (2, 3.2), (3, 20.)] {
        let mut b = build(121302);
        b.stars = stars;
        let s = scene(b, 0, TeamBuild::default());
        let mut session = BattleSession::new(&s, 42).unwrap();
        strike(&s, &mut session, 0, DecisionPoint::NormalTurn);
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let result = session.into_result().unwrap();
        // 零魂普攻两段各 50%，第二段吃一层亢心。S2 基础修正 +125%。
        close(loss(&result, 2), (5. + 5. * 1.14) * strength * 2.25);
    }
}

#[test]
fn auto_compares_the_current_basic_against_enhancement_at_one_point() {
    for (id, unbroken, reserve, left) in [
        (1213, false, false, 2),
        (1213, true, false, 0),
        (121302, false, false, 0),
        (121302, false, true, 1),
    ] {
        let mut s = scene(build(id), 1, TeamBuild::default());
        for enemy in &mut s.waves[0] {
            enemy.stats.toughness_broken = !unbroken;
        }
        if reserve {
            s.mechanics
                .auto_profiles
                .entry(FRIEND)
                .or_default()
                .tags
                .insert(AutoTag::AlwaysNeedsPoint);
        }
        assert_eq!(s.mechanics.ultimate_priority[&MOON], 30);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
    }
}

#[test]
fn base_auto_compares_scores_and_caps_at_three() {
    for (sp, left, energy, primary, side) in [
        (0, 1, 20., 10.7, 0.),
        (1, 2, 20., 10.7, 0.),
        (2, 0, 35., 45.6, 8.1),
        (3, 0, 40., 65.09, 26.1),
        (5, 2, 40., 65.09, 26.1),
    ] {
        let s = scene(build(1213), sp, TeamBuild::default());
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, left);
        close(state(&r, MOON).energy, energy);
        let mut dmg: Vec<_> = (0..5).map(|i| loss(&r, i)).collect();
        dmg.sort_by(f64::total_cmp);
        close(dmg[4], primary);
        close(dmg[3], side);
        close(dmg[1], 0.);
    }
}
#[test]
fn talent_advances_once_after_each_hit_even_when_three_enemies_take_damage() {
    for rank in [0, 1] {
        let mut b = build(1213);
        b.eidolons = rank;
        let s = scene(b, 3, TeamBuild::default());
        let mut session = BattleSession::new(&s, 42).unwrap();
        strike(&s, &mut session, 3, DecisionPoint::NormalTurn);
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let r = session.into_result().unwrap();
        let (main, splash) = if rank == 0 {
            (65.09, 26.1)
        } else {
            (78.7, 33.3)
        };
        for (i, x) in [0., splash, main, splash, 0.].into_iter().enumerate() {
            close(loss(&r, i), x);
        }
    }
}

#[test]
fn duplicate_charge_rejects_the_whole_pair_and_allows_retry() {
    use BattleRow::{Back, Front};
    let (terra, moon) = (UnitId(0), UnitId(1));
    let mut s = super::quantum_scene(vec![(unit(terra, 1.), Back), (unit(moon, 100.), Front)], 1);
    let roster = [
        super::build_at(moon, 121302, Some(0.)),
        CharacterBuild::new(terra, 141402),
    ];
    let team = TeamBuild {
        twin_dragons: Some(pair(moon, terra)),
        ..Default::default()
    };
    let key = "twin_dragons.charge";
    for id in [moon, terra] {
        s.mechanics
            .dynamic_values
            .entry(id)
            .or_default()
            .insert(key.into(), 42.);
    }
    assert_eq!(
        super::rejected_install(&mut s, |s| s.install_lineup(&roster, team.clone())),
        "conflicting twin dragons charge"
    );
    s.mechanics
        .dynamic_values
        .get_mut(&terra)
        .unwrap()
        .remove(&key.into());
    s.install_lineup(&roster, team).unwrap();
    close(s.mechanics.dynamic_values[&moon][&key.into()], 42.);
    let listeners: Vec<_> = s
        .mechanics
        .triggers
        .iter()
        .filter(|t| t.event == BattleEvent::ActionEnd && t.owner == terra.into())
        .filter_map(|t| t.subject.clone())
        .collect();
    assert!(
        listeners.ends_with(&[moon.into(), terra.into()]),
        "{listeners:?}"
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, moon).dynamic_values[&key.into()], 42.);
}

#[test]
fn ex_rank_resumes_every_paid_group_after_follow_up_unlock() {
    let mut b = build(1213);
    b.ex_rank = true;
    let mut s = scene(b, 0, TeamBuild::default());
    s.ally_skill_points = SkillPoints {
        initial: 10,
        maximum: 10,
    };
    s.allies[1].stats.speed = 200.;
    s.allies[1].actions = vec![Action {
        kind: ActionKind::Skill,
        sp_cost: 10,
        ..idle()
    }];
    s.max_av = 55.;
    s.max_actions = 10;
    super::block_follow_until(&mut s, MOON, BattleEvent::BattleStart, None, FRIEND);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 3);
    close(
        state(&r, MOON).dynamic_values[&"imbibitor_lunae.spent".into()],
        0.,
    );
    close(state(&r, MOON).energy, 10.);
    assert_eq!(r.ally_skill_points, 0);
}

#[test]
fn forked_previews_at_every_rank_spend_only_the_confirmed_tier() {
    for id in [1213, 121302] {
        for rank in 0..=6 {
            for extra in [false, true] {
                let mut b = build(id);
                b.eidolons = rank;
                b.ex_rank = extra;
                let s = scene(b, 3, TeamBuild::default());
                let mut session = BattleSession::new(&s, 42).unwrap();
                let d = enhance(&s, &mut session, 1, DecisionPoint::NormalTurn);
                let mut fork = session.fork().unwrap();
                let first = current_basic(&s, &d);
                session
                    .submit_targeted(d.id, first, s.waves[0][0].id)
                    .unwrap();
                let cancel = d
                    .legal
                    .iter()
                    .find(|op| {
                        s.allies[0].actions[op.action].id
                            == s.mechanics.basic_enhancements[&MOON].cancel
                    })
                    .unwrap()
                    .clone();
                fork.submit(d.id, Some(cancel)).unwrap();
                strike(&s, &mut fork, 3, DecisionPoint::NormalTurn);
                let left = super::play_steps(&s, session, &[]);
                let right = super::play_steps(&s, fork, &[]);
                let free = usize::from(id == 121302);
                assert_eq!(left.ally_skill_points, 2 + free as u8);
                assert_eq!(right.ally_skill_points, 2 * free as u8);
                close(loss(&left, 2), 0.);
                assert!(loss(&left, 0) > 0.);
                assert!(loss(&right, 2) > loss(&right, 1));
                close(loss(&right, 0), 0.);
                close(left.elapsed_av, right.elapsed_av);
                assert_eq!(left.actions, 1);
                assert_eq!(right.actions, 1);
            }
        }
    }
}

#[test]
fn s2_e6_penetration_checks_the_skill_name_not_a_minimum_cost() {
    let run = |tier, charged| {
        let mut b = build(121302);
        b.eidolons = 6;
        let mut s = scene(b, 3, TeamBuild::default());

        if charged {
            s.allies[1].initial_energy = 100.;
            s.allies[1].actions.push(Action {
                id: "ally_ult".into(),
                kind: ActionKind::Ultimate,
                energy_cost: 100.,
                ..idle()
            });
            s.max_actions = 2;
        }
        let mut session = BattleSession::new(&s, 42).unwrap();
        if charged {
            let d = super::next_decision(&mut session);
            let op = d.legal.iter().find(|op| op.actor == 1).unwrap().clone();
            session.submit(d.id, Some(op)).unwrap();
        }
        strike(&s, &mut session, tier, DecisionPoint::NormalTurn);
        let r = super::play_steps(&s, session, &[]);
        loss(&r, 2)
    };
    for tier in [2, 3, 4, 5] {
        close(
            run(tier, true) / run(tier, false),
            if tier == 3 { 1.2 } else { 1. },
        );
    }
}

#[test]
fn blocked_fifth_attack_keeps_progress_until_a_counter_can_execute() {
    let mut s = war(1, 0, ImbibitorLunaePath::Counter);
    let f = &mut s.waves[0][3];
    let fourth_enemy = f.id;
    f.stats.speed = 200.;
    f.actions = vec![action(
        "flurry",
        vec![
            Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies); 2]
            };
            5
        ],
    )];
    super::block_follow_until(&mut s, MOON, BattleEvent::BattleStart, None, fourth_enemy);
    let next = &mut s.waves[0][2];
    next.stats.speed = 150.;
    next.actions = vec![action("next", vec![damage(1., Target::AllEnemies)])];
    s.max_actions = 10;
    s.max_av = 51.;
    let before = simulate(&s, 42).unwrap();
    close(loss(&before, 3), 0.);
    close(
        state(&before, MOON).dynamic_values[&"imbibitor_lunae.attacks_received".into()],
        5.,
    );
    s.max_av = 70.;
    let r = simulate(&s, 42).unwrap();
    assert!(loss(&r, 2) > loss(&r, 3));
    close(
        state(&r, MOON).dynamic_values[&"imbibitor_lunae.attacks_received".into()],
        1.,
    );
}

#[test]
fn over_three_preserves_e6_for_the_next_three_layer_strike() {
    let mut b = build(121302);
    b.eidolons = 6;
    let mut s = scene(b, 5, TeamBuild::default());
    s.allies[1].initial_energy = 100.;
    s.allies[1].actions.push(Action {
        id: "ally_ult".into(),
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..idle()
    });
    s.max_actions = 3;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut session);
    let ult = d.legal.iter().find(|op| op.actor == 1).unwrap().clone();
    session.submit(d.id, Some(ult)).unwrap();
    strike(&s, &mut session, 4, DecisionPoint::NormalTurn);
    let d = next_turn(&mut session);
    close(
        super::observed(&d, MOON).dynamic_values[&"imbibitor_lunae.e6".into()],
        1.,
    );
    strike(&s, &mut session, 3, DecisionPoint::NormalTurn);
    let r = super::play_steps(&s, session, &[]);
    close(
        state(&r, MOON).dynamic_values[&"imbibitor_lunae.e6".into()],
        0.,
    );
}
#[test]
fn auto_uses_distinct_health_curves_for_basic_and_enhanced_tiers() {
    for (points, primary) in [(0, 0), (1, 1), (2, 2), (3, 2)] {
        let mut s = scene(build(1213), points, TeamBuild::default());
        let hp = [100000., 15000., 70000., 30000., 40000.];
        for (enemy, v) in s.waves[0].iter_mut().zip(hp) {
            enemy.initial_hp = v;
            enemy.stats.toughness_broken = false;
        }
        let r = simulate(&s, 42).unwrap();
        let damage = |i: usize| hp[i] - state(&r, s.waves[0][i].id).hp;
        for i in 0..5 {
            if i != primary {
                assert!(damage(primary) > damage(i), "tier {points}, enemy {i}");
            }
        }
    }
}

#[test]
fn joint_attack_preserves_the_thirteenth_point() {
    let mut s = paired(1, 0, vec![], 55.);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, TERRA).dynamic_values[&"twin_dragons.charge".into()],
        1.,
    );
    close(state(&r, FRIEND).shield, 300. + 604.4 * 0.8);
}

#[test]
fn sparkle_and_both_dragons_use_the_final_capacity_in_either_installation_order() {
    use BattleRow::{Back, Front};
    const SPARKLE: UnitId = UnitId(1);
    for reverse in [false, true] {
        let mut s = super::quantum_scene(
            vec![
                (unit(MOON, 100.), Front),
                (unit(SPARKLE, 1.), Front),
                (unit(TERRA, 1.), Back),
            ],
            3,
        );
        let mut moon = build(121302);
        moon.stars = 3;
        let mut back = CharacterBuild::new(TERRA, 141402);
        back.stars = 3;
        let mut sparkle = super::build_at(SPARKLE, 130602, Some(0.));
        sparkle.eidolons = 4;
        let mut lineup = [moon, back, sparkle];
        if reverse {
            lineup.reverse();
        }
        s.ally_skill_points.initial = 5;
        s.install_lineup(
            &lineup,
            TeamBuild {
                twin_dragons: Some(pair(MOON, TERRA)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.ally_skill_points.maximum, 13);
        assert_eq!(
            s.allies[0]
                .actions
                .iter()
                .filter(|a| a.kind == ActionKind::Basic)
                .map(|a| a.sp_cost)
                .max(),
            Some(21)
        );
        // 自然回合提供三层，预置五层，刚好达到八层上限。
        s.mechanics.register_trigger(Trigger::new(
            MOON,
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "imbibitor_lunae.scales".into(),
                stacks: battle_core::expression::Expression::Constant { value: 5. },
                target: Target::SelfUnit,
            }],
        ));
        s.ally_skill_points.initial = 13;
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = enhance(&s, &mut session, 21, DecisionPoint::NormalTurn);
        session
            .submit_targeted(d.id, current_basic(&s, &d), s.waves[0][1].id)
            .unwrap();
        assert!(!matches!(
            session.advance().unwrap(),
            BattleStep::Decision(_)
        ));
        let result = session.into_result().unwrap();
        assert_eq!(result.ally_skill_points, 0);
        close(
            state(&result, TERRA).dynamic_values[&"twin_dragons.charge".into()],
            10.,
        );
    }
}

#[test]
fn summon_shield_adds_percentage_points_to_base_max_hp_rate() {
    for (star, rate) in [(1, 0.55), (2, 0.65), (3, 0.80)] {
        let mut s = war(star, 0, ImbibitorLunaePath::Summon);
        s.allies[1].stats.max_hp = 1730.;
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e8;
            foe.initial_hp = 1e8;
        }
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, FRIEND).shield, 1730. * rate);
    }
}
