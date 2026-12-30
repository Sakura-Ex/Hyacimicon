//! 同一主人可以有多条召唤轴。选人顺序决定状态序号，联动顺序决定行动次序。
use super::*;

fn add_second_sprite(s: &mut Scenario, speed: f64) {
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(2),
        unit: unit(UnitId(5), speed),
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 4,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
}

fn two_sprites() -> Scenario {
    let mut s = sprite_team(3);
    add_second_sprite(&mut s, 400.);
    start(&mut s, 2, Effect::SummonMemosprite { id: UnitId(5) });
    indexed_marker(&mut s, None);
    s
}

fn by_wait(effect: Effect) -> Effect {
    selected(
        TargetSelection {
            order: TargetOrder::NextAction,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effect,
    )
}

fn pull_own_summons(fraction: f64) -> Effect {
    Effect::AdvanceAxes {
        target: Target::SelfUnit,
        scope: AxisScope::Summons,
        fraction,
    }
}

fn controlled_helper(s: &mut Scenario, owner: usize) {
    add_helper(s, owner);
    s.mechanics.traditional_summons[0].speed = 100.;
    s.mechanics.controlled_summons.insert("helper".into(), true);
    // 旧实例还需 12.5 AV，重新部署时重置为 100 AV。
    s.mechanics.register_trigger(Trigger {
        owner: EventId::Axis("helper".into()),
        ..Trigger::new(
            UnitId(owner),
            BattleEvent::BattleStart,
            vec![pull(Target::SelfUnit, 0.875)],
        )
    });
}

fn control_helper(active: bool) -> Effect {
    Effect::ControlSummon {
        id: "helper".into(),
        active,
        immediate: false,
    }
}

fn helper_turn(event: BattleEvent, effects: Vec<Effect>) -> Scenario {
    let mut s = pair();
    add_helper(&mut s, 0);
    s.mechanics.traditional_summons[0].speed = 100.;
    s.mechanics.controlled_summons.insert("helper".into(), true);
    start(&mut s, 0, pull_own_summons(1.));
    s.mechanics.register_trigger(Trigger {
        subject: Some(EventId::Axis("helper".into())),
        uses: 1,
        ..Trigger::new(UnitId(0), event, effects)
    });
    s
}

#[test]
fn a_summon_replaced_at_turn_start_waits_for_its_own_turn() {
    let mut s = helper_turn(
        BattleEvent::TurnStart,
        vec![control_helper(false), control_helper(true)],
    );
    // 旧部署失去本次出手，新部署从 100 AV 开始等待。
    s.max_actions = 1;
    let r = check_axes(&s, 42, &[EventId::Axis("helper".into())], [1]);
    close(r.elapsed_av, 50.);
    close(r.summon_axes[0].remaining_distance, 5000.);
}

#[test]
fn ending_a_turn_preserves_the_replacements_own_schedule() {
    for (advance, remaining) in [
        (all_axes(Target::AllAllies, 1.), 0.),
        (with_summons(Target::AllAllies), 0.),
        (pull_own_summons(0.4), 6000.),
    ] {
        let s = helper_turn(
            BattleEvent::TurnEnd,
            vec![
                control_helper(false),
                control_helper(true),
                advance,
                Effect::AdvanceAxes {
                    scope: AxisScope::Primary,
                    target: Target::AllAllies,
                    fraction: 1.,
                },
            ],
        );
        // 1 号先于主人行动。旧回合的重置不能覆盖新召唤物已经取得的距离。
        let r = check_axes(&s, 42, &[EventId::Axis("helper".into())], [1]);
        close(r.elapsed_av, 0.);
        close(r.summon_axes[0].remaining_distance, remaining);
    }
}

fn all_axes(target: Target, fraction: f64) -> Effect {
    Effect::AdvanceAxes {
        target,
        scope: AxisScope::All,
        fraction,
    }
}

#[test]
fn only_a_new_deployment_replaces_the_summons_original_wait() {
    for redeploy in [false, true] {
        let mut s = pair();
        controlled_helper(&mut s, 0);
        let advance = all_axes(Target::AllAllies, 1.);
        let mut responses = vec![];
        if redeploy {
            responses.push(control_helper(false));
        }
        responses.push(control_helper(true));
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(UnitId(0), advance.on_start(), responses)
        });
        start(&mut s, 0, advance);
        let [slow, fast] = [0, 1].map(|i| EventId::Unit(UnitId(i)));
        let helper = EventId::Axis("helper".into());
        s.max_actions = 1;
        if redeploy {
            check_axes(&s, 42, &[fast, helper, slow], [1]);
        } else {
            check_axes(&s, 42, &[helper, fast, slow], []);
        }
    }
}

