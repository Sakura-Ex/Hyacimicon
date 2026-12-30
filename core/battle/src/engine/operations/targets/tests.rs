//! 合成场景覆盖选区定位、首次实际读取、名单重复、出队失效与延后死亡。
use super::*;
use crate::engine::operations::{BoundOperation, CastStart};
use crate::expression::{Expression, TargetContextField};

const ACTOR: UnitId = UnitId(0);
const BASIC: ActionId = ActionId(0);
const ACTION: EffectOrigin<'static> = EffectOrigin::Action("basic");

fn scene(allies: usize, enemies: usize) -> Scenario {
    let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
        "../../../../examples/duel.json"
    ))
    .unwrap()
    .battle;
    let ally = scene.allies[0].clone();
    let enemy = scene.waves[0][0].clone();
    scene.allies = (0..allies)
        .map(|i| Unit {
            id: UnitId(i),
            ..ally.clone()
        })
        .collect();
    scene.waves[0] = (allies..allies + enemies)
        .map(|i| Unit {
            id: UnitId(i),
            ..enemy.clone()
        })
        .collect();
    scene
}

fn battle(scene: &Scenario) -> State<'_, StandardDamage> {
    State::new(State::prepare(scene, StandardDamage).unwrap(), 7, false)
}

fn pending_scene(kind: ActionKind) -> Scenario {
    let mut scene = scene(1, 2);
    let unit = &mut scene.allies[0];
    unit.initial_energy = 50.;
    unit.max_energy = 100.;
    let action = &mut unit.actions[0];
    action.kind = kind;
    action.energy_cost = 20.;
    action.energy_gain = 0.;
    action.sp_cost = 0;
    action.sp_gain = 0;
    action.effects = vec![Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 1.,
        hits: 1,
        can_crit: false,
        target: Target::AbilityTarget,
    }];
    scene
}

#[test]
fn resumed_requests_recheck_the_definition_and_never_draw_before_eligibility() {
    use crate::engine::{operations::Delivery, state::TargetPolicy};
    let scene = pending_scene(ActionKind::FollowUp);
    for (replace_table, affordable) in [(true, true), (false, false), (false, true)] {
        let mut state = battle(&scene);
        let request = Pending {
            target_policy: TargetPolicy::EnemyOrRandom,
            ..Pending::for_action(ACTOR, RequestKind::FollowUp, BASIC, Some(UnitId(1)))
        };
        let start = state.targets.get_word_pos();
        let plan = state.plan_request(&request).unwrap().unwrap();
        assert!(state.can_resume(&plan).unwrap());
        state.units[1].fixture_hp(0.);
        if replace_table {
            state.units[ACTOR].spec.actions = state.units[2].spec.actions.clone();
        }
        if !affordable {
            state
                .change_energy(
                    ACTOR,
                    ACTOR,
                    "payment".into(),
                    -50.,
                    crate::engine::resources::ResourceOrigin::FixedEffect,
                )
                .unwrap();
        }
        let allowed = affordable && !replace_table;
        assert_eq!(state.can_resume(&plan), Ok(allowed));
        assert_eq!(state.targets.get_word_pos(), start);
        let result = state.deliver(plan).unwrap();
        assert_eq!(
            matches!(
                result,
                Delivery::Cast {
                    start: CastStart::Started,
                    ..
                }
            ),
            allowed
        );
        assert_eq!(state.actions, u32::from(allowed));
        assert_eq!(
            state.units[ACTOR].energy,
            if allowed {
                30.
            } else if affordable {
                50.
            } else {
                0.
            }
        );
        assert_eq!(
            state.targets.get_word_pos(),
            start + if allowed { 2 } else { 0 }
        );
    }
}

#[test]
fn lost_ultimate_binding_cancels_paid_request_and_replays_on_another_enemy_for_free() {
    use crate::engine::{operations::Delivery, state::TargetPolicy};
    let scene = pending_scene(ActionKind::Ultimate);
    for replay in [false, true] {
        let mut state = battle(&scene);
        let kind = if replay {
            RequestKind::FreeUltimate
        } else {
            RequestKind::Ultimate
        };
        let mut request = Pending::for_action(ACTOR, kind, BASIC, Some(UnitId(1)));
        if replay {
            request.target_policy = TargetPolicy::ReplayUltimate;
        }
        let plan = state.plan_request(&request).unwrap().unwrap();
        let hp = state.units[2].hp;
        state.units[1].fixture_hp(0.);
        assert_eq!(state.can_resume(&plan), Ok(replay));
        let result = state.deliver(plan).unwrap();
        assert_eq!(matches!(result, Delivery::Cancelled), !replay);
        assert_eq!(state.units[ACTOR].energy, 50.);
        assert_eq!(state.units[2].hp < hp, replay);
    }
}

