//! 免控回调先结清内层传递。返回后仅处理外层仍持有的原件与接收者。
use super::*;

fn on_sprite_guard_removal(s: &mut Scenario, actor: UnitId, effects: Vec<Effect>) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(SPRITE.into()),
        uses: 1,
        ..Trigger::new(actor, ModifierKey::new(GUARD).on_remove(), effects)
    });
}

#[test]
fn nested_copy_removal_survives_the_outer_transfer_in_either_order() {
    let copy = UnitId(3);
    let read = |key: &str| Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: key.into(),
        value: Expression::MaxHp,
    };
    // 副本排在保护之后且回调没有重施时，外层仍须传递。其余三组的副本已在移除前接收。
    for (copy_first, reapply, received, remaining) in [
        (false, false, 1001., &[2][..]),
        (true, false, 1002., &[]),
        (false, true, 1002., &[]),
        (true, true, 1002., &[]),
    ] {
        let mut s = global_control_scene(OWNER);
        s.mechanics.memosprite_status_links[1].mode = StatusLinkMode::Copy;
        if copy_first {
            s.mechanics.triggers[0].effects.swap(0, 1);
        }
        let recast = if reapply {
            s.waves[0][0].actions[0].effects.clone()
        } else {
            vec![]
        };
        let clear = Effect::RemoveModifier {
            id: CONTROL.into(),
            target: Target::SelfUnit,
            from_any_source: true,
        };
        on_sprite_guard_removal(&mut s, ENEMY, recast);
        on_sprite_guard_removal(&mut s, copy, vec![read("received"), clear, read("removed")]);
        let r = simulate(&s, 1).unwrap();
        let u = state(&r, copy);
        assert_eq!(u.dynamic_values[&"received".into()], received);
        assert_eq!(u.dynamic_values[&"removed".into()], 1000.);
        check_control_stacks(&r, copy, &[], remaining);
    }
}

#[test]
fn rejected_recast_takes_over_only_after_the_original_is_installed() {
    let later = UnitId(3);
    for (immune, owner_stacks, later_stacks) in [(OWNER, 2, 2), (later, 3, 1)] {
        let mut s = global_control_scene(ENEMY);
        let mark = s.mechanics.modifier_definitions.get_mut(CONTROL).unwrap();
        mark.stack_mode = StackMode::AddBySource;
        mark.max_stacks = 3;
        let immunity = timed_status(
            &mut s,
            "immunity",
            StatusKind::Buff,
            2,
            &[Property::Immunity(StatusKind::Control)],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        // 回调结束前撤销免疫。主人免疫时外层继续传递，忆灵拒收内层刷新时保留一层。
        let clear = Effect::RemoveModifier {
            id: "cw/status/immunity".into(),
            target: Target::SelfUnit,
            from_any_source: false,
        };
        let recast = s.waves[0][0].actions[0].effects.clone();
        on_sprite_guard_removal(&mut s, immune, vec![immunity]);
        on_sprite_guard_removal(&mut s, ENEMY, recast);
        on_sprite_guard_removal(&mut s, immune, vec![clear]);
        let r = simulate(&s, 1).unwrap();
        assert_eq!(state(&r, immune).modifiers.len(), 1);
        check_control_stacks(&r, OWNER, &[], &[owner_stacks]);
        check_control_stacks(&r, SPRITE, &[], &[1]);
        check_control_stacks(&r, later, &[], &[later_stacks]);
    }
}

#[test]
fn another_source_refreshes_its_own_slot_without_taking_over_the_pending_one() {
    let mut s = by_source_control_scene();
    on_sprite_guard_removal(&mut s, OWNER, vec![own_control(1.)]);
    let r = simulate(&s, 1).unwrap();
    check_control_stacks(&r, OWNER, &[2], &[2]);
    check_control_stacks(&r, SPRITE, &[2], &[1]);
    check_control_stacks(&r, UnitId(3), &[2], &[2]);
}

#[test]
fn entry_recast_takes_over_the_same_original_but_leaves_independent_stacks_pending() {
    for (mode, expected) in [(StackMode::AddBySource, 0), (StackMode::Independent, 1)] {
        let mut s = on_guard_removed(vec![
            own_control(2.),
            Effect::RemoveModifier {
                id: CONTROL.into(),
                target: Target::OwnedMemosprite,
                from_any_source: true,
            },
        ]);
        s.mechanics
            .modifier_definitions
            .get_mut(CONTROL)
            .unwrap()
            .stack_mode = mode;
        s.mechanics.memosprite_status_links[1].mode = StatusLinkMode::Copy;
        let r = simulate(&s, 1).unwrap();
        // 入场时敌方控制先触发保护。回调重施并删除副本，独立叠层的旧原件仍待传递。
        let marks = &state(&r, SPRITE).modifiers;
        assert_eq!(marks.len(), expected);
        if let Some(mark) = marks.first() {
            assert_eq!(
                (mark.id.as_str(), &mark.source, mark.stacks),
                (CONTROL, &EventId::Unit(OWNER), 1)
            );
        }
    }
}

#[test]
fn same_source_resisted_refresh_keeps_the_shared_clock() {
    for (link, ticks) in [(StatusLinkMode::Shared, 2), (StatusLinkMode::Copy, 1)] {
        for (mode, stacks) in [
            (StackMode::AddBySource, 2),
            (StackMode::AddGlobal, 2),
            (StackMode::ReplaceBySource, 1),
            (StackMode::ReplaceGlobal, 1),
            (StackMode::ReplaceGroup(7), 1),
        ] {
            let mut s = global_control_scene(ENEMY);
            let mark = s.mechanics.modifier_definitions.get_mut(CONTROL).unwrap();
            mark.stack_mode = mode;
            mark.lifetime.as_mut().unwrap().event = BattleEvent::TurnStart;
            s.mechanics.memosprite_status_links[0].mode = link;
            s.allies[0].stats.speed = 120.;
            s.max_actions = 2;
            if link == StatusLinkMode::Copy {
                // 先让副本消耗自己的一个回合，再让主人行动，最后由敌人重施。
                s.mechanics.memosprites[0].unit.stats.speed = 140.;
                s.max_actions = 3;
            }
            let r = simulate(&s, 1).unwrap();
            for (id, layers, remaining) in [
                (OWNER, stacks, 2),
                (SPRITE, 1, ticks),
                (UnitId(3), stacks, 2),
            ] {
                let marks = &state(&r, id).modifiers;
                assert_eq!(marks.len(), 1);
                assert_eq!(
                    (marks[0].stacks, marks[0].remaining_ticks),
                    (layers, Some(remaining)),
                    "{link:?} {mode:?} {id:?}"
                );
            }
        }
    }
}