#[test]
fn repeated_links_promote_the_first_remaining_member_in_declaration_order() {
    for (responses, first_damage) in [
        (vec![control_helper(true)], 10.),
        (vec![control_helper(false)], 20.),
        (vec![control_helper(false), control_helper(true)], 10.),
    ] {
        let mut s = pair();
        s.allies.truncate(1);
        number_enemies(&mut s);
        s.mechanics.controlled_summons.insert("helper".into(), true);
        // 第一只等待最久。它退场后，第二只带队，第三只仍然跟在它后面。
        for (id, speed, power) in [
            ("helper", 100., 10.),
            ("second", 400., 20.),
            ("third", 300., 30.),
        ] {
            s.mechanics.traditional_summons.push(TraditionalSummon {
                id: id.into(),
                owner: UnitId(0),
                speed,
                action: Action {
                    kind: ActionKind::FollowUp,
                    ..action(id, vec![damage(power, Target::AllEnemies)])
                },
            });
        }
        let link = with_summons(Target::ContextTarget);
        on_selected_start(&mut s, 0, &link, 2, responses);
        start(&mut s, 0, Effect::ActImmediately);
        s.allies[0].actions[0] = action("link", vec![draw(2, link)]);
        let r = check(&s, &[0], [0]);
        close(r.elapsed_av, 0.);
        close(state(&r, UnitId(1)).hp, 1000. - first_damage);
    }
}

#[test]
fn a_new_summon_can_lead_the_group_while_its_owner_acts() {
    let mut s = sprite_team(3);
    controlled_helper(&mut s, 2);
    let advance = with_summons(Target::ContextTarget);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            UnitId(2),
            advance.on_start(),
            vec![control_helper(false), control_helper(true)],
        )
    });
    start(&mut s, 2, Effect::ActImmediately);
    s.allies[2].actions[0] = action("link", vec![by_wait(advance)]);
    s.max_actions = 5;
    // 召唤物领队，按新排期带忆灵一起排到 1 号之后。
    check(&s, &[2], [2, 1, 4, 0]);
}

#[test]
fn a_repeated_hit_uses_the_new_summons_own_distance_and_wait() {
    for fraction in [0.75, 1.] {
        let mut s = pair();
        controlled_helper(&mut s, 0);
        let advance = all_axes(Target::ContextTarget, fraction);
        // 依次命中 1、0、0。旧召唤物已经归零，最后一次开始时重召。
        on_selected_start(
            &mut s,
            0,
            &advance,
            3,
            vec![control_helper(false), control_helper(true)],
        );
        start(&mut s, 0, draw(3, advance));
        if fraction == 1. {
            let [slow, fast] = [0, 1].map(|i| EventId::Unit(UnitId(i)));
            let helper = EventId::Axis("helper".into());
            check_axes(&s, 3, &[fast, helper, slow], [1]);
        } else {
            s.max_actions = 1;
            let r = check_seed(&s, 3, &[0], [0]);
            close(r.summon_axes[0].remaining_distance, 2500.);
        }
    }
}

#[test]
fn a_redeployed_summon_keeps_its_first_wait_across_partial_hits() {
    let mut s = pair();
    controlled_helper(&mut s, 0);
    start(&mut s, 1, pull(Target::SelfUnit, 0.25));
    let advance = all_axes(Target::ContextTarget, 0.75);
    // 依次命中 1、0、0。新召唤物两次提前，从 100 AV 经 25 AV 到零。
    // 1 号原需 37.5 AV，应排在它前面。
    on_selected_start(
        &mut s,
        0,
        &advance,
        2,
        vec![control_helper(false), control_helper(true)],
    );
    start(&mut s, 0, draw(3, advance));
    let [slow, fast] = [0, 1].map(|i| EventId::Unit(UnitId(i)));
    check_axes(&s, 3, &[fast, EventId::Axis("helper".into()), slow], [1]);
}

