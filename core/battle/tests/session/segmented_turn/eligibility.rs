//! 候选展示与选人节点开始之间，状态可能改变。点名失效时跳过，省略时按现状选择。
use super::*;
use battle_core::modifiers::Property;

const CASTER: UnitId = UnitId(0);
const FIRST: UnitId = UnitId(1);
const SECOND: UnitId = UnitId(2);

fn basic(pick: &Effect) -> Scenario {
    let mut s = scene(vec![
        damage(1., Target::AbilityTarget),
        pick.clone(),
        gain(Target::AbilityTarget, 5.),
    ]);
    s.mechanics.triggers.clear();
    s
}

fn choices() -> [(Scenario, Effect, DecisionPoint); 2] {
    let (ultimate, scored) = scored_ultimate(gain(Target::ContextTarget, 5.));
    [
        (basic(&select()), select(), DecisionPoint::NormalTurn),
        (ultimate, scored, DecisionPoint::Insert),
    ]
}

// 普攻首段点名第一人。两条分支共用开始响应前的同一决策。
fn choose(s: &Scenario, point: DecisionPoint, target: UnitId) -> [BattleResult; 2] {
    let mut session = BattleSession::new(s, 42).unwrap();
    let (id, op) = choice_at(&mut session, point);
    if point == DecisionPoint::NormalTurn {
        session.submit_targeted(id, op, FIRST).unwrap();
    } else {
        session.submit(id, Some(op)).unwrap();
    }
    let (id, op) = segment(&mut session);
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [FIRST, SECOND]
    );
    let mut manual = session.fork().unwrap();
    manual.submit_targeted(id, op.clone(), target).unwrap();
    session.submit(id, Some(op)).unwrap();
    [done(manual), done(session)]
}

fn energy(r: &BattleResult) -> [f64; 3] {
    [CASTER, FIRST, SECOND].map(|i| state(r, i).energy)
}

#[test]
fn a_missing_friendly_center_leaves_only_the_fallback_on_either_side() {
    for actor in [CASTER, FIRST] {
        for pattern in [TargetPattern::Single, TargetPattern::Blast] {
            let mut ally = unit(CASTER, 1.);
            let mut enemy = unit(FIRST, 1.);
            let caster = if actor == CASTER {
                &mut ally
            } else {
                &mut enemy
            };
            caster.stats.speed = 100.;
            caster.actions = vec![
                Action {
                    kind: ActionKind::Skill,
                    sp_cost: 1,
                    ..action(
                        "restore",
                        vec![area_energy(pattern, TargetSide::Friendly, 7.)],
                    )
                },
                action("fallback", vec![damage(10., Target::AllEnemies)]),
            ];
            let mut s = scenario(vec![ally], vec![vec![enemy]]);
            s.max_actions = 1;
            s.ally_skill_points.initial = 1;
            s.enemy_skill_points.initial = 1;
            let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
            s.mechanics
                .register_trigger(Trigger::new(actor, BattleEvent::BattleStart, vec![hide]));
            let mut b = BattleSession::new(&s, 42).unwrap();
            let (id, op) = choice_at(&mut b, DecisionPoint::NormalTurn);
            assert_eq!(op.action, 1);
            let BattleStep::Decision(d) = b.advance().unwrap() else {
                panic!("expected menu")
            };
            assert_eq!(d.legal.len(), 1);
            b.submit(id, Some(op)).unwrap();
            let victim = if actor == CASTER { FIRST } else { CASTER };
            for result in [done(b), simulate(&s, 42).unwrap()] {
                assert_eq!(state(&result, victim).hp, 990.);
                assert_eq!(result.ally_skill_points, 1);
                assert_eq!(result.enemy_skill_points, 1);
            }
        }
    }
}