fn controlled_opening(scene: &Scenario) -> State<'_, StandardDamage> {
    let mut state = battle(scene);
    state.await_controlled_primary();
    let cast = state
        .test_cast(
            BoundOperation {
                actor: ACTOR,
                action: BASIC,
            },
            CastMode::Normal,
            None,
        )
        .unwrap();
    assert!(matches!(
        state.try_begin_action(cast).unwrap(),
        CastStart::Started
    ));
    state
}

#[test]
fn first_read_is_shared_by_filters_values_and_effects_but_not_by_event_queries() {
    let scene = scene(1, 2);
    let mut state = controlled_opening(&scene);
    let start = state.targets.get_word_pos();
    state.event_depth = 1;
    assert_eq!(
        state.effect_values(ACTOR, ACTION).ability_target().unwrap(),
        None
    );
    state.event_depth = 0;
    assert_eq!(
        state
            .effect_values(ACTOR, ACTION)
            .unit_binding(ACTOR, Target::SelfUnit, None)
            .unwrap(),
        Some(ACTOR)
    );
    assert_eq!(state.targets.get_word_pos(), start);
    let condition = Condition::SameUnit {
        left: Target::AbilityTarget,
        right: Target::ContextTarget,
    };
    let (targets, frame) = state
        .select_group_for(
            ACTOR,
            ACTION,
            TargetSelection::new(TargetSide::Opposing),
            None,
            Some(&condition),
        )
        .unwrap();
    let ids = targets.collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    let chosen = ids[0];
    assert_eq!(frame.primary, Some(chosen));
    assert_eq!(frame.anchor, state.units[chosen].position);
    assert_eq!(state.target_context().target, None);
    assert_eq!(state.targets.get_word_pos(), start + 2);
    assert_eq!(
        state.effect_values(ACTOR, ACTION).ability_target().unwrap(),
        Some(chosen)
    );
    assert_eq!(
        state
            .targets(ACTOR, ACTION, Target::AbilityTarget)
            .unwrap()
            .next(),
        Some(chosen)
    );
    state.units[chosen].fixture_hp(0.);
    assert_eq!(
        state
            .targets(ACTOR, ACTION, Target::AbilityTarget)
            .unwrap()
            .next(),
        None
    );
    assert_eq!(state.targets.get_word_pos(), start + 2);
}

#[test]
fn all_preserves_the_controlled_draw_for_the_first_single_or_blast() {
    let scene = scene(1, 2);
    for first in [TargetPattern::Single, TargetPattern::Blast] {
        let mut state = controlled_opening(&scene);
        let start = state.targets.get_word_pos();
        let grant = |pattern: TargetPattern| {
            pattern.with_effects(
                TargetSide::Opposing,
                vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 1.,
                }],
            )
        };
        state
            .apply_effect(ACTOR, ACTION, &grant(TargetPattern::All))
            .unwrap();
        assert_eq!([state.units[1].energy, state.units[2].energy], [1., 1.]);
        assert_eq!(state.bound_target(), None);
        assert_eq!(state.targets.get_word_pos(), start);

        state.apply_effect(ACTOR, ACTION, &grant(first)).unwrap();
        let chosen = state.bound_target().unwrap();
        assert_eq!(state.targets.get_word_pos(), start + 2);
        let second = if first == TargetPattern::Single {
            TargetPattern::Blast
        } else {
            TargetPattern::Single
        };
        state.apply_effect(ACTOR, ACTION, &grant(second)).unwrap();
        assert_eq!(
            state.effect_values(ACTOR, ACTION).ability_target().unwrap(),
            Some(chosen)
        );
        for id in [UnitId(1), UnitId(2)] {
            assert_eq!(state.units[id].energy, if id == chosen { 3. } else { 2. });
        }
        assert_eq!(state.targets.get_word_pos(), start + 2);
    }
}

