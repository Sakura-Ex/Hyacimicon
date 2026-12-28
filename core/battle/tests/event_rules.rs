use crate::common::*;
use battle_core::{engine::simulate, model::*};
fn scene() -> Scenario {
    scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 50.)]],
    )
}
#[test]
fn scheduled_action_uses_own_speed_and_does_not_join_the_party() {
    let mut s = scene();
    s.max_actions = 1;
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: "guest".into(),
        speed: 200.,
        enemy: false,
        effects: vec![Effect::TrueDamage {
            amount: battle_core::expression::Expression::Constant { value: 30. },
            target: Target::SelfUnit,
        }],
    });
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::ScheduleEvent {
            id: "guest".into(),
            delay: Some(1.),
        }],
    ));
    // 隐藏独立轴不影响其到期执行。
    s.mechanics.axis_visibility.push(AxisDisplay {
        id: EventId::Axis("guest".into()),
        visibility: AxisVisibility::Hidden,
    });
    let r = simulate(&s, 1).unwrap();
    close(r.elapsed_av, 50.);
    close(state(&r, UnitId(1)).hp, 970.);
    assert_eq!(r.units.len(), 2);
}
fn mark(s: &mut Scenario, name: &str) {
    let mut effect = war_buff(s, name, &[]);
    if let Effect::AddModifier { target, .. } = &mut effect {
        *target = Target::AllEnemies
    }
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![effect],
    ));
}
#[test]
fn status_swaps_basic_and_restores_it() {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].actions = vec![
        action("original", vec![damage(10., Target::AbilityTarget)]),
        action("new", vec![damage(40., Target::AbilityTarget)]),
    ];
    mark(&mut s, "replace");
    s.mechanics
        .action_replacements
        .insert("replace".into(), vec!["new".into()]);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 960.);
    s.mechanics.triggers.clear();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
}
#[test]
fn controlled_holder_can_attack_opposing_side() {
    let mut s = scene();
    s.max_actions = 1;
    mark(&mut s, "crazy");
    s.mechanics.status_rules.insert(
        "crazy".into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: None,
        },
    );
    s.mechanics.control_actions.insert(
        "crazy".into(),
        action("forced", vec![damage(50., Target::AbilityTarget)]),
    );
    s.mechanics.control_by_holder.insert("crazy".into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 950.);
}

#[test]
fn replacement_still_requires_its_enemy_mark() {
    let mut s = scene();
    s.max_actions = 1;
    mark(&mut s, "replace");
    let mut fallback = action("fallback", vec![damage(10., Target::AllEnemies)]);
    fallback.kind = ActionKind::Skill;
    s.allies[0].actions = vec![
        action("new", vec![damage(40., Target::AbilityTarget)]),
        fallback,
    ];
    s.mechanics
        .action_replacements
        .insert("replace".into(), vec!["new".into()]);
    s.mechanics
        .required_enemy_marks
        .insert(UnitId(0), [("new".into(), "replace".into())].into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
}