#[test]
fn a_later_callback_can_redeploy_a_summon_after_its_last_hit() {
    for advance in [
        with_summons(Target::ContextTarget),
        all_axes(Target::ContextTarget, 1.),
    ] {
        for fraction in [0.5, 1.] {
            let mut s = pair();
            s.allies[0].stats.speed = 400.;
            controlled_helper(&mut s, 0);
            on_selected_start(
                &mut s,
                0,
                &advance,
                2,
                vec![
                    control_helper(false),
                    control_helper(true),
                    pull_own_summons(fraction),
                ],
            );
            start(
                &mut s,
                0,
                selected(TargetSelection::new(TargetSide::Friendly), advance.clone()),
            );
            if fraction == 1. {
                // 新实例只在回调里归零，排在后提交的外层两人之后。
                let [owner, ally] = [0, 1].map(|i| EventId::Unit(UnitId(i)));
                check_axes(
                    &s,
                    42,
                    &[owner, ally, EventId::Axis("helper".into())],
                    [0, 1],
                );
            } else {
                let r = check(&s, &[0, 1], [0, 1]);
                close(r.summon_axes[0].remaining_distance, 5000.);
            }
        }
    }
}

#[test]
fn a_replacement_sprite_follows_its_owner_without_inheriting_the_old_hit() {
    let mut s = sprite_team(3);
    indexed_marker(&mut s, None);
    let advance = marked(Target::ContextTarget);
    // 4 号先被直接拉到零，下一人起手时退场。5 号随后跟随第三位命中的主人。
    on_selected_start(
        &mut s,
        2,
        &advance,
        2,
        vec![
            Effect::DismissMemosprite { id: UnitId(4) },
            Effect::SummonMemosprite { id: UnitId(4) },
        ],
    );
    start(&mut s, 0, by_wait(advance));
    let r = check(&s, &[1, 2, 5, 0], [1, 2, 5, 0]);
    close(state(&r, UnitId(2)).max_hp, 1003.);
    for id in [4, 5] {
        assert!(state(&r, UnitId(id)).modifiers.is_empty());
    }
}

#[test]
fn later_start_can_delay_only_the_summon_from_a_linked_hit() {
    let mut s = pair();
    add_helper(&mut s, 0);
    let advance = with_summons(Target::ContextTarget);
    on_selected_start(&mut s, 0, &advance, 2, vec![pull_own_summons(-0.25)]);
    start(
        &mut s,
        0,
        selected(TargetSelection::new(TargetSide::Friendly), advance),
    );
    let r = check(&s, &[1, 0], [1, 0]);
    close(r.summon_axes[0].remaining_distance, 2500.);
}

#[test]
fn explicit_summon_axes_sort_by_their_own_wait_before_the_callback() {
    for scope in [AxisScope::Summons, AxisScope::All] {
        let mut s = pair();
        add_helper(&mut s, 0);
        s.mechanics.traditional_summons[0].speed = 100.;
        s.mechanics.traditional_summons.push(TraditionalSummon {
            id: "other".into(),
            owner: UnitId(1),
            speed: 400.,
            ..s.mechanics.traditional_summons[0].clone()
        });
        let advance = Effect::AdvanceAxes {
            target: Target::ContextTarget,
            scope,
            fraction: 1.,
        };
        // helper 从 100 AV 提前到 12.5 AV，跨过原需 25 AV 的 other 和 50 AV 的 1 号。
        on_first_start(&mut s, 0, &advance, pull_own_summons(0.875));
        start(&mut s, 0, by_wait(advance));
        let other = EventId::Axis("other".into());
        let helper = EventId::Axis("helper".into());
        if scope == AxisScope::Summons {
            check_axes(&s, 42, &[other, helper], []);
        } else {
            s.max_actions = 4;
            let [slow, fast] = [0, 1].map(|i| EventId::Unit(UnitId(i)));
            check_axes(&s, 42, &[other, fast, helper, slow], [1, 0]);
        }
    }
}

fn advance_after_resummoning(s: &mut Scenario, ready: bool) {
    let advance = Effect::MakeTargetReady {
        target: Target::AllAllies,
    };
    let mut response = vec![
        Effect::DismissMemosprite { id: UnitId(4) },
        Effect::SummonMemosprite { id: UnitId(4) },
    ];
    if ready {
        response.push(pull(Target::OwnedMemosprite, 1.));
    }
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(UnitId(2), advance.on_start(), response)
    });
    start(s, 0, advance);
}