#[test]
fn a_failed_response_restores_a_pending_opening_and_the_callers_selection() {
    let scene = scene(1, 2);
    let mut state = controlled_opening(&scene);
    let frame = state.target_scope(None, 3);
    state
        .with_target_scope(UnitId(2), frame, |state| {
            let failed = state.apply_response_effects(
                ACTOR,
                ACTION,
                &[
                    Effect::SelectNextEnemy {
                        target: Target::EnemyLowestHp,
                    },
                    Effect::SelectNextEnemy {
                        target: Target::AllEnemies,
                    },
                ],
            );
            assert_eq!(
                failed.unwrap_err(),
                "expected a single enemy selector for the next segment"
            );
            assert_eq!(state.bound_target(), None);
            assert!(state.controlled_opening().pending());
            assert_eq!(state.target_context().target, Some(UnitId(2)));
            assert_eq!(state.target_context().frame.unwrap().target_index, 3);
            Ok(())
        })
        .unwrap();
    let chosen = state.effect_values(ACTOR, ACTION).ability_target().unwrap();
    assert!(chosen.is_some());
    assert_eq!(state.bound_target(), chosen);
    assert!(state.target_context().target.is_none());
}

#[test]
fn empty_first_read_consumes_the_opening_even_when_an_enemy_returns() {
    let scene = scene(1, 1);
    let mut state = controlled_opening(&scene);
    let start = state.targets.get_word_pos();
    state.units[1].fixture_hp(0.);
    state
        .with_target_scope(ACTOR, state.target_scope(None, 1), |state| {
            assert_eq!(state.effect_values(ACTOR, ACTION).ability_target()?, None);
            Ok(())
        })
        .unwrap();
    state.units[1].fixture_hp(10.);
    assert_eq!(
        state
            .targets(ACTOR, ACTION, Target::AbilityTarget)
            .unwrap()
            .next(),
        None
    );
    assert_eq!(state.targets.get_word_pos(), start);
}

#[test]
fn queued_reselection_and_frozen_bounce_treat_the_same_dead_binding_differently() {
    let scene = scene(1, 2);
    let mut state = battle(&scene);
    let first = UnitId(1);
    state.fixture_primary(Some(first));
    let start = state.targets.get_word_pos();
    assert_eq!(
        state
            .select_primary(ACTOR, BASIC, PrimaryBinding::QueuedEnemy(Some(first)))
            .unwrap(),
        Some(first)
    );
    state.units[first].fixture_hp(0.);
    assert!(!state.opening_window(ACTOR, BASIC).retains(first));
    let mut bounce = BounceTargets::new(
        BounceSelection::BoundFirst,
        state.target_scope(Some(first), 1),
    );
    assert!(bounce
        .next(&mut state, ACTOR, ACTION, 1, 0.5)
        .unwrap()
        .is_none());
    assert_eq!(state.targets.get_word_pos(), start);
    assert_eq!(
        state
            .select_primary(ACTOR, BASIC, PrimaryBinding::QueuedEnemy(Some(first)))
            .unwrap(),
        Some(UnitId(2))
    );
    assert_eq!(state.targets.get_word_pos(), start + 2);
    assert_eq!(state.bound_target(), Some(first));
}

#[test]
fn cycles_reset_the_pool_but_keep_per_instance_repeats_and_one_draw_per_segment() {
    let scene = scene(1, 2);
    let mut state = battle(&scene);
    let start = state.targets.get_word_pos();
    let mut bounce = BounceTargets::new(BounceSelection::RandomCycle, state.target_scope(None, 1));
    for round in 0..3 {
        let mut ids = Vec::new();
        for index in [round * 2 + 1, round * 2 + 2] {
            let landing = bounce
                .next(&mut state, ACTOR, ACTION, index, 0.5)
                .unwrap()
                .unwrap();
            let params = landing.frame.bounce.unwrap();
            assert_eq!(params.index, index);
            assert_eq!(params.previous_hits, round);
            assert_eq!(params.repeat_factor, [1., 0.5, 0.25][usize::from(round)]);
            assert_eq!(landing.frame.target_index, 1);
            assert_eq!(landing.frame.primary, Some(landing.target));
            ids.push(landing.target);
        }
        ids.sort_unstable();
        assert_eq!(ids, [UnitId(1), UnitId(2)]);
    }
    assert_eq!(state.targets.get_word_pos(), start + 12);
}

