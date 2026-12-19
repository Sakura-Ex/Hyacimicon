//! 每次实际伤害结算共享同一份事件读数。
use crate::common::*;
use battle_core::{elements::Element, engine::simulate, expression::Expression, model::*};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit("hero", 100.);
    hero.actions = vec![action("strike", effects)];
    let mut s = scenario(vec![hero], vec![vec![unit("foe", 1.)]]);
    s.max_actions = 1;
    s
}

fn listen(event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: "hero".into(),
        event,
        subject: Some("hero".into()),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn record(key: &str, field: EventValue) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Event { field },
        target: Target::SelfUnit,
    }
}

fn read(key: &str, from: &str) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Variable { key: from.into() },
        target: Target::SelfUnit,
    }
}

#[test]
fn shielded_damage_resolves_after_hit_and_before_shield_break() {
    let mut s = scene(vec![damage(30., Target::AllEnemies)]);
    s.mechanics.triggers = vec![
        Trigger {
            owner: "foe".into(),
            subject: None,
            ..listen(
                BattleEvent::BattleStart,
                vec![Effect::Shield {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 30.,
                    max_total: 30.,
                    duration_turns: 1,
                    target: Target::SelfUnit,
                }],
            )
        },
        listen(BattleEvent::Hit, vec![record("hit", EventValue::Damage)]),
        listen(
            BattleEvent::DamageResolved,
            vec![
                read("resolved", "hit"),
                record("shield", EventValue::ShieldAbsorbed),
                record("loss", EventValue::HpLoss),
                Effect::Energy {
                    amount: 1.,
                    target: Target::EventTarget,
                },
            ],
        ),
        Trigger {
            subject: Some("foe".into()),
            ..listen(BattleEvent::ShieldBroken, vec![read("broken", "resolved")])
        },
    ];
    let r = simulate(&s, 42).unwrap();
    let values = &state(&r, "hero").dynamic_values;
    close(values["broken"], 30.);
    close(values["shield"], 30.);
    close(values["loss"], 0.);
    close(state(&r, "foe").energy, 1.);
}

#[test]
fn break_resolves_without_hit_and_hp_costs_are_excluded() {
    let mut s = scene(vec![
        Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.1 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        },
        Effect::ElementalToughness {
            amount: 10.,
            element: Element::Fire,
            ignore_weakness: 1.,
            efficiency: 0.,
            super_break: None,
            break_damage: BreakDamage {
                level_multiplier: 10.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target: Target::AllEnemies,
        },
    ]);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert("foe".into(), 10.);
    s.mechanics.max_toughness.insert("foe".into(), 20.);
    s.mechanics.opening_enemy_hp_loss_percent = 5;
    s.mechanics.triggers = vec![
        Trigger {
            subject: None,
            ..listen(
                BattleEvent::DamageResolved,
                vec![
                    record("damage", EventValue::Damage),
                    Effect::Energy {
                        amount: 1.,
                        target: Target::SelfUnit,
                    },
                ],
            )
        },
        listen(
            BattleEvent::Hit,
            vec![Effect::Energy {
                amount: 10.,
                target: Target::SelfUnit,
            }],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    let hero = state(&r, "hero");
    close(hero.energy, 1.);
    close(hero.dynamic_values["damage"], 20.);
    close(hero.hp, 900.);
    close(state(&r, "foe").hp, 930.);
}

#[test]
fn nested_attack_cannot_change_the_outer_hit_snapshot() {
    use EventValue::*;
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![damage(12., Target::AllEnemies)],
    }]);
    let fields = [AttackId, SegmentIndex, HitIndex, TargetCount, Damage];
    let mut on_hit: Vec<_> = fields
        .iter()
        .map(|&field| record(&format!("hit_{field:?}"), field))
        .collect();
    on_hit.push(Effect::AttackInstance {
        effects: vec![damage(3., Target::AllEnemies)],
    });
    on_hit.push(record("restored_id", AttackId));
    s.mechanics.triggers = vec![
        Trigger {
            uses: 1,
            ..listen(BattleEvent::Hit, on_hit)
        },
        listen(
            BattleEvent::DamageResolved,
            fields
                .iter()
                .map(|&field| record(&format!("resolved_{field:?}"), field))
                .collect(),
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "foe").hp, 985.);
    let values = &state(&r, "hero").dynamic_values;
    for field in fields {
        close(
            values[&format!("hit_{field:?}")],
            values[&format!("resolved_{field:?}")],
        );
    }
    close(values["restored_id"], values["hit_AttackId"]);
    close(values["resolved_Damage"], 12.);
    close(values["resolved_HitIndex"], 1.);
    close(values["resolved_SegmentIndex"], 1.);
    close(values["resolved_TargetCount"], 1.);
}

#[test]
fn unrelated_events_have_no_attack_snapshot() {
    for field in [
        EventValue::AttackId,
        EventValue::SegmentIndex,
        EventValue::HitIndex,
        EventValue::TargetCount,
    ] {
        let mut s = scene(vec![damage(1., Target::AllEnemies)]);
        s.mechanics.triggers.push(Trigger {
            subject: None,
            ..listen(BattleEvent::BattleStart, vec![record("invalid", field)])
        });
        assert!(simulate(&s, 42).unwrap_err().contains("attack context"));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn event_and_value_names_round_trip() {
    let value = serde_json::to_value(listen(
        BattleEvent::DamageResolved,
        vec![record("id", EventValue::AttackId)],
    ))
    .unwrap();
    assert_eq!(value["event"], "damage_resolved");
    let decoded: Trigger = serde_json::from_value(value).unwrap();
    assert_eq!(decoded.event, BattleEvent::DamageResolved);
    for (field, name) in [
        (EventValue::AttackId, "attack_id"),
        (EventValue::SegmentIndex, "segment_index"),
        (EventValue::HitIndex, "hit_index"),
        (EventValue::TargetCount, "target_count"),
    ] {
        assert_eq!(serde_json::to_value(field).unwrap(), name);
    }
}
