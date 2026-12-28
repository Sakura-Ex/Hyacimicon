//! 同一主人可以有多条召唤轴。选人顺序决定状态序号，联动顺序决定行动次序。
use super::*;

fn two_sprites() -> Scenario {
    let mut s = sprite_team(3);
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(2),
        unit: unit(UnitId(5), 400.),
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 4,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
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