#[test]
fn repeated_slots_keep_their_indices_and_restore_the_outer_target() {
    let scene = scene(1, 1);
    let mut state = battle(&scene);
    let start = state.targets.get_word_pos();
    let selection = TargetSelection {
        order: TargetOrder::Random,
        count: Some(4),
        repeat: true,
        ..TargetSelection::new(TargetSide::Opposing)
    };
    let effect = Effect::WithTargets {
        selection,
        effects: vec![
            Effect::DynamicEnergy {
                target: Target::ContextTarget,
                amount: Expression::TargetContext {
                    field: TargetContextField::TargetIndex,
                },
            },
            Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::TargetContext {
                    field: TargetContextField::SelectionCount,
                },
            },
        ],
    };
    state
        .with_target_scope(ACTOR, state.target_scope(Some(ACTOR), 7), |state| {
            state.apply_effect(ACTOR, ACTION, &effect)?;
            assert_eq!(state.target_context().target, Some(ACTOR));
            assert_eq!(state.target_context().frame.unwrap().target_index, 7);
            Ok(())
        })
        .unwrap();
    assert_eq!(state.units[1].energy, 10.);
    assert_eq!(state.units[ACTOR].energy, 16.);
    assert_eq!(state.targets.get_word_pos(), start);
}

#[test]
fn single_respects_the_bound_side_and_never_borrows_the_first_candidate() {
    let scene = scene(2, 2);
    let mut state = battle(&scene);
    let friendly = TargetPattern::Single.selection(TargetSide::Friendly);
    let enemy = TargetPattern::Single.selection(TargetSide::Opposing);
    let start = state.targets.get_word_pos();
    assert_eq!(
        state.select_group(ACTOR, ACTION, enemy).unwrap().0.next(),
        None
    );
    for (bound, expected, wrong) in [(UnitId(1), friendly, enemy), (UnitId(3), enemy, friendly)] {
        state.fixture_primary(Some(bound));
        assert_eq!(
            state.select_group(ACTOR, ACTION, wrong).unwrap().0.next(),
            None
        );
        let (ids, frame) = state.select_group(ACTOR, ACTION, expected).unwrap();
        assert_eq!(ids.as_slice(), &[bound]);
        assert_eq!(frame.primary, Some(bound));
        assert!(frame.from_primary);
        state.units[bound].fixture_hp(0.);
        assert_eq!(
            state
                .select_group(ACTOR, ACTION, expected)
                .unwrap()
                .0
                .next(),
            None
        );
    }
    assert_eq!(state.targets.get_word_pos(), start);
}

#[test]
fn friendly_blast_uses_the_bound_slot_and_preserves_gaps_and_rows() {
    let mut scene = scene(4, 1);
    scene.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 2,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 3,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 1,
        },
    ];
    let mut state = battle(&scene);
    let blast = TargetPattern::Blast.selection(TargetSide::Friendly);
    state.fixture_primary(Some(UnitId(1)));
    let (ids, frame) = state.select_group(ACTOR, ACTION, blast).unwrap();
    assert_eq!(ids.as_slice(), &[UnitId(1), UnitId(2)]);
    assert_eq!(frame.primary, Some(UnitId(1)));
    state
        .apply_effect(
            ACTOR,
            ACTION,
            &Effect::WithTargets {
                selection: blast,
                effects: vec![Effect::DynamicEnergy {
                    target: Target::ContextTarget,
                    amount: Expression::TargetContext {
                        field: TargetContextField::TargetIndex,
                    },
                }],
            },
        )
        .unwrap();
    assert_eq!(
        [0, 1, 2, 3].map(|i| state.units[UnitId(i)].energy),
        [0., 1., 2., 0.]
    );
    state.fixture_primary(Some(ACTOR));
    assert_eq!(
        state
            .select_group(ACTOR, ACTION, blast)
            .unwrap()
            .0
            .as_slice(),
        &[ACTOR]
    );
    state.fixture_primary(Some(UnitId(4)));
    assert_eq!(
        state.select_group(ACTOR, ACTION, blast).unwrap().0.next(),
        None
    );
}

