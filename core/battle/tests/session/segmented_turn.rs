//! 初始主目标、当前段选敌和整次攻击完成分别结算。
mod death_window;
mod eligibility;

use crate::common::*;
use battle_core::{
    decision::{DecisionPoint, Operation},
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

fn hook(event: BattleEvent, effect: Effect) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects: vec![effect],
    }
}

fn opposing_segment(session: &mut BattleSession<'_>) -> (u64, Operation) {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing choice")
        };
        let seq = d.id;
        if d.point == DecisionPoint::SegmentTarget {
            return (seq, d.legal[0].clone());
        }
        let choice = (d.point == DecisionPoint::NormalTurn).then(|| d.legal[0].clone());
        session.submit(seq, choice).unwrap();
    }
}

#[test]
fn opposing_turn_offers_party_choice_without_replaying_the_prefix() {
    let mut enemy = unit(UnitId(2), 200.);
    enemy.actions = vec![action(
        "invite",
        vec![
            gain(Target::SelfUnit, 7.),
            Effect::ChoosePartyMember {
                effects: vec![gain(Target::ContextTarget, 15.)],
            },
            gain(Target::SelfUnit, 3.),
        ],
    )];
    let mut s = scenario(
        vec![unit(UnitId(0), 10.), unit(UnitId(1), 10.)],
        vec![vec![enemy]],
    );
    s.max_actions = 1;
    s.mechanics
        .target_scores
        .insert(UnitId(2), [(UnitId(1), 9.)].into());
    let auto = simulate(&s, 42).unwrap();
    close(state(&auto, UnitId(1)).energy, 15.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = opposing_segment(&mut session);
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [UnitId(0), UnitId(1)]
    );
    session
        .submit_targeted(id, op.clone(), UnitId(2))
        .unwrap_err();
    session.submit_targeted(id, op, UnitId(0)).unwrap();
    let result = done(session);
    close(state(&result, UnitId(0)).energy, 15.);
    close(state(&result, UnitId(1)).energy, 0.);
    close(state(&result, UnitId(2)).energy, 10.);
}

fn party_scene() -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 10.), unit(UnitId(1), 10.)],
        vec![vec![unit(UnitId(2), 200.)]],
    );
    s.max_actions = 1;
    s
}

#[test]
fn party_choice_runs_one_pair_of_hooks_only_after_a_valid_submission() {
    let hero = UnitId(0);
    let enemy = UnitId(2);
    let pick = Effect::ChoosePartyMember {
        effects: vec![gain(Target::ContextTarget, 5.)],
    };
    let mut s = party_scene();
    s.mechanics.target_scores.insert(enemy, [(hero, 9.)].into());
    observe_selection(&mut s, &pick);
    s.waves[0][0].actions = vec![action("invite", vec![pick])];

    close(state(&simulate(&s, 42).unwrap(), hero).energy, 16.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = opposing_segment(&mut session);
    session.submit_targeted(id, op.clone(), enemy).unwrap_err();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("missing selection after rejected input")
    };
    close(d.observation.units[0].energy, 0.);
    let mut automatic = session.fork().unwrap();
    automatic.submit(id, Some(op.clone())).unwrap();
    session.submit_targeted(id, op, hero).unwrap();
    for branch in [automatic, session] {
        close(state(&done(branch), hero).energy, 16.);
    }
}

#[test]
fn party_choice_rechecks_the_selected_member_after_start_callbacks() {
    let mut s = party_scene();
    let lock = restrict_turn(
        &mut s,
        "hidden",
        Permission::Target,
        Target::AllEnemies,
        None,
    );
    let pick = Effect::ChoosePartyMember {
        // 子效果给施放者回能，能区分跳过子任务与子任务本身找不到目标。
        effects: vec![gain(Target::SelfUnit, 5.)],
    };
    s.mechanics
        .register_trigger(Trigger::new(UnitId(2), pick.on_start(), vec![lock]));
    s.waves[0][0].actions = vec![action("invite", vec![pick, gain(Target::SelfUnit, 1.)])];
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = opposing_segment(&mut session);
    session.submit_targeted(id, op, UnitId(0)).unwrap();
    close(state(&done(session), UnitId(2)).energy, 1.);
}

