//! 一批同时就绪的行动轴保留拉条前的排期，后一次操作排在前一批之前。
mod action_bar;
mod moment;
mod summons;

use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    engine::{BattleSession, BattleStep},
    model::*,
};

fn team() -> Scenario {
    // 行动顺序为 1、2、0，和登记顺序及其倒序都不同。
    let mut s = scenario(
        vec![
            unit(UnitId(0), 50.),
            unit(UnitId(1), 200.),
            unit(UnitId(2), 100.),
        ],
        vec![vec![unit(UnitId(3), 1.)]],
    );
    s.max_actions = 3;
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("window", vec![damage(1., Target::AllEnemies)])
    });
    s
}

fn start(s: &mut Scenario, actor: usize, effect: Effect) {
    s.mechanics.register_trigger(Trigger::new(
        UnitId(actor),
        BattleEvent::BattleStart,
        vec![effect],
    ));
}

fn pull(target: Target, fraction: f64) -> Effect {
    Effect::Advance { target, fraction }
}

fn with_summons(target: Target) -> Effect {
    Effect::AdvanceWithSummons {
        target,
        excluded: vec![],
        after: None,
    }
}

fn check<const N: usize>(s: &Scenario, ready: &[usize], turns: [usize; N]) -> BattleResult {
    check_seed(s, 42, ready, turns)
}

fn check_seed<const N: usize>(
    s: &Scenario,
    seed: u64,
    ready: &[usize],
    turns: [usize; N],
) -> BattleResult {
    let axes: Vec<_> = ready.iter().map(|&i| EventId::Unit(UnitId(i))).collect();
    check_axes(s, seed, &axes, turns)
}

fn check_axes<const N: usize>(
    s: &Scenario,
    seed: u64,
    ready: &[EventId],
    turns: [usize; N],
) -> BattleResult {
    let mut session = BattleSession::new(s, seed).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("missing opening window")
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    let order: Vec<_> = d
        .observation
        .scheduled_axes()
        .take_while(|a| a.waiting_av == Some(0.))
        .map(|a| a.id.clone())
        .collect();
    assert_eq!(order, ready);
    let id = d.id;
    session.submit(id, None).unwrap();
    let mut actual = vec![];
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        let id = d.id;
        let op = match d.point {
            DecisionPoint::NormalTurn => {
                actual.push(d.observation.units[d.legal[0].actor].id);
                Some(d.legal[0].clone())
            }
            DecisionPoint::Insert => None,
            point => panic!("unexpected window {point:?}"),
        };
        session.submit(id, op).unwrap();
    }
    assert_eq!(actual, turns.map(UnitId));
    session.into_result().unwrap()
}

fn full_advances(target: Target) -> [Effect; 6] {
    [
        pull(target, 1.),
        Effect::SetActionDistance {
            target,
            fraction: battle_core::expression::Expression::Constant { value: 0. },
        },
        Effect::AdvanceByTurn {
            target,
            fraction: 1.,
        },
        Effect::MakeTargetReady { target },
        Effect::AdvanceAxes {
            target,
            fraction: 1.,
            scope: AxisScope::Primary,
        },
        with_summons(target),
    ]
}

#[test]
fn simultaneous_advances_keep_the_previous_action_order() {
    for effect in full_advances(Target::AllAllies) {
        let mut s = team();
        start(&mut s, 0, effect);
        check(&s, &[1, 2, 0], [1, 2, 0]);
    }
}

#[test]
fn later_advance_precedes_the_ready_group_without_duplicating_an_axis() {
    let mut s = team();
    start(&mut s, 0, pull(Target::SelfUnit, 1.));
    start(
        &mut s,
        2,
        Effect::MakeTargetReady {
            target: Target::SelfUnit,
        },
    );
    start(&mut s, 1, pull(Target::SelfUnit, 1.));
    check(&s, &[1, 2, 0], [1, 2, 0]);
    start(&mut s, 2, pull(Target::SelfUnit, 1.));
    check(&s, &[2, 1, 0], [2, 1, 0]);
    start(&mut s, 0, pull(Target::AllAllies, 1.));
    check(&s, &[2, 1, 0], [2, 1, 0]);
}

