//! 暂停按状态来源叠加。行动距离冻结期间仍能响应队友的攻击。
use super::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    expression::Expression,
    modifiers::{Property, TickUnit},
};

const PAUSE: &str = "cw/status/pause";
const HOLDER: UnitId = UnitId(1);

fn pause(s: &mut Scenario) -> Effect {
    s.allies[1].initial_hp = 800.;
    let effect = timed_status(
        s,
        "pause",
        StatusKind::Buff,
        4,
        &[Property::Restrict(Permission::ActionBar)],
        None,
        Target::AllyLowestHp,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut(PAUSE)
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .unit = TickUnit::Source;
    effect
}

fn release() -> Effect {
    Effect::RevokeModifier { id: PAUSE.into() }
}

fn blocked_team(advance: Effect) -> Scenario {
    let mut s = team();
    let lock = pause(&mut s);
    for id in [HOLDER, UnitId(3)] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.)].into(),
                resistance: [(Element::Wind, 0.)].into(),
            },
        );
    }
    start(&mut s, 0, lock.clone());
    start(&mut s, 2, lock);
    start(&mut s, 0, advance);
    s.allies[2].actions[0] = action(
        "strike",
        vec![
            damage(3., Target::AllEnemies),
            release(),
            pull(Target::AllAllies, 1.),
        ],
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        uses: 1,
        ..Trigger::new(
            HOLDER,
            BattleEvent::Hit,
            vec![Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 7. },
                element: DamageElement::Fixed {
                    element: Element::Wind,
                },
                attack_type: AttackType::Pursued,
                can_crit: false,
                counts_as_hit: false,
                target: Target::EventTarget,
            }],
        )
    });
    s
}

#[test]
fn one_source_left_still_prevents_travel_and_group_advances_but_keeps_reactions() {
    for advance in full_advances(Target::AllAllies) {
        let s = blocked_team(advance);
        let result = check(&s, &[2, 0], [2, 0, 2]);
        let holder = state(&result, HOLDER);
        assert_eq!(holder.modifiers.len(), 1);
        assert_eq!(holder.modifiers[0].source, UnitId(0).into());
        close(holder.remaining_distance, 10_000.);
        close(result.elapsed_av, 100.);
        // 两次直接命中各 3 点，禁用期间的场上监听再追加一次 7 点。
        close(state(&result, UnitId(3)).hp, 987.);
    }
}

#[test]
fn final_release_continues_from_frozen_distance_without_banking_earlier_pulls() {
    for advance in full_advances(Target::AllAllies) {
        let mut s = blocked_team(advance);
        s.allies[0].actions[0] = action("release", vec![release()]);
        let result = check(&s, &[2, 0], [2, 0, 1]);
        assert!(state(&result, HOLDER).modifiers.is_empty());
        close(result.elapsed_av, 50.);
        close(state(&result, UnitId(3)).hp, 990.);
    }
}

#[test]
fn an_already_ready_axis_waits_for_its_last_release_and_runs_once() {
    let mut s = team();
    let lock = pause(&mut s);
    start(&mut s, 0, pull(Target::AllAllies, 1.));
    start(&mut s, 0, lock.clone());
    start(&mut s, 2, lock);
    for owner in [0, 2] {
        s.allies[owner].actions[0] = action("release", vec![release()]);
    }
    s.max_actions = 4;
    let result = check(&s, &[2, 0], [2, 0, 1, 1]);
    close(result.elapsed_av, 50.);
}

#[test]
fn timed_release_resumes_a_partially_advanced_axis_once() {
    let mut s = team();
    let lock = pause(&mut s);
    s.mechanics
        .modifier_definitions
        .get_mut(PAUSE)
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .ticks = 1;
    start(&mut s, 1, pull(Target::SelfUnit, 0.5));
    start(&mut s, 2, lock);
    s.max_actions = 2;
    // 来源在 100 AV 行动并解除暂停。持有者只需再走原来剩余的一半距离。
    let result = check(&s, &[], [2, 1]);
    close(result.elapsed_av, 125.);
    assert!(state(&result, HOLDER).modifiers.is_empty());
}

#[test]
fn only_the_selected_owners_active_summons_join_the_ready_group_once() {
    let mut s = sprite_team(3);
    let mut second = s.mechanics.memosprites[0].clone();
    second.owner = UnitId(1);
    second.unit.id = UnitId(5);
    second.position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 4,
    };
    s.mechanics.memosprites.push(second);
    start(&mut s, 1, Effect::SummonMemosprite { id: UnitId(5) });
    add_helper(&mut s, 2);
    let mut other = s.mechanics.traditional_summons[0].clone();
    other.id = "other".into();
    other.owner = UnitId(1);
    s.mechanics.traditional_summons.push(other);
    start(&mut s, 2, with_summons(Target::SelfUnit));
    s.max_actions = 3;
    let ready = [
        UnitId(2).into(),
        EventId::Axis("helper".into()),
        UnitId(4).into(),
    ];
    let result = check_axes(&s, 42, &ready, [2, 4]);
    close(result.elapsed_av, 0.);
    close(state(&result, UnitId(5)).remaining_distance, 10_000.);
}