fn observe_selection(s: &mut Scenario, selection: &Effect) {
    for (point, amount) in [(selection.on_start(), 1.), (selection.on_end(), 10.)] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            point,
            vec![gain(Target::SelfUnit, amount)],
        ));
    }
}

#[test]
fn naming_the_same_enemy_runs_the_selector_once_with_or_without_a_default() {
    for configured in [false, true] {
        let mut s = scored_segments(AutoSegmentTarget::Retain);
        if !configured {
            s.mechanics.automatic_actions.clear();
        }
        observe_selection(&mut s, &select());
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice_at(&mut session, DecisionPoint::NormalTurn);
        session.submit_targeted(id, op, UnitId(1)).unwrap();
        let (id, op) = segment(&mut session);
        for target in [None, Some(UnitId(1)), Some(UnitId(2))] {
            let mut branch = session.fork().unwrap();
            if let Some(target) = target {
                branch.submit_targeted(id, op.clone(), target).unwrap();
            } else {
                branch.submit(id, Some(op.clone())).unwrap();
            }
            let r = done(branch);
            close(state(&r, UnitId(0)).energy, 11.);
            let hp = if target == Some(UnitId(2)) {
                890.
            } else {
                889.
            };
            close(state(&r, UnitId(1)).hp, hp);
        }
    }
}

fn scored_ultimate(child: Effect) -> (Scenario, Effect) {
    let select = Effect::WithScoredEnemy {
        key: "score".into(),
        manual: true,
        effects: vec![child],
    };
    let mut s = scene(vec![select.clone()]);
    s.mechanics.triggers.clear();
    s.allies[0].initial_energy = 100.;
    let action = &mut s.allies[0].actions[0];
    action.kind = ActionKind::Ultimate;
    action.energy_cost = 100.;
    s.allies[0].actions.push(idle());
    (s, select)
}

#[test]
fn resuming_a_scored_ultimate_wraps_its_children_once() {
    let (mut s, select) = scored_ultimate(gain(Target::ContextTarget, 5.));
    observe_selection(&mut s, &select);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = choice_at(&mut session, DecisionPoint::Insert);
    session.submit(id, Some(op)).unwrap();
    let (id, op) = segment(&mut session);
    let mut explicit = session.fork().unwrap();
    explicit.submit_targeted(id, op.clone(), UnitId(2)).unwrap();
    session.submit(id, Some(op)).unwrap();
    for branch in [explicit, session] {
        let r = done(branch);
        close(state(&r, UnitId(0)).energy, 11.);
        close(
            state(&r, UnitId(1)).energy + state(&r, UnitId(2)).energy,
            5.,
        );
    }
}

#[test]
fn a_defeated_manual_target_skips_its_children_without_redirecting_the_segment() {
    // 群体回能可区分跳过整个子任务和子任务内部找不到原目标。
    let (ultimate, scored) = scored_ultimate(gain(Target::AllEnemies, 5.));
    let mut turn = scene(vec![
        damage(1., Target::AbilityTarget),
        select(),
        gain(Target::AbilityTarget, 5.),
    ]);
    turn.mechanics.triggers.clear();
    for (mut s, selector, point) in [
        (turn, select(), DecisionPoint::NormalTurn),
        (ultimate, scored, DecisionPoint::Insert),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            selector.on_start(),
            vec![damage(2000., Target::EnemyLowestHp)],
        ));
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            selector.on_end(),
            vec![gain(Target::AllEnemies, 2.)],
        ));
        s.allies[0].actions[0]
            .effects
            .push(gain(Target::AllEnemies, 1.));
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice_at(&mut session, point);
        session.submit(id, Some(op)).unwrap();
        let (id, op) = segment(&mut session);
        session.submit_targeted(id, op, UnitId(1)).unwrap();
        let r = done(session);
        close(state(&r, UnitId(1)).hp, 0.);
        // 已进入的选人节点正常收尾，再执行后续效果。没有转交的 5 点。
        close(state(&r, UnitId(2)).energy, 3.);
    }
}