#[test]
fn partial_advance_only_groups_axes_reaching_zero() {
    let mut s = team();
    start(&mut s, 0, pull(Target::SelfUnit, 0.75));
    start(&mut s, 1, pull(Target::SelfUnit, 0.6));
    // 1 号剩 20 AV，0 号剩 50 AV，2 号剩 100 AV。
    start(&mut s, 0, pull(Target::AllAllies, 0.6));
    check(&s, &[1, 0], [1, 0, 2]);
}

#[test]
fn delayed_member_leaves_the_ready_group_and_the_next_pull_creates_a_new_one() {
    let mut s = team();
    start(&mut s, 0, pull(Target::AllAllies, 1.));
    start(&mut s, 2, pull(Target::SelfUnit, -0.1));
    check(&s, &[1, 0], [1, 0, 2]);
    start(&mut s, 2, pull(Target::SelfUnit, 0.1));
    check(&s, &[2, 1, 0], [2, 1, 0]);
}

fn add_helper(s: &mut Scenario, owner: usize) {
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "helper".into(),
        owner: UnitId(owner),
        speed: 300.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..idle()
        },
    });
}

#[test]
fn next_action_selection_and_owner_groups_use_pre_advance_ranks() {
    for together in [false, true] {
        let mut s = team();
        // 召唤物原本最快。只有按主人组提前才跟在主人的后面。
        add_helper(&mut s, 2);
        let advance = if together {
            with_summons(Target::AllAllies)
        } else {
            Effect::AdvanceAxes {
                target: Target::AllAllies,
                fraction: 1.,
                scope: AxisScope::All,
            }
        };
        start(&mut s, 0, advance);
        start(
            &mut s,
            0,
            Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::NextAction,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 7.,
                }],
            },
        );
        let mut session = BattleSession::new(&s, 42).unwrap();
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!()
        };
        let ready: Vec<_> = d
            .observation
            .scheduled_axes()
            .take_while(|a| a.waiting_av == Some(0.))
            .map(|a| a.id.clone())
            .collect();
        let mut expected = [1, 2, 0].map(|i| EventId::Unit(UnitId(i))).to_vec();
        expected.insert(if together { 2 } else { 0 }, EventId::Axis("helper".into()));
        assert_eq!(ready, expected);
        close(d.observation.units[1].energy, 7.);
    }
}

#[test]
fn ties_keep_the_prior_rank_and_a_later_batch_can_overtake_unselected_axes() {
    let mut s = team();
    s.allies[2].stats.speed = s.allies[1].stats.speed;
    start(&mut s, 0, Effect::ActImmediately);
    start(
        &mut s,
        1,
        Effect::AdvanceWithSummons {
            target: Target::AllAllies,
            excluded: vec![UnitId(0)],
            after: None,
        },
    );
    check(&s, &[1, 2, 0], [1, 2, 0]);
}

#[test]
fn one_advance_applied_to_a_selection_is_one_batch() {
    for effect in full_advances(Target::ContextTarget) {
        let mut s = team();
        start(
            &mut s,
            0,
            Effect::WithTargets {
                selection: TargetSelection {
                    exclude_self: true,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![effect],
            },
        );
        check(&s, &[1, 2], [1, 2, 1]);
    }
}

fn selected(selection: TargetSelection, effect: Effect) -> Effect {
    Effect::WithTargets {
        selection,
        effects: vec![effect],
    }
}

fn draw(count: u16, effect: Effect) -> Effect {
    selected(
        TargetSelection {
            order: TargetOrder::Random,
            repeat: true,
            count: Some(count),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effect,
    )
}

fn pair() -> Scenario {
    let mut s = team();
    s.allies.truncate(2);
    number_enemies(&mut s);
    s.max_actions = 2;
    s
}

fn marked(target: Target) -> Effect {
    Effect::AdvanceWithSummons {
        target,
        excluded: vec![],
        after: Some("marker".into()),
    }
}

#[test]
fn advance_with_after_is_one_batch_for_direct_and_selected_targets() {
    for preselected in [false, true] {
        let mut s = team();
        let _ = war_buff(&mut s, "marker", &[]);
        let advance = if preselected {
            selected(
                TargetSelection::new(TargetSide::Friendly),
                marked(Target::ContextTarget),
            )
        } else {
            marked(Target::AllAllies)
        };
        start(&mut s, 0, advance);
        let result = check(&s, &[1, 2, 0], [1, 2, 0]);
        for i in 0..3 {
            assert_eq!(state(&result, UnitId(i)).modifiers[0].stacks, 1);
        }
    }
}

#[test]
fn end_callback_can_delay_a_member_of_the_committed_ready_group() {
    for preselected in [false, true] {
        let mut s = team();
        s.max_actions = 2;
        let effect = with_summons(if preselected {
            Target::ContextTarget
        } else {
            Target::AllAllies
        });
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                UnitId(1),
                effect.on_end(),
                vec![pull(Target::SelfUnit, -0.25)],
            )
        });
        let advance = if preselected {
            selected(TargetSelection::new(TargetSide::Friendly), effect)
        } else {
            effect
        };
        start(&mut s, 0, advance);
        // 第一个结束回调把最快的 1 号推离就绪组。后续提交不能再把它拉回。
        check(&s, &[2, 0], [2, 0]);
    }
}