#[test]
fn direct_advance_picks_the_sprite_resummoned_by_its_start_callback() {
    let mut s = sprite_team(3);
    advance_after_resummoning(&mut s, false);
    check(&s, &[5, 1, 2, 0], [5, 1, 2, 0]);
}

#[test]
fn equal_wait_sprites_keep_registration_order_when_the_ready_group_shrinks() {
    let mut s = sprite_team(3);
    add_second_sprite(&mut s, 300.);
    s.max_actions = 5;
    let advance = Effect::MakeTargetReady {
        target: Target::AllAllies,
    };
    for actor in [0, 2, 1] {
        start(&mut s, actor, Effect::ActImmediately);
        on_first_start(&mut s, actor, &advance, pull(Target::SelfUnit, -1.));
    }
    // 4 号排期时有三条就绪轴，5 号入场时已全部延后。两只忆灵同速且同刻行动。
    on_first_start(
        &mut s,
        2,
        &advance,
        Effect::SummonMemosprite { id: UnitId(5) },
    );
    start(&mut s, 0, advance);
    check(&s, &[1, 2, 0, 4, 5], [1, 2, 0, 4, 5]);
}

#[test]
fn newly_ready_sprite_follows_the_original_ready_group() {
    let mut s = sprite_team(0);
    for actor in [2, 1, 0] {
        start(&mut s, actor, Effect::ActImmediately);
    }
    // 5 号在回调中归零，且站在第一格。原来就绪的 0、1、2 号仍排在它之前。
    advance_after_resummoning(&mut s, true);
    check(&s, &[0, 1, 2, 5], [0, 1, 2, 5]);
}

#[test]
fn sprite_selected_first_joins_its_owner_at_the_original_wait() {
    let mut s = sprite_team(3);
    add_helper(&mut s, 2);
    s.max_actions = 5;
    let advance = with_summons(Target::ContextTarget);
    on_first_start(&mut s, 2, &advance, pull(Target::SelfUnit, 0.75));
    start(&mut s, 0, by_wait(advance));
    let [fast, owner, sprite, slow] = [1, 2, 4, 0].map(|i| EventId::Unit(UnitId(i)));
    let ready = [fast, owner, EventId::Axis("helper".into()), sprite, slow];
    check_axes(&s, 42, &ready, [1, 2, 4, 0]);
}

#[test]
fn leading_summon_keeps_its_original_wait_while_the_owner_acts() {
    let mut s = sprite_team(3);
    add_helper(&mut s, 2);
    s.mechanics.traditional_summons[0].speed = 100.;
    let advance = with_summons(Target::ContextTarget);
    on_first_start(&mut s, 2, &advance, pull_own_summons(0.75));
    start(&mut s, 2, Effect::ActImmediately);
    s.allies[2].actions[0] = action("link", vec![by_wait(advance)]);
    s.max_actions = 5;
    // 主人正在行动，传统召唤物领队。原需 100 AV 的召唤组排在 1 号之后。
    check(&s, &[2], [2, 1, 4, 0]);
}

#[test]
fn owner_groups_all_summons_even_when_both_sprites_were_selected_first() {
    let mut s = two_sprites();
    add_helper(&mut s, 2);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "faster".into(),
        speed: 500.,
        ..s.mechanics.traditional_summons[0].clone()
    });
    s.max_actions = 7;
    start(&mut s, 0, by_wait(marked(Target::ContextTarget)));
    let [slow, fast, owner, first, second] = [0, 1, 2, 4, 5].map(|i| EventId::Unit(UnitId(i)));
    let order = [
        fast,
        owner,
        EventId::Axis("helper".into()),
        EventId::Axis("faster".into()),
        first,
        second,
        slow,
    ];
    let r = check_axes(&s, 42, &order, [1, 2, 4, 5, 0]);
    for (id, hp) in [(5, 1001.), (4, 1002.), (1, 1003.), (2, 1004.), (0, 1005.)] {
        close(state(&r, UnitId(id)).max_hp, hp);
    }
}

#[test]
fn repeated_draws_keep_one_group_and_one_mark_per_direct_hit() {
    let mut s = two_sprites();
    start(&mut s, 0, draw(8, marked(Target::ContextTarget)));
    // 种子 7 抽到 1 号两次、主人三次、4 号一次、5 号两次。
    let r = check_seed(&s, 7, &[1, 2, 4, 5], [1, 2, 4, 5]);
    for (id, count) in [(0, 0), (1, 2), (2, 3), (4, 1), (5, 2)] {
        assert_eq!(state(&r, UnitId(id)).modifiers.len(), count);
    }
}