#[test]
fn skipped_party_selection_does_not_automate_a_later_choice() {
    let mut s = party_scene();
    let lock = restrict_turn(
        &mut s,
        "hidden",
        Permission::Target,
        Target::AllEnemies,
        None,
    );
    let pick = Effect::ChoosePartyMember {
        effects: vec![gain(Target::ContextTarget, 15.)],
    };
    // 首个选人点无人可选，只有恢复后实际执行的一段报告起止。
    observe_selection(&mut s, &pick);
    s.waves[0][0].actions = vec![action(
        "invite",
        vec![
            lock,
            pick.clone(),
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::AllIncludingUnselectable,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![Effect::Dispel {
                    kind: StatusKind::Control,
                    count: None,
                    target: Target::ContextTarget,
                }],
            },
            gain(Target::SelfUnit, 7.),
            pick,
        ],
    )];
    check_resumed_choice(BattleSession::new(&s, 42).unwrap());
    #[cfg(feature = "diagnostics")]
    check_resumed_choice(BattleSession::new_player(&s, 42).unwrap());
}

fn check_resumed_choice(mut session: BattleSession<'_>) {
    let (id, op) = opposing_segment(&mut session);
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!()
    };
    assert_eq!(d.observation.segment_index, Some(3));
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [UnitId(0), UnitId(1)]
    );
    for (i, mut branch) in [session.fork().unwrap(), session].into_iter().enumerate() {
        branch.submit_targeted(id, op.clone(), UnitId(i)).unwrap();
        let r = done(branch);
        close(state(&r, UnitId(0)).energy, if i == 0 { 26. } else { 11. });
        close(state(&r, UnitId(1)).energy, if i == 1 { 15. } else { 0. });
        close(state(&r, UnitId(2)).energy, 7.);
    }
}

fn select() -> Effect {
    Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    }
}

fn scored_segments(mode: AutoSegmentTarget) -> Scenario {
    let mut s = scene(vec![
        damage(10., Target::AbilityTarget),
        select(),
        damage(1., Target::AbilityTarget),
    ]);
    s.mechanics.triggers.clear();
    let score = BlastScoring {
        element: battle_core::elements::Element::Fire,
        single: SingleAttackScoring::HighHealth,
        weights: [100, 0, 0],
        prefer_lowest_hp: false,
    };
    s.mechanics
        .break_blast_targets
        .insert(UnitId(0), [("split".into(), score)].into());
    s.mechanics
        .automatic_actions
        .entry(UnitId(0))
        .or_default()
        .entry("split".into())
        .or_default()
        .segment_target = Some(mode);
    s
}

#[test]
fn omitted_segment_uses_current_scores_or_keeps_the_previous_manual_target() {
    for (mode, hp) in [
        (AutoSegmentTarget::Rescore, [890., 999.]),
        (AutoSegmentTarget::Retain, [889., 1000.]),
    ] {
        let s = scored_segments(mode);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice_at(&mut session, DecisionPoint::NormalTurn);
        session.submit_targeted(id, op, UnitId(1)).unwrap();
        let (id, op) = segment(&mut session);
        assert_eq!(
            session.legal_primary_targets(id, &op).unwrap(),
            [UnitId(1), UnitId(2)]
        );
        let mut explicit = session.fork().unwrap();
        explicit.submit_targeted(id, op.clone(), UnitId(2)).unwrap();
        close(state(&done(explicit), UnitId(2)).hp, 999.);
        session.submit(id, Some(op)).unwrap();
        let result = done(session);
        assert_eq!(
            [state(&result, UnitId(1)).hp, state(&result, UnitId(2)).hp],
            hp
        );
    }
}