#[test]
fn later_selection_keeps_prior_ties_and_moves_ahead_of_unselected_ready_axes() {
    let mut s = team();
    // 2 号速度更快，1 号后被拉到零。排队时以本批开始前的 0、1、2 为准。
    s.allies[2].stats.speed = 300.;
    for i in [2, 1, 0] {
        start(&mut s, i, Effect::ActImmediately);
    }
    let _ = war_buff(&mut s, "marker", &[]);
    start(
        &mut s,
        0,
        selected(
            TargetSelection {
                exclude_self: true,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            marked(Target::ContextTarget),
        ),
    );
    check(&s, &[1, 2, 0], [1, 2, 0]);
}

#[test]
fn repeated_draws_schedule_each_axis_once_in_its_original_position() {
    // 种子 3 依次选中 1、0、0。
    for effect in full_advances(Target::ContextTarget) {
        let mut s = pair();
        start(&mut s, 0, draw(3, effect));
        check_seed(&s, 3, &[1, 0], [1, 0]);
    }
}

#[test]
fn repeated_partial_advances_use_the_wait_before_the_first_draw() {
    let mut s = pair();
    s.allies[0].stats.speed = 80.;
    s.allies[1].stats.speed = 100.;
    // 1 号只剩 50 AV。0 号从 125 AV 缩短到 31.25 AV，第二次才归零。
    start(&mut s, 1, pull(Target::SelfUnit, 0.5));
    start(&mut s, 0, draw(3, pull(Target::ContextTarget, 0.75)));
    check_seed(&s, 3, &[1, 0], [1, 0]);
}

fn set_one_nonzero_distance(index: u16, fraction: f64, filtered: bool) -> Effect {
    use battle_core::expression::{Expression as E, TargetContextField, TargetHealthField};
    let selection = TargetSelection {
        order: TargetOrder::Random,
        repeat: true,
        count: Some(3),
        ..TargetSelection::new(TargetSide::Friendly)
    };
    let effect = Effect::SetActionDistance {
        fraction: E::Multiply {
            left: E::Constant { value: fraction }.into(),
            right: E::Test {
                left: E::TargetContext {
                    field: TargetContextField::TargetIndex,
                }
                .into(),
                comparison: Comparison::Equal,
                right: E::Constant {
                    value: f64::from(index),
                }
                .into(),
            }
            .into(),
        },
        target: Target::ContextTarget,
    };
    if filtered {
        Effect::WithFilteredTargets {
            selection,
            condition: Condition::Compare {
                left: E::TargetHealth {
                    target: Target::ContextTarget,
                    field: TargetHealthField::Hp,
                },
                comparison: Comparison::Greater,
                right: E::Constant { value: 0. },
            },
            effects: vec![effect],
            empty_effects: vec![],
        }
    } else {
        selected(selection, effect)
    }
}

#[test]
fn repeated_absolute_distance_orders_ready_axes_by_their_original_wait() {
    // 种子 3 的顺序为 1、0、0。中间一次设距让 0 号和 1 号交换排期。
    for filtered in [false, true] {
        for (speed, distance, order) in [
            (50., 0.125, [1, 0]), // 200 AV 缩短到 25 AV，再归零
            (400., 3., [0, 1]),   // 25 AV 延后到 75 AV，再归零
        ] {
            let mut s = pair();
            s.allies[0].stats.speed = speed;
            start(&mut s, 0, set_one_nonzero_distance(2, distance, filtered));
            check_seed(&s, 3, &order, order);
        }
        // 同一条轴先归零又延后，最终保留新的等待距离。
        let mut s = pair();
        start(&mut s, 0, set_one_nonzero_distance(3, 0.75, filtered));
        check_seed(&s, 3, &[1], [1, 1]);
    }
}

fn on_first_start(s: &mut Scenario, actor: usize, effect: &Effect, response: Effect) {
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(UnitId(actor), effect.on_start(), vec![response])
    });
}