#[test]
fn owner_alone_pulls_the_current_instances_in_declaration_order() {
    let mut s = two_sprites();
    start(&mut s, 2, Effect::DismissMemosprite { id: UnitId(4) });
    start(&mut s, 2, Effect::SummonMemosprite { id: UnitId(4) });
    start(&mut s, 2, marked(Target::SelfUnit));
    s.max_actions = 3;
    let r = check(&s, &[2, 6, 5], [2, 6, 5]);
    close(state(&r, UnitId(2)).max_hp, 1001.);
    for id in [4, 5, 6] {
        close(state(&r, UnitId(id)).max_hp, 1000.);
    }
}

#[test]
fn an_excluded_owner_skips_the_group_and_an_excluded_sprite_skips_only_itself() {
    for preselected in [false, true] {
        for excluded in [2, 4] {
            let mut s = two_sprites();
            add_helper(&mut s, 2);
            let effect = Effect::AdvanceWithSummons {
                target: if preselected {
                    Target::ContextTarget
                } else {
                    Target::AllAllies
                },
                excluded: vec![UnitId(excluded)],
                after: Some("marker".into()),
            };
            start(
                &mut s,
                0,
                if preselected { by_wait(effect) } else { effect },
            );
            let r = if excluded == 2 {
                s.max_actions = 2;
                check(&s, &[1, 0], [1, 0])
            } else {
                s.max_actions = 5;
                let mut ready = [1, 2, 5, 0].map(|i| EventId::Unit(UnitId(i))).to_vec();
                ready.insert(2, EventId::Axis("helper".into()));
                check_axes(&s, 42, &ready, [1, 2, 5, 0])
            };
            for id in [2, 4, 5] {
                let marked = excluded != 2 && id != excluded;
                assert_eq!(state(&r, UnitId(id)).modifiers.len(), usize::from(marked));
            }
        }
    }
}

#[test]
fn a_restricted_first_sprite_does_not_prevent_the_second_from_joining() {
    let mut s = two_sprites();
    let lock = restrict_turn(
        &mut s,
        "lock",
        Permission::ReceiveAdvance,
        Target::OwnedMemosprite,
        None,
    );
    start(&mut s, 2, lock);
    start(&mut s, 0, by_wait(marked(Target::ContextTarget)));
    let r = check(&s, &[1, 2, 5, 0], [1, 2, 5, 0]);
    close(state(&r, UnitId(4)).max_hp, 1000.);
    close(state(&r, UnitId(5)).max_hp, 1001.);
}

#[test]
fn acting_owner_leaves_the_group_to_the_first_participating_summon() {
    let mut s = two_sprites();
    start(&mut s, 2, Effect::ActImmediately);
    s.allies[2].actions[0] = action("link", vec![by_wait(marked(Target::ContextTarget))]);
    s.max_actions = 5;
    let r = check(&s, &[2], [2, 4, 5, 1, 0]);
    close(state(&r, UnitId(2)).max_hp, 1000.);
}

#[test]
fn after_speed_applies_before_the_next_selection_and_natural_turn() {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
    };
    for preselected in [false, true] {
        let mut s = team();
        s.max_actions = 1;
        s.mechanics.base_speed.insert(UnitId(2), 100.);
        s.mechanics.modifier_definitions.insert(
            "marker".into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::SpeedAddedRatio,
                    value: Expression::Constant { value: 2. },
                }],
            },
        );
        let next = TargetSelection {
            order: TargetOrder::NextAction,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        };
        if preselected {
            start(
                &mut s,
                1,
                selected(
                    TargetSelection {
                        exclude_self: true,
                        ..next
                    },
                    marked(Target::ContextTarget),
                ),
            );
        } else {
            start(&mut s, 2, marked(Target::SelfUnit));
        }
        // 2 号重新延后一整条后，按新速度需要 100/3 AV，早于 1 号的 50 AV。
        start(&mut s, 2, pull(Target::SelfUnit, -1.));
        start(
            &mut s,
            0,
            selected(
                next,
                Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 7.,
                },
            ),
        );
        let r = check(&s, &[], [2]);
        close(r.elapsed_av, 100. / 3.);
        close(state(&r, UnitId(2)).energy, 7.);
    }
}
