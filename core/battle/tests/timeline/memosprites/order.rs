//! 同优先级和同生命比例按实际入场次序处理。4 先于 3 入场。
use super::*;
use battle_core::{
    engine::{BattleSession, BattleStep},
    modifiers::{Lifetime, TickUnit},
};

fn reversed() -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), unit(UnitId(1), 100.)],
        vec![vec![unit(UnitId(2), 200.)]],
    );
    s.max_actions = 1;
    for i in 0..2 {
        s.mechanics.memosprites.push(Memosprite {
            owner: UnitId(i),
            unit: unit(UnitId(i + 3), 1.),
            position: BattlePosition::Line {
                row: BattleRow::Front,
                slot: i + 2,
            },
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
    }
    for i in [1, 0] {
        s.mechanics.triggers.push(Trigger::new(
            UnitId(i),
            BattleEvent::BattleStart,
            vec![Effect::SummonMemosprite { id: UnitId(i + 3) }],
        ));
    }
    s
}

#[test]
fn next_action_blast_follows_the_ready_group_before_its_center() {
    let mut s = reversed();
    let (center, neighbor, sprite) = (UnitId(0), UnitId(1), UnitId(4));
    // 插入窗口保留尚未消费的就绪组，便于对照选人、公开顺序和实际首动。
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("ult", vec![damage(10., Target::AllEnemies)])
    });
    s.mechanics.triggers.push(Trigger::new(
        center,
        BattleEvent::BattleStart,
        vec![Effect::ActImmediately],
    ));
    s.mechanics.triggers.push(Trigger::new(
        neighbor,
        BattleEvent::BattleStart,
        vec![
            Effect::AdvanceWithSummons {
                target: Target::SelfUnit,
                excluded: vec![],
                after: None,
            },
            Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::AllyBlast(center),
                    order: TargetOrder::NextAction,
                    count: Some(1),
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::Energy {
                    target: Target::ContextTarget,
                    amount: 7.,
                }],
            },
        ],
    ));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected ultimate window")
    };
    let ready: Vec<_> = d
        .observation
        .scheduled_axes()
        .take_while(|a| a.waiting_av == Some(0.))
        .map(|a| a.id.clone())
        .collect();
    assert_eq!(ready, [neighbor, sprite, center].map(EventId::Unit));
    assert_eq!(d.observation.units[1].energy, 7., "first scheduled ally");
    let id = d.id;
    session.submit(id, None).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected the neighbor's turn")
    };
    assert_eq!(d.observation.units[d.legal[0].actor].id, neighbor);
}

#[test]
fn same_priority_ultimates_follow_entry_order_in_both_modes() {
    let mut s = reversed();
    for (sprite, power) in s.mechanics.memosprites.iter_mut().zip([100., 200.]) {
        sprite.unit.initial_energy = 100.;
        sprite.unit.actions = vec![Action {
            kind: ActionKind::Ultimate,
            energy_cost: 100.,
            ..action("ult", vec![damage(power, Target::AllEnemies)])
        }];
    }
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected ultimate window")
    };
    let ids: Vec<_> = d
        .legal
        .iter()
        .map(|op| d.observation.units[op.actor].id)
        .collect();
    assert_eq!(ids, [UnitId(4), UnitId(3)]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 800.);
    close(state(&r, UnitId(4)).energy, 0.);
    close(state(&r, UnitId(3)).energy, 100.);
}

#[test]
fn same_hp_ratio_prefers_the_first_arrival() {
    let mut s = reversed();
    s.waves[0][0].actions = vec![action("attack", vec![damage(10., Target::EnemyLowestHp)])];
    for sprite in &mut s.mechanics.memosprites {
        sprite.unit.initial_hp = 500.;
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(4)).hp, 490.);
    close(state(&r, UnitId(3)).hp, 500.);
}

#[test]
fn first_expiry_dismisses_the_second_recipient_before_its_energy_gain() {
    let mut s = reversed();
    s.max_av = 1.;
    let one = Expression::Constant { value: 1. };
    s.mechanics.modifier_definitions.insert(
        "refund".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::CycleStart,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
            properties: vec![PropertyChange {
                property: Property::LimitedHealingOnHit {
                    hits: 1,
                    full_hp_energy: 10,
                },
                value: one.clone(),
            }],
        },
    );
    for trigger in &mut s.mechanics.triggers {
        trigger.effects.push(Effect::AddModifier {
            id: "refund".into(),
            target: Target::OwnedMemosprite,
            stacks: one.clone(),
        });
    }
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(4).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::EnergyGained,
            vec![Effect::DismissMemosprite { id: UnitId(3) }],
        )
    });
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(3).into()),
        ..Trigger::new(
            UnitId(0),
            BattleEvent::EnergyGained,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 7.,
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(4)).energy, 10.);
    assert!(!state(&r, UnitId(3)).alive);
    close(state(&r, UnitId(3)).energy, 0.);
    close(state(&r, UnitId(0)).energy, 0.);
}

#[test]
fn support_selection_uses_entry_order_where_there_are_no_slots() {
    let mut s = reversed();
    for sprite in &mut s.mechanics.memosprites {
        sprite.position = BattlePosition::Support;
    }
    s.waves[0][0].stats.speed = 1.;
    s.allies[0].actions = vec![action(
        "supply",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Support,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::Energy {
                target: Target::ContextTarget,
                amount: 7.,
            }],
        }],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(4)).energy, 7.);
    close(state(&r, UnitId(3)).energy, 0.);
}

#[cfg(feature = "diagnostics")]
fn linked_team() -> Scenario {
    let mut s = reversed();
    let mut link = damage_mark(&mut s, "link", 0.);
    let Effect::AddModifier { target, .. } = &mut link else {
        unreachable!()
    };
    *target = Target::AllAllies;
    s.mechanics.triggers.push(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![link],
    ));
    s.allies[0].initial_hp = 100.;
    s.waves[0][0].actions = vec![action("attack", vec![damage(40., Target::EnemyLowestHp)])];
    s
}

#[cfg(feature = "diagnostics")]
fn sprite_recipients(s: &Scenario, kind: &str) -> Vec<UnitId> {
    let r = battle_core::diagnostics::simulate(s, 42, true).unwrap();
    r.events
        .iter()
        .filter(|event| event.kind == kind)
        .filter_map(|event| match event.target {
            Some(EventId::Unit(id @ UnitId(3 | 4))) => Some(id),
            _ => None,
        })
        .collect()
}

#[cfg(feature = "diagnostics")]
#[test]
fn shared_hits_follow_entry_order() {
    let mut s = linked_team();
    s.mechanics.team_damage_shares.insert("link".into(), None);
    assert_eq!(sprite_recipients(&s, "damage"), [UnitId(4), UnitId(3)]);
}

#[cfg(feature = "diagnostics")]
#[test]
fn shared_guard_removal_follows_entry_order() {
    let mut s = linked_team();
    s.allies[0].initial_hp = 1.;
    s.mechanics.death_guards.insert("link".into(), 0.1);
    assert_eq!(
        sprite_recipients(&s, "modifier_removed"),
        [UnitId(4), UnitId(3)]
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn revocation_follows_entry_order() {
    let mut s = linked_team();
    s.mechanics
        .triggers
        .last_mut()
        .unwrap()
        .effects
        .push(Effect::RevokeModifier { id: "link".into() });
    assert_eq!(
        sprite_recipients(&s, "modifier_removed"),
        [UnitId(4), UnitId(3)]
    );
}