fn on_selected_start(
    s: &mut Scenario,
    actor: usize,
    effect: &Effect,
    index: u16,
    responses: Vec<Effect>,
) {
    use battle_core::expression::{Expression as E, TargetContextField};
    s.mechanics.register_trigger(Trigger::new(
        UnitId(actor),
        effect.on_start(),
        vec![Effect::Conditional {
            condition: Condition::Compare {
                left: E::TargetContext {
                    field: TargetContextField::TargetIndex,
                },
                comparison: Comparison::Equal,
                right: E::Constant {
                    value: f64::from(index),
                },
            },
            then_effects: responses,
            else_effects: vec![],
        }],
    ));
}

#[test]
fn later_start_can_delay_an_earlier_hit_without_losing_its_mark() {
    let target = Target::ContextTarget;
    for effect in full_advances(target).into_iter().chain([marked(target)]) {
        let mut s = pair();
        indexed_marker(&mut s, None);
        let marks = matches!(effect, Effect::AdvanceWithSummons { after: Some(_), .. });
        on_selected_start(&mut s, 0, &effect, 2, vec![pull(Target::SelfUnit, -0.1)]);
        start(
            &mut s,
            0,
            selected(TargetSelection::new(TargetSide::Friendly), effect),
        );
        // 0 号在第一次命中时归零，第二次开始时又被延后 20 AV。
        let r = check(&s, &[1], [1, 0]);
        close(r.elapsed_av, 20.);
        if marks {
            close(state(&r, UnitId(0)).max_hp, 1001.);
            close(state(&r, UnitId(1)).max_hp, 1002.);
        }
    }
}

#[test]
fn only_a_real_delay_invalidates_a_pending_ready_position() {
    for advance in full_advances(Target::ContextTarget) {
        for delay in [0., 0.25] {
            let mut s = pair();
            s.allies[0].stats.speed = 400.;
            on_selected_start(
                &mut s,
                0,
                &advance,
                2,
                vec![pull(Target::SelfUnit, -delay), Effect::ActImmediately],
            );
            start(
                &mut s,
                0,
                selected(TargetSelection::new(TargetSide::Friendly), advance.clone()),
            );
            // 0 号原本更快。如果它离开过就绪组，再归零就属于回调自己的那一批。
            let order = if delay == 0. { [0, 1] } else { [1, 0] };
            check(&s, &order, order);
        }
    }
}

#[test]
fn a_repeated_hit_can_ready_a_delayed_axis_again() {
    let mut s = pair();
    indexed_marker(&mut s, None);
    let effect = marked(Target::ContextTarget);
    // 依次抽中 1、0、0。第三次开始时延后 0 号，紧接着再次命中它。
    on_selected_start(&mut s, 0, &effect, 3, vec![pull(Target::SelfUnit, -0.1)]);
    start(&mut s, 0, draw(3, effect));
    let r = check_seed(&s, 3, &[1, 0], [1, 0]);
    close(r.elapsed_av, 0.);
    close(state(&r, UnitId(0)).max_hp, 1005.);
}

#[test]
fn selected_advances_keep_the_wait_before_the_first_start_callback() {
    // 0 号原需 200 AV，开始回调将它提前到 10 AV。归零时仍由原需 50 AV 的 1 号先行动。
    for effect in full_advances(Target::ContextTarget) {
        let selection = TargetSelection::new(TargetSide::Friendly);
        for group in [
            selected(selection, effect.clone()),
            Effect::WithFilteredTargets {
                selection,
                condition: Condition::OnBattleSide {
                    target: Target::ContextTarget,
                    ally: true,
                },
                effects: vec![effect.clone()],
                empty_effects: vec![],
            },
        ] {
            let mut s = pair();
            on_first_start(&mut s, 0, &effect, pull(Target::SelfUnit, 0.95));
            start(&mut s, 0, group);
            check(&s, &[1, 0], [1, 0]);
        }
    }
}