#[test]
fn segment_retention_falls_back_to_current_scores_and_leaves_default_selectors_alone() {
    let mut s = scored_segments(AutoSegmentTarget::Retain);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 989.);
    let mut legacy = s.clone();
    legacy.mechanics.automatic_actions.clear();
    close(state(&simulate(&legacy, 42).unwrap(), UnitId(1)).hp, 899.);
    s.waves[0].push(unit(UnitId(3), 1.));
    let hide = restrict_turn(
        &mut s,
        "hide",
        Permission::Target,
        Target::AbilityTarget,
        None,
    );
    s.allies[0].actions[0].effects.insert(1, hide);
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(3)).hp, 999.);
}

#[test]
fn new_taunt_restricts_manual_and_automatic_segments_before_retention_or_scoring() {
    for mode in [AutoSegmentTarget::Retain, AutoSegmentTarget::Rescore] {
        let mut s = scored_segments(mode);
        let taunt = timed_status(
            &mut s,
            "taunt",
            StatusKind::Debuff,
            2,
            &[battle_core::modifiers::Property::ForcedTaunt],
            None,
            Target::EnemyAuraRecipients,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::DamageResolved,
            vec![taunt],
        ));
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice_at(&mut session, DecisionPoint::NormalTurn);
        session.submit(id, Some(op)).unwrap();
        let (id, op) = segment(&mut session);
        assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [UnitId(1)]);
        let error = session
            .submit_targeted(id, op.clone(), UnitId(2))
            .unwrap_err();
        assert!(error.contains("enemy"), "{error}");
        session.submit(id, Some(op)).unwrap();
        for r in [done(session), simulate(&s, 42).unwrap()] {
            close(state(&r, UnitId(1)).hp, 899.);
            close(state(&r, UnitId(2)).hp, 990.);
        }
    }
}

#[test]
fn deterministic_segment_leaves_the_first_random_draw_for_the_next_hit() {
    for mode in [AutoSegmentTarget::Retain, AutoSegmentTarget::Rescore] {
        let mut s = scored_segments(mode);
        let effects = &mut s.allies[0].actions[0].effects;
        effects[1] = Effect::SelectNextEnemy {
            target: Target::EnemyRandomUniform,
        };
        effects.push(damage(50., Target::EnemyRandomUniform));
        let mut control = s.clone();
        control.allies[0].actions[0].effects.remove(1);
        control.mechanics.automatic_actions.clear();
        for seed in 0..16 {
            let result = simulate(&s, seed).unwrap();
            let reference = simulate(&control, seed).unwrap();
            for target in [UnitId(1), UnitId(2)] {
                assert_eq!(
                    state(&result, target).hp,
                    state(&reference, target).hp,
                    "{mode:?} seed={seed}"
                );
            }
        }
    }
}

#[test]
fn segment_rule_requires_scoring_and_an_enemy_selection_point() {
    let mut s = scored_segments(AutoSegmentTarget::Retain);
    let mut missing = s.clone();
    missing.mechanics.break_blast_targets.clear();
    s.allies[0].actions[0].effects.remove(1);
    for invalid in [missing, s] {
        let error = simulate(&invalid, 42).unwrap_err();
        assert!(error.contains("invalid automatic segment"), "{error}");
    }
}

fn gain(target: Target, amount: f64) -> Effect {
    Effect::Energy { target, amount }
}

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("split", effects)];
    let mut first = unit(UnitId(1), 1.);
    first.initial_hp = 900.;
    let mut s = scenario(vec![hero], vec![vec![first, unit(UnitId(2), 1.)]]);
    s.max_actions = 1;
    s.mechanics.triggers.push(hook(
        BattleEvent::BattleStart,
        Effect::Request {
            kind: RequestKind::ExtraTurn,
            action: Some("split".into()),
            target: Target::SelfUnit,
        },
    ));
    s
}

fn segment(session: &mut BattleSession<'_>) -> (u64, Operation) {
    choice_at(session, DecisionPoint::SegmentTarget)
}