#[test]
fn a_teammate_requirement_keeps_the_legacy_opening_and_the_next_enemy_choice_independent() {
    let ally = UnitId(1);
    let enemies = [UnitId(2), UnitId(3)];
    for bind_ally in [false, true] {
        let mut s = scene(vec![
            gain(
                if bind_ally {
                    Target::AbilityTarget
                } else {
                    Target::SelfUnit
                },
                2.,
            ),
            select(),
            damage(10., Target::AbilityTarget),
        ]);
        s.mechanics.triggers.clear();
        s.allies.push(unit(ally, 1.));
        number_enemies(&mut s);
        s.mechanics.ally_action_rules.insert(
            CASTER,
            [(
                "split".into(),
                AllyActionRule {
                    other_character: true,
                    ..Default::default()
                },
            )]
            .into(),
        );
        if bind_ally {
            s.mechanics
                .ally_target_actions
                .insert(CASTER, ["split".into()].into());
        }

        let mut b = BattleSession::new(&s, 42).unwrap();
        let (id, op) = choice_at(&mut b, DecisionPoint::NormalTurn);
        let expected = if bind_ally {
            std::slice::from_ref(&ally)
        } else {
            &enemies[..]
        };
        assert_eq!(b.legal_primary_targets(id, &op).unwrap(), expected);
        let invalid = if bind_ally { enemies[0] } else { ally };
        b.submit_targeted(id, op.clone(), invalid).unwrap_err();
        let opening = if bind_ally { ally } else { enemies[1] };
        b.submit_targeted(id, op, opening).unwrap();
        let (id, op) = segment(&mut b);
        assert_eq!(b.legal_primary_targets(id, &op).unwrap(), enemies);
        let mut manual = b.fork().unwrap();
        manual.submit_targeted(id, op.clone(), enemies[1]).unwrap();
        b.submit(id, Some(op)).unwrap();

        let check = |result: BattleResult, hp: [f64; 2]| {
            assert_eq!(enemies.map(|i| state(&result, i).hp), hp);
            close(
                state(&result, if bind_ally { ally } else { CASTER }).energy,
                2.,
            );
        };
        check(done(manual), [900., 990.]);
        check(done(b), [890., 1000.]);
        check(simulate(&s, 42).unwrap(), [890., 1000.]);
    }
}

#[test]
fn a_lost_primary_is_cleared_even_if_the_target_returns_before_the_next_effect() {
    for (s, pick, point) in choices() {
        for permission in [Permission::Target, Permission::PrimaryTarget] {
            for all in [false, true] {
                let mut branch = s.clone();
                let (owner, target) = if all {
                    (CASTER, Target::AllEnemies)
                } else {
                    (SECOND, Target::SelfUnit)
                };
                let hide = restrict_turn(&mut branch, "hidden", permission, target, None);
                branch
                    .mechanics
                    .register_trigger(Trigger::new(owner, pick.on_start(), vec![hide]));
                // 结束时解除限制。若仍保留已失效的点名，接下来的 5 点会错误送给第二人。
                branch.mechanics.register_trigger(Trigger::new(
                    CASTER,
                    pick.on_end(),
                    vec![
                        Effect::RemoveModifier {
                            id: "cw/status/hidden".into(),
                            target: Target::EnemyAuraRecipients,
                            from_any_source: true,
                        },
                        gain(Target::SelfUnit, 1.),
                    ],
                ));
                let [manual, default] = choose(&branch, point, SECOND);
                assert_eq!(
                    energy(&manual),
                    [1., 0., 0.],
                    "{point:?} {permission:?} all={all}"
                );
                let expected = [1., if all { 0. } else { 5. }, 0.];
                assert_eq!(energy(&default), expected);
                assert_eq!(energy(&simulate(&branch, 42).unwrap()), expected);
            }
        }
    }
}

#[test]
fn a_later_single_target_does_not_force_the_opening_blast_onto_the_taunter() {
    let mut s = scene(vec![
        TargetPattern::Blast.with_effects(
            TargetSide::Opposing,
            vec![damage(1., Target::ContextTarget)],
        ),
        gain(Target::AbilityTarget, 3.),
        select(),
        damage(10., Target::AbilityTarget),
    ]);
    s.mechanics.triggers.clear();
    let taunt = timed_status(
        &mut s,
        "taunt",
        StatusKind::Debuff,
        2,
        &[Property::ForcedTaunt],
        None,
        Target::EnemyAuraRecipients,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(SECOND, BattleEvent::BattleStart, vec![taunt]));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, op) = choice_at(&mut session, DecisionPoint::NormalTurn);
    assert_eq!(
        session.legal_primary_targets(id, &op).unwrap(),
        [FIRST, SECOND]
    );
    session.submit_targeted(id, op, FIRST).unwrap();
    let (id, op) = segment(&mut session);
    assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [SECOND]);
    assert!(session.submit_targeted(id, op.clone(), FIRST).is_err());
    session.submit(id, Some(op)).unwrap();
    for result in [done(session), simulate(&s, 42).unwrap()] {
        assert_eq!(energy(&result), [0., 3., 0.]);
        close(state(&result, FIRST).hp, 899.);
        close(state(&result, SECOND).hp, 989.);
    }
}