#[test]
fn direct_group_advances_keep_the_wait_before_the_start_callback() {
    for effect in full_advances(Target::AllAllies) {
        let mut s = pair();
        on_first_start(&mut s, 0, &effect, pull(Target::SelfUnit, 0.95));
        start(&mut s, 0, effect);
        check(&s, &[1, 0], [1, 0]);
    }
}

#[test]
fn already_ready_axes_keep_their_rank_before_a_nested_advance() {
    for effect in full_advances(Target::ContextTarget) {
        let mut s = team();
        for actor in [1, 2, 0] {
            start(&mut s, actor, Effect::ActImmediately);
        }
        // 回调把 1 号提到队首，外层的 1、2 号仍按原就绪组中的 2、1 排队。
        on_first_start(&mut s, 1, &effect, Effect::ActImmediately);
        let selection = TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        };
        start(&mut s, 0, selected(selection, effect));
        check(&s, &[2, 1, 0], [2, 1, 0]);
    }
}

#[test]
fn zero_fraction_preserves_the_order_set_by_the_start_callback() {
    let target = Target::ContextTarget;
    for effect in [
        pull(target, 0.),
        Effect::AdvanceByTurn {
            target,
            fraction: 0.,
        },
        Effect::AdvanceAxes {
            target,
            scope: AxisScope::All,
            fraction: 0.,
        },
    ] {
        let mut s = team();
        for actor in 0..3 {
            start(&mut s, actor, Effect::ActImmediately);
        }
        on_first_start(&mut s, 0, &effect, Effect::ActImmediately);
        start(
            &mut s,
            0,
            selected(TargetSelection::new(TargetSide::Friendly), effect),
        );
        check(&s, &[0, 2, 1], [0, 2, 1]);
    }
}

#[test]
fn partial_hits_preserve_the_ready_order_of_a_nested_advance() {
    use battle_core::expression::Expression as E;
    let target = Target::ContextTarget;
    for advance in [
        Effect::SetActionDistance {
            target,
            fraction: E::Constant { value: 0.5 },
        },
        pull(target, 0.5),
        Effect::AdvanceByTurn {
            target,
            fraction: 0.5,
        },
        Effect::AdvanceAxes {
            target,
            scope: AxisScope::Primary,
            fraction: 0.5,
        },
    ] {
        let mut s = team();
        s.allies[2].stats.speed = 150.;
        // 外层把 0、1 号分别拉到半程。第二人开始时，独立群拉按 2、0 归零。
        // 0 号只在回调里归零，外层提交时应保留 2 号领先。
        on_selected_start(
            &mut s,
            2,
            &advance,
            2,
            vec![Effect::AdvanceWithSummons {
                target: Target::AllAllies,
                excluded: vec![UnitId(1)],
                after: None,
            }],
        );
        let selection = TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        };
        start(&mut s, 2, selected(selection, advance));
        check(&s, &[2, 0], [2, 0, 1]);
    }
}

#[test]
fn repeated_partial_advances_apply_live_distances_but_keep_the_batch_order() {
    let mut s = pair();
    s.allies[0].stats.speed = 100.;
    s.allies[1].stats.speed = 80.;
    start(&mut s, 1, pull(Target::SelfUnit, 0.5));
    let advance = Effect::AdvanceByTurn {
        target: Target::ContextTarget,
        fraction: 0.5,
    };
    // 原排期为 1 号 62.5 AV、0 号 100 AV。回调使 0 号剩 56.25 AV。
    // 种子 3 依次抽到 1、0、0。0 号第一次命中后还剩 6.25 AV，第二次才归零。
    on_first_start(&mut s, 0, &advance, pull(Target::SelfUnit, 0.4375));
    let mut twice = s.clone();
    start(&mut twice, 0, draw(2, advance.clone()));
    let result = check_seed(&twice, 3, &[1], [1, 0]);
    close(result.elapsed_av, 6.25);
    start(&mut s, 0, draw(3, advance));
    check_seed(&s, 3, &[1, 0], [1, 0]);
}