fn choice_at(session: &mut BattleSession<'_>, point: DecisionPoint) -> (u64, Operation) {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing {point:?} choice");
        };
        if d.point == point {
            return (d.id, d.legal[0].clone());
        }
        let id = d.id;
        assert_eq!(d.point, DecisionPoint::Insert);
        session.submit(id, None).unwrap();
    }
}

fn done(mut session: BattleSession<'_>) -> BattleResult {
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    session.into_result().unwrap()
}

#[test]
fn enemy_segment_drops_initial_ally_weights_and_rejects_a_friendly_hit() {
    let mut s = scene(vec![
        gain(Target::AbilityTarget, 20.),
        select(),
        damage(100., Target::AbilityTarget),
    ]);
    s.mechanics
        .ally_target_actions
        .insert(UnitId(0), ["split".into()].into());
    s.mechanics.ally_target_weights.insert(
        UnitId(0),
        [("split".into(), [(UnitId(0), 1.)].into())].into(),
    );
    for preselected in [true, false] {
        if !preselected {
            s.mechanics.triggers.clear();
        }
        let auto = simulate(&s, 42).unwrap();
        close(state(&auto, UnitId(0)).energy, 20.);
        close(state(&auto, UnitId(1)).hp, 800.);
        let mut session = BattleSession::new(&s, 42).unwrap();
        if !preselected {
            let (id, op) = choice_at(&mut session, DecisionPoint::NormalTurn);
            assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [UnitId(0)]);
            session.submit_targeted(id, op, UnitId(0)).unwrap();
        }
        let (id, op) = segment(&mut session);
        assert_eq!(
            session.legal_primary_targets(id, &op).unwrap(),
            [UnitId(1), UnitId(2)]
        );
        let error = session
            .submit_targeted(id, op.clone(), UnitId(0))
            .unwrap_err();
        assert!(error.contains("enemy"), "{error}");
        session.submit_targeted(id, op, UnitId(2)).unwrap();
        let result = done(session);
        close(state(&result, UnitId(0)).hp, 1000.);
        close(state(&result, UnitId(0)).energy, 20.);
        close(state(&result, UnitId(2)).hp, 900.);
    }
}

#[test]
fn manual_opening_and_next_segment_accept_independent_enemies() {
    let mut s = scene(vec![
        damage(10., Target::AbilityTarget),
        select(),
        damage(1., Target::AbilityTarget),
    ]);
    s.mechanics.triggers.clear();
    let mut session = BattleSession::new(&s, 1).unwrap();
    let (id, op) = choice_at(&mut session, DecisionPoint::NormalTurn);
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [UnitId(1), UnitId(2)]
    );
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    let (id, op) = segment(&mut session);
    session.submit_targeted(id, op, UnitId(1)).unwrap();
    let result = done(session);
    close(state(&result, UnitId(1)).hp, 899.);
    close(state(&result, UnitId(2)).hp, 990.);
}

#[test]
fn attack_completion_refers_to_the_original_target_across_a_fork() {
    let mut s = scene(vec![
        damage(100., Target::AbilityTarget),
        select(),
        damage(100., Target::AbilityTarget),
    ]);
    s.mechanics.triggers.push(hook(
        BattleEvent::AttackCompleted,
        gain(Target::EventTarget, 10.),
    ));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = segment(&mut session);
    let mut fork = session.fork().unwrap();
    session.submit_targeted(id, op.clone(), UnitId(2)).unwrap();
    fork.submit(id, Some(op)).unwrap();
    for result in [done(session), done(fork)] {
        close(state(&result, UnitId(1)).energy, 10.);
        close(state(&result, UnitId(2)).energy, 0.);
    }
}