#[test]
fn deferred_primary_can_still_be_hit_but_new_draws_use_living_candidates() {
    let scene = scene(1, 2);
    let mut state = battle(&scene);
    state.fixture_primary(Some(UnitId(1)));
    let start = state.targets.get_word_pos();
    let damage = Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 200.,
        hits: 1,
        can_crit: false,
        target: Target::AbilityTarget,
    };
    let selected = Effect::WithTargets {
        selection: TargetPattern::Single.selection(TargetSide::Opposing),
        effects: vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 1.,
        }],
    };
    let fresh = Effect::Energy {
        target: Target::EnemyRandomUniform,
        amount: 2.,
    };
    state
        .apply_effect(
            ACTOR,
            ACTION,
            &Effect::DeferDeathSettlement {
                effects: vec![damage, selected.clone(), fresh],
            },
        )
        .unwrap();
    state.apply_effect(ACTOR, ACTION, &selected).unwrap();
    assert_eq!(state.units[ACTOR].energy, 1.);
    assert_eq!(state.units[2].energy, 2.);
    assert_eq!(state.targets.get_word_pos(), start + 2);
}

#[test]
fn primary_restriction_filters_the_queue_and_manual_centers_but_preserves_splash() {
    use crate::modifiers::{ModifierDefinition, PropertyChange, StackMode};

    let mut scene = scene(1, 3);
    let restricted = UnitId(2);
    let lock = scene
        .register_status(
            "hidden",
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::Restrict(Permission::PrimaryTarget),
                    value: Expression::Constant { value: 1. },
                }],
            },
            StatusRule {
                kind: StatusKind::Control,
                dispellable: true,
                chance: None,
            },
            Target::SelfUnit,
        )
        .unwrap();
    scene.allies[0].actions[0].effects = vec![TargetPattern::Blast.with_effects(
        TargetSide::Opposing,
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 1.,
            hits: 1,
            can_crit: false,
            target: Target::ContextTarget,
        }],
    )];
    let mut state = battle(&scene);
    state.apply_effect(restricted, ACTION, &lock).unwrap();
    let centers = state
        .primary_candidates(ACTOR, BASIC)
        .map_err(String::from)
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(centers, [UnitId(1), UnitId(3)]);
    assert!(!state.opening_window(ACTOR, BASIC).retains(restricted));
    let start = state.targets.get_word_pos();
    let chosen = state
        .select_primary(ACTOR, BASIC, PrimaryBinding::QueuedEnemy(Some(restricted)))
        .unwrap()
        .unwrap();
    assert!(centers.contains(&chosen));
    assert_eq!(state.targets.get_word_pos(), start + 2);
    state.fixture_primary(Some(chosen));
    let blast = TargetPattern::Blast.selection(TargetSide::Opposing);
    assert_eq!(
        state
            .select_group(ACTOR, ACTION, blast)
            .unwrap()
            .0
            .as_slice(),
        &[chosen, restricted]
    );
}

#[test]
fn omitted_friendly_target_uses_the_injured_ally_and_manual_override_keeps_the_same_pattern() {
    for pattern in [TargetPattern::Single, TargetPattern::Blast] {
        let mut scene = scene(3, 1);
        scene.allies[1].initial_hp = 70.;
        scene.allies[2].initial_hp = 10.;
        scene.allies[0].actions[0].kind = ActionKind::Skill;
        scene.allies[0].actions[0].effects = vec![pattern.with_effects(
            TargetSide::Friendly,
            vec![Effect::Heal {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 4.,
                target: Target::ContextTarget,
            }],
        )];
        scene
            .mechanics
            .ally_target_actions
            .insert(ACTOR, ["basic".into()].into());
        for (submitted, expected) in [(None, UnitId(2)), (Some(UnitId(1)), UnitId(1))] {
            let mut state = battle(&scene);
            let start = state.targets.get_word_pos();
            let centers = state
                .primary_candidates(ACTOR, BASIC)
                .map_err(String::from)
                .unwrap()
                .collect::<Vec<_>>();
            assert_eq!(centers, [ACTOR, UnitId(1), UnitId(2)]);
            let cast = state
                .test_cast(
                    BoundOperation {
                        actor: ACTOR,
                        action: BASIC,
                    },
                    CastMode::Normal,
                    submitted,
                )
                .unwrap();
            state.cast_turn(cast).unwrap();
            let splash = pattern == TargetPattern::Blast;
            assert_eq!(
                state.units[1].hp,
                if splash || expected == UnitId(1) {
                    74.
                } else {
                    70.
                }
            );
            assert_eq!(
                state.units[2].hp,
                if splash || expected == UnitId(2) {
                    14.
                } else {
                    10.
                }
            );
            assert_eq!(state.targets.get_word_pos(), start);
        }
    }
}