#[test]
fn repeated_half_advances_leave_delay_triggers_for_a_real_delay() {
    let mut s = pair();
    let held = timed_status(
        &mut s,
        "held",
        StatusKind::Buff,
        3,
        &[battle_core::modifiers::Property::RemoveOnDelay],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    start(&mut s, 0, held);
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(
            UnitId(1),
            BattleEvent::ModifierRemoved,
            vec![Effect::ActImmediately],
        )
    });
    start(&mut s, 0, draw(3, pull(Target::ContextTarget, 0.5)));
    // 0 号两次提前归零，1 号还剩 25 AV。只有延后 0 号才触发 1 号立即行动。
    let r = check_seed(&s, 3, &[0], [0, 1]);
    close(r.elapsed_av, 25.);
    start(&mut s, 0, pull(Target::SelfUnit, -0.1));
    let r = check_seed(&s, 3, &[1], [1, 0]);
    close(r.elapsed_av, 20.);
}

fn sprite_team(sprite_slot: usize) -> Scenario {
    let mut s = team();
    s.max_actions = 4;
    let front = |slot| BattlePosition::Line {
        row: BattleRow::Front,
        slot,
    };
    s.mechanics.ally_positions = (0..4)
        .filter(|&slot| slot != sprite_slot)
        .map(front)
        .collect();
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(2),
        unit: unit(UnitId(4), 300.),
        position: front(sprite_slot),
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    start(&mut s, 2, Effect::SummonMemosprite { id: UnitId(4) });
    s
}

#[test]
fn faster_sprite_selected_first_joins_its_owner_only_for_a_linked_advance() {
    let next = TargetSelection {
        order: TargetOrder::NextAction,
        ..TargetSelection::new(TargetSide::Friendly)
    };
    for (slot, effect) in [
        (0, with_summons(Target::AllAllies)),
        (3, selected(next, with_summons(Target::ContextTarget))),
    ] {
        let mut s = sprite_team(slot);
        start(&mut s, 0, effect);
        check(&s, &[1, 2, 4, 0], [1, 2, 4, 0]);
    }
    let mut s = sprite_team(3);
    start(&mut s, 0, selected(next, pull(Target::ContextTarget, 1.)));
    check(&s, &[4, 1, 2, 0], [4, 1, 2, 0]);
}

#[test]
fn only_explicitly_selected_axes_receive_marks_in_the_linked_group() {
    for (target, index) in [(Target::SelfUnit, 0.), (Target::AllAllies, 4.)] {
        let mut s = sprite_team(3);
        indexed_marker(&mut s, None);
        start(&mut s, 2, marked(target));
        let r = if target == Target::SelfUnit {
            s.max_actions = 2;
            check(&s, &[2, 4], [2, 4])
        } else {
            check(&s, &[1, 2, 4, 0], [1, 2, 4, 0])
        };
        close(state(&r, UnitId(4)).max_hp, 1000. + index);
    }
}

/// 每次施加都独立保存选人序号，生命上限直接显示各次序号之和。
fn indexed_marker(s: &mut Scenario, chance: Option<Chance>) {
    use battle_core::{
        expression::{Expression, TargetContextField},
        modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
    };
    s.mechanics.modifier_definitions.insert(
        "marker".into(),
        ModifierDefinition {
            stack_mode: StackMode::Independent,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::MaxHpFlat,
                value: Expression::TargetContext {
                    field: TargetContextField::TargetIndex,
                },
            }],
        },
    );
    s.mechanics.status_rules.insert(
        "marker".into(),
        StatusRule {
            kind: StatusKind::Buff,
            dispellable: true,
            chance,
        },
    );
}

#[test]
fn repeated_marks_keep_each_draw_and_its_index() {
    let mut s = pair();
    indexed_marker(&mut s, None);
    start(&mut s, 0, draw(3, marked(Target::ContextTarget)));
    let r = check_seed(&s, 3, &[1, 0], [1, 0]);
    let twice = state(&r, UnitId(0));
    assert_eq!(twice.modifiers.len(), 2);
    close(twice.max_hp, 1000. + 2. + 3.);
    close(state(&r, UnitId(1)).max_hp, 1001.);
}

#[test]
fn mark_callback_advances_in_a_new_batch_after_the_whole_selection() {
    let mut s = team();
    indexed_marker(&mut s, None);
    start(
        &mut s,
        0,
        selected(
            TargetSelection::new(TargetSide::Friendly),
            marked(Target::ContextTarget),
        ),
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BuffApplied,
            vec![Effect::ActImmediately],
        )
    });
    check(&s, &[0, 1, 2], [0, 1, 2]);
}