#[test]
fn manual_attack_finishes_before_resource_only_segments() {
    let mut s = scene(vec![
        damage(100., Target::AbilityTarget),
        Effect::AttackFinish,
        select(),
        gain(Target::AbilityTarget, 3.),
    ]);
    s.mechanics.triggers.push(hook(
        BattleEvent::AttackCompleted,
        gain(Target::SelfUnit, 10.),
    ));
    let auto = simulate(&s, 42).unwrap();
    close(state(&auto, UnitId(0)).energy, 10.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = segment(&mut session);
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("lost segment")
    };
    close(d.observation.units[0].energy, 10.);
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    let result = done(session);
    close(state(&result, UnitId(0)).energy, 10.);
    close(state(&result, UnitId(2)).energy, 3.);
}

#[test]
fn attack_groups_spanning_two_targets_still_complete_once() {
    let mut s = scene(vec![
        damage(100., Target::AbilityTarget),
        Effect::AttackFinish,
        select(),
        damage(100., Target::AbilityTarget),
        Effect::AttackFinish,
    ]);
    s.mechanics.triggers.extend([
        hook(BattleEvent::AfterAttack, gain(Target::EventTarget, 1.)),
        hook(BattleEvent::AttackCompleted, gain(Target::EventTarget, 10.)),
    ]);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = segment(&mut session);
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    let result = done(session);
    close(state(&result, UnitId(1)).energy, 11.);
    close(state(&result, UnitId(2)).energy, 1.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn replay_lists_enemies_for_a_segment_without_a_damage_target() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;
    let mut s = scene(vec![
        damage(10., Target::AllEnemies),
        select(),
        gain(Target::AbilityTarget, 3.),
    ]);
    observe_selection(&mut s, &select());
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    for target in [None, Some(UnitId(1)), Some(UnitId(2))] {
        let mut choice = json!({"kind":"action","actor":0,"action":"split"});
        if let Some(name) = target {
            choice["target"] = json!(name);
        }
        let script: ReplayScript = serde_json::from_value(json!({"schema_version":1,"steps":[
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"segment_target","choice":choice}
        ]}))
        .unwrap();
        let report = replay(&file, 42, &script).unwrap();
        close(state(report.battle_result(), UnitId(0)).energy, 11.);
        let steps = serde_json::to_value(&report).unwrap();
        assert_eq!(
            steps["steps"][1]["legal"][0]["primary_targets"],
            json!([UnitId(1), UnitId(2)])
        );
        close(
            state(report.battle_result(), target.unwrap_or(UnitId(1))).energy,
            3.,
        );
    }
}

#[test]
fn an_invalid_selector_cannot_be_bypassed_by_a_manual_target() {
    let s = scene(vec![
        damage(10., Target::AbilityTarget),
        Effect::SelectNextEnemy {
            target: Target::AllAllies,
        },
        damage(20., Target::AbilityTarget),
    ]);
    let error = simulate(&s, 42).unwrap_err();
    let mut session = BattleSession::new(&s, 42).unwrap();
    loop {
        match session.advance() {
            Ok(BattleStep::Decision(d)) => {
                assert_eq!(d.point, DecisionPoint::Insert);
                let id = d.id;
                session.submit(id, None).unwrap();
            }
            Err(message) => {
                assert_eq!(message, error);
                break;
            }
            Ok(BattleStep::Finished(_)) => panic!("invalid selector was accepted"),
        }
    }
}

#[test]
fn a_scored_ultimate_completes_a_manually_ended_attack_with_no_tail() {
    let mut s = scene(vec![Effect::WithScoredEnemy {
        key: "score".into(),
        manual: true,
        effects: vec![damage(100., Target::ContextTarget), Effect::AttackFinish],
    }]);
    s.mechanics.triggers = vec![hook(
        BattleEvent::AttackCompleted,
        gain(Target::SelfUnit, 10.),
    )];
    s.allies[0].initial_energy = 100.;
    let action = &mut s.allies[0].actions[0];
    action.kind = ActionKind::Ultimate;
    action.energy_cost = 100.;
    s.allies[0].actions.push(idle());
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(0)).energy, 10.);
    assert_eq!(result.actions, 1);
}