#[test]
fn new_taunt_invalidates_a_different_choice_but_an_ineligible_source_does_not() {
    for (s, pick, point) in choices() {
        for hidden in [false, true] {
            let mut s = s.clone();
            let taunt = timed_status(
                &mut s,
                "taunt",
                StatusKind::Debuff,
                2,
                &[Property::ForcedTaunt],
                None,
                Target::EnemyAuraRecipients,
            )
            .unwrap();
            let mut effects = vec![taunt];
            if hidden {
                effects.push(restrict_turn(
                    &mut s,
                    "hidden",
                    Permission::PrimaryTarget,
                    Target::SelfUnit,
                    None,
                ));
            }
            s.mechanics
                .register_trigger(Trigger::new(SECOND, pick.on_start(), effects));
            let [manual, default] = choose(&s, point, FIRST);
            assert_eq!(energy(&manual), [0., if hidden { 5. } else { 0. }, 0.]);
            let expected = if hidden { [0., 5., 0.] } else { [0., 0., 5.] };
            assert_eq!(energy(&default), expected);
            assert_eq!(energy(&simulate(&s, 42).unwrap()), expected);
        }
    }
}

#[test]
fn default_segments_drop_a_restricted_previous_target_before_retention_or_scoring() {
    for mode in [AutoSegmentTarget::Retain, AutoSegmentTarget::Rescore] {
        let mut s = scored_segments(mode);
        let hide = restrict_turn(
            &mut s,
            "hidden",
            Permission::PrimaryTarget,
            Target::SelfUnit,
            None,
        );
        s.mechanics
            .register_trigger(Trigger::new(FIRST, select().on_start(), vec![hide]));
        let [manual, default] = choose(&s, DecisionPoint::NormalTurn, FIRST);
        close(state(&manual, FIRST).hp, 890.);
        close(state(&manual, SECOND).hp, 1000.);
        close(state(&default, FIRST).hp, 890.);
        close(state(&default, SECOND).hp, 999.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn strict_replay_preserves_the_next_draw_when_a_segment_becomes_deterministic() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    for (mut s, mut pick, point) in choices() {
        // 两个合法对手中有一人在开始响应中隐身。其余候选只有一人，分段无需随机记录。
        let cast = json!({"kind":"action", "actor":0, "action":"split"});
        let steps = if point == DecisionPoint::NormalTurn {
            pick = Effect::SelectNextEnemy {
                target: Target::EnemyRandomUniform,
            };
            s = basic(&pick);
            vec![
                json!({"point":"insert","choice":{"kind":"skip"}}),
                json!({"point":"normal_turn","choice":cast}),
            ]
        } else {
            vec![json!({"point":"insert","choice":cast})]
        };
        let hide = restrict_turn(
            &mut s,
            "hidden",
            Permission::PrimaryTarget,
            Target::SelfUnit,
            None,
        );
        s.mechanics
            .register_trigger(Trigger::new(SECOND, pick.on_start(), vec![hide]));
        s.allies[0].actions[0]
            .effects
            .push(damage(7., Target::EnemyRandomUniform));
        let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        for manual in [false, true] {
            let mut steps = steps.clone();
            let mut choice = cast.clone();
            if manual {
                choice["target"] = json!(SECOND);
            }
            let step = steps.len();
            steps.push(json!({"point":"segment_target","choice":choice}));
            let script: ReplayScript = serde_json::from_value(json!({
                "schema_version":1, "steps":steps, "random_outcomes":[{
                    "step":step, "actor":0, "action":"split",
                    "result":{"kind":"uniform_enemy", "target":SECOND}
                }]
            }))
            .unwrap();
            let report = replay(&file, 42, &script).unwrap();
            let result = report.battle_result();
            assert_eq!(energy(result), [0., if manual { 0. } else { 5. }, 0.]);
            close(state(result, SECOND).hp, 993.);
        }
    }
}

#[test]
fn party_selection_from_either_side_rechecks_the_chosen_participant() {
    for owner in [CASTER, UnitId(2)] {
        let mut s = party_scene();
        let pick = Effect::ChoosePartyMember {
            effects: vec![gain(Target::ContextTarget, 5.)],
        };
        if owner == CASTER {
            s.allies[0].stats.speed = 300.;
            s.allies[0].actions = vec![action("invite", vec![pick.clone()])];
        } else {
            s.waves[0][0].actions = vec![action("invite", vec![pick.clone()])];
        }
        s.mechanics
            .target_scores
            .insert(owner, [(FIRST, 9.)].into());
        let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
        s.mechanics
            .register_trigger(Trigger::new(FIRST, pick.on_start(), vec![hide]));
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, op) = opposing_segment(&mut session);
        assert_eq!(
            session.legal_primary_targets(id, &op).unwrap(),
            [CASTER, FIRST]
        );
        let mut manual = session.fork().unwrap();
        manual.submit_targeted(id, op.clone(), FIRST).unwrap();
        session.submit(id, Some(op)).unwrap();
        assert_eq!(energy(&done(manual)), [0.; 3]);
        assert_eq!(energy(&done(session)), [5., 0., 0.]);
        assert_eq!(energy(&simulate(&s, 42).unwrap()), [5., 0., 0.]);
    }
}