#[test]
fn mark_callback_starts_a_group_advance_with_its_own_order() {
    let mut s = team();
    indexed_marker(&mut s, None);
    let inner = Effect::MakeTargetReady {
        target: Target::AllAllies,
    };
    // 外层提交 1、2、0。状态回调先把 0 号提到队首，再群拉。
    // 这次群拉的开始回调又把 2 号提到队首，归零仍使用 0、1、2。
    on_first_start(&mut s, 2, &inner, Effect::ActImmediately);
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::BuffApplied,
            vec![Effect::ActImmediately, inner],
        )
    });
    start(&mut s, 0, marked(Target::AllAllies));
    check(&s, &[0, 1, 2], [0, 1, 2]);
}

#[test]
fn rejected_owner_or_sprite_keeps_the_other_eligible_target_independent() {
    for (target, ready) in [
        (Target::SelfUnit, [4, 1, 0]),
        (Target::OwnedMemosprite, [1, 2, 0]),
    ] {
        let mut s = sprite_team(3);
        s.max_actions = 3;
        let lock = restrict_turn(&mut s, "lock", Permission::ExternalAdvance, target, None);
        start(&mut s, 2, lock);
        indexed_marker(&mut s, None);
        start(
            &mut s,
            0,
            selected(
                TargetSelection {
                    order: TargetOrder::NextAction,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                marked(Target::ContextTarget),
            ),
        );
        let r = check(&s, &ready, ready);
        // 选人时依次为 4、1、2、0。拒绝者保留原距离，其余人沿用各自的序号。
        for (i, index) in [(4, 1.), (1, 2.), (2, 3.), (0, 4.)] {
            let added = if ready.contains(&i) { index } else { 0. };
            close(state(&r, UnitId(i)).max_hp, 1000. + added);
        }
    }
}

#[test]
fn separate_effects_on_each_target_keep_their_own_registration_order() {
    let mut s = team();
    start(
        &mut s,
        0,
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            effects: vec![
                pull(Target::ContextTarget, 1.),
                Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 1.,
                },
            ],
        },
    );
    check(&s, &[2, 1, 0], [2, 1, 0]);
}

#[test]
fn repeated_summon_axes_keep_their_own_order_unless_linked() {
    let [slow, fast] = [0, 1].map(|i| EventId::Unit(UnitId(i)));
    let helper = EventId::Axis("helper".into());
    let all = |fraction| Effect::AdvanceAxes {
        target: Target::ContextTarget,
        fraction,
        scope: AxisScope::All,
    };
    // 1 号抽到一次，0 号和它的召唤轴各提前两次。
    for (effect, ready, turns) in [
        (
            all(1.),
            vec![helper.clone(), fast.clone(), slow.clone()],
            [1, 0],
        ),
        (all(0.5), vec![helper.clone(), slow.clone()], [0, 1]),
        (
            with_summons(Target::ContextTarget),
            vec![fast, slow, helper],
            [1, 0],
        ),
    ] {
        let mut s = pair();
        add_helper(&mut s, 0);
        s.max_actions = 3;
        start(&mut s, 0, draw(3, effect));
        check_axes(&s, 3, &ready, turns);
    }
}

#[test]
fn repeated_marks_consume_one_probability_roll_per_draw() {
    // 用相同种子逐次施加普通状态核对。种子 3 前三次均失败，第四次成功。
    // 种子 8 前三次均成功，第四次失败。第四次选人分别选中 0 和 1。
    for (seed, added, energy) in [(3, 0., 1.), (8, 3., 10.)] {
        let mut s = pair();
        indexed_marker(&mut s, Some(Chance::Fixed(0.5)));
        start(&mut s, 0, draw(3, marked(Target::ContextTarget)));
        start(
            &mut s,
            0,
            draw(
                1,
                Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 10.,
                },
            ),
        );
        start(
            &mut s,
            1,
            Effect::Chance {
                chance: Chance::Fixed(0.5),
                target: Target::SelfUnit,
                effects: vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 1.,
                }],
            },
        );
        let r = check_seed(&s, seed, &[1, 0], [1, 0]);
        for i in 0..2 {
            close(state(&r, UnitId(i)).max_hp, 1000. + added);
        }
        close(state(&r, UnitId(1)).energy, energy);
    }
}