#[test]
fn scoring_another_enemy_keeps_the_attack_open_with_either_selection_mode() {
    for manual in [false, true] {
        let mut s = scene(vec![
            damage(100., Target::EnemyLowestHp),
            Effect::AttackFinish,
            Effect::WithScoredEnemy {
                key: "score".into(),
                manual,
                effects: vec![gain(Target::SelfUnit, -10.)],
            },
        ]);
        s.mechanics.triggers = vec![hook(
            BattleEvent::AttackCompleted,
            gain(Target::SelfUnit, 10.),
        )];
        s.allies[0].initial_energy = 100.;
        let action = &mut s.allies[0].actions[0];
        action.kind = ActionKind::Ultimate;
        action.energy_cost = 100.;
        s.allies[0].actions.push(idle());
        let result = simulate(&s, 42).unwrap();
        close(state(&result, UnitId(1)).hp, 800.);
        close(state(&result, UnitId(0)).energy, 10.);
        assert_eq!(result.actions, 1);
    }
}

#[test]
fn a_resource_only_loop_sees_the_completed_attack_before_the_next_selection() {
    let mut s = scene(vec![
        damage(100., Target::AbilityTarget),
        Effect::AttackFinish,
        select(),
        Effect::Repeat {
            count: battle_core::expression::Expression::Constant { value: 1. },
            effects: vec![gain(Target::SelfUnit, -10.)],
        },
    ]);
    s.mechanics.triggers.push(hook(
        BattleEvent::AttackCompleted,
        gain(Target::SelfUnit, 10.),
    ));
    let auto = simulate(&s, 42).unwrap();
    close(state(&auto, UnitId(0)).energy, 0.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = segment(&mut session);
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("lost segment")
    };
    close(d.observation.units[0].energy, 10.);
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    close(state(&done(session), UnitId(0)).energy, 0.);
}

#[test]
fn an_attack_inside_a_loop_keeps_the_completion_window_open() {
    let mut s = scene(vec![
        damage(100., Target::AbilityTarget),
        Effect::AttackFinish,
        select(),
        Effect::Repeat {
            count: battle_core::expression::Expression::Constant { value: 1. },
            effects: vec![
                gain(Target::SelfUnit, -10.),
                damage(100., Target::AbilityTarget),
                Effect::AttackFinish,
            ],
        },
    ]);
    s.mechanics.triggers.push(hook(
        BattleEvent::AttackCompleted,
        gain(Target::SelfUnit, 10.),
    ));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = segment(&mut session);
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("lost segment")
    };
    close(d.observation.units[0].energy, 0.);
    session.submit_targeted(id, op, UnitId(2)).unwrap();
    let r = done(session);
    close(state(&r, UnitId(0)).energy, 10.);
    close(state(&r, UnitId(2)).hp, 900.);
}

#[test]
fn fixed_repeat_checks_the_center_across_iterations() {
    let body = vec![
        area_energy(TargetPattern::Single, TargetSide::Friendly, 1.),
        select(),
    ];
    let repeated = |value, effects| {
        scene(vec![Effect::Repeat {
            count: battle_core::expression::Expression::Constant { value },
            effects,
        }])
    };
    assert_conflicting_centers(
        &repeated(1., [body.clone(), body.clone()].concat()),
        "split",
    );
    assert_conflicting_centers(&repeated(2., body), "split");
}

#[test]
fn fixed_repeat_restores_the_friendly_center_after_local_reselection() {
    let local = TargetPattern::All.with_effects(TargetSide::Opposing, vec![select()]);
    let s = scene(vec![
        Effect::Repeat {
            count: battle_core::expression::Expression::Constant { value: 2. },
            effects: vec![
                area_energy(TargetPattern::Single, TargetSide::Friendly, 1.),
                local,
            ],
        },
        gain(Target::AbilityTarget, 3.),
    ]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 5.);
    for enemy in [UnitId(1), UnitId(2)] {
        close(state(&r, enemy).energy, 0.);
    }
}
