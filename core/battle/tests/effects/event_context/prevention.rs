//! 固定点数保命沿用扣血和无法战斗前的事件目标。
use super::*;
use BattleRow::{Back, Front};
use Expression::{Constant, Variable};

#[test]
fn front_guard_skips_an_unaffordable_payment_without_consuming_the_marker() {
    let owner = UnitId(1);
    use ResourceDomain::{Integer, Real};
    for (domain, floor, cost, protected) in [
        (Integer, 6., 4., true),
        (Integer, 7., 4., false),
        (Real, 9., 1., true),
        (Real, 9., f64::from_bits(1_f64.to_bits() + 1), false),
        (Real, 0., 10., true),
        (Real, 1., 10., false),
        (Real, 1e-16, 10., false),
        (Real, f64::from_bits(1), 10., false),
    ] {
        let mut s = lethal_case(1000.);
        s.mechanics.ally_positions = vec![
            BattlePosition::Line {
                row: Front,
                slot: 0,
            },
            BattlePosition::Line { row: Back, slot: 0 },
        ];
        s.mechanics
            .dynamic_values
            .insert(owner, [("meter".into(), 10.), ("used".into(), 0.)].into());
        s.mechanics
            .resource_limits
            .entry(owner)
            .or_default()
            .insert(
                "meter".into(),
                ResourceLimit {
                    domain,
                    minimum: floor,
                    maximum: ResourceMaximum::Fixed(10.),
                },
            );
        s.mechanics.front_lethal_guards.insert(
            owner,
            FrontLethalGuard {
                resource: "meter".into(),
                used: "used".into(),
                cost,
                after_payment: vec![],
            },
        );
        let result = simulate(&s, 42).unwrap();
        let fields = &state(&result, owner).dynamic_values;
        let target = state(&result, UnitId(0));
        assert_eq!(target.hp, if protected { 1. } else { 500. });
        assert_eq!(target.revivals_left, u8::from(protected));
        assert_eq!(fields[&"used".into()], f64::from(protected));
        assert_eq!(
            fields[&"meter".into()],
            if protected { 10. - cost } else { 10. }
        );
    }
}

#[test]
fn front_guard_keeps_nested_credit_and_the_original_payment_snapshot() {
    let owner = UnitId(1);
    let mut s = lethal_case(1000.);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: Front,
            slot: 0,
        },
        BattlePosition::Line { row: Back, slot: 0 },
    ];
    s.mechanics
        .dynamic_values
        .insert(owner, [("meter".into(), 10.), ("used".into(), 0.)].into());
    let save = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    };
    let meter = || Variable {
        key: "meter".into(),
    };
    s.mechanics.front_lethal_guards.insert(
        owner,
        FrontLethalGuard {
            resource: "meter".into(),
            used: "used".into(),
            cost: 4.,
            after_payment: vec![save("final", meter())],
        },
    );
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            owner,
            "used",
            vec![
                save("charged", meter()),
                save(
                    "meter",
                    Expression::Add {
                        left: meter().into(),
                        right: Constant { value: 3. }.into(),
                    },
                ),
            ],
        ));
    s.mechanics
        .register_trigger(Trigger::on_dynamic_value_change(
            owner,
            "meter",
            vec![
                record("before", EventValue::DynamicValueBefore),
                record("after", EventValue::DynamicValueAfter),
            ],
        ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, UnitId(0)).hp, 1.);
    let v = &state(&r, owner).dynamic_values;
    assert_eq!((v[&"used".into()], v[&"charged".into()]), (1., 6.));
    assert_eq!((v[&"before".into()], v[&"after".into()]), (10., 6.));
    assert_eq!((v[&"meter".into()], v[&"final".into()]), (9., 9.));
}

#[test]
fn point_floor_respects_current_hp_and_recoverable_cap() {
    for (amount, expected) in [(1., 50.), (123.5, 123.5), (1000., 810.)] {
        let mut s = lethal_case(950.);
        s.add_permanent_wound().unwrap();
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::HpLost,
            vec![Effect::RestoreEventHpPoints { amount }],
        ));
        let r = simulate(&s, 42).unwrap();
        // 1000 - 950 × 20% = 810。低于当前生命的下限保留原值。
        close(state(&r, UnitId(0)).recoverable_hp_cap, 810.);
        close(state(&r, UnitId(0)).hp, expected);
    }
}

#[test]
fn point_floor_requires_a_positive_finite_amount_and_hp_loss_context() {
    for amount in [0., -1., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut s = lethal_case(1000.);
        s.mechanics.triggers.push(hook(
            UnitId(1),
            BattleEvent::BeforeIncapacitation,
            vec![Effect::RestoreEventHpPoints { amount }],
        ));
        assert!(simulate(&s, 42)
            .unwrap_err()
            .contains("finite and positive"));
    }
    let mut s = lethal_case(1000.);
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::Hit,
        vec![Effect::RestoreEventHpPoints { amount: 1. }],
    ));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("HP loss or prevention"));
}

#[cfg(feature = "diagnostics")]
#[test]
fn both_restore_inputs_keep_their_json_and_trace_the_actual_increase() {
    use serde_json::json;
    for (input, restored) in [
        (json!({"type":"restore_event_hp","fraction":0.25}), 250.),
        (json!({"type":"restore_event_hp_points","amount":1.0}), 1.),
        (
            json!({"type":"restore_event_hp_points","amount":900.0}),
            800.,
        ),
    ] {
        let effect: Effect = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(serde_json::to_value(&effect).unwrap(), input);
        let mut s = lethal_case(1000.);
        s.add_permanent_wound().unwrap();
        s.mechanics.triggers.push(hook(
            UnitId(1),
            BattleEvent::BeforeIncapacitation,
            vec![effect],
        ));
        let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
        let mut events = r.events.iter().filter(|e| e.kind == "restore_hp");
        let e = events.next().unwrap();
        assert_eq!(e.actor, EventId::Unit(UnitId(1)));
        assert_eq!(e.target.clone(), Some(EventId::Unit(UnitId(0))));
        assert_eq!(e.amount, Some(restored));
        assert!(events.next().is_none());
    }
}

// encyclopedia-4.6.54-679438c4be1c / character_details / characters-034
// 遐蝶后台忆灵天赋「月茧荫蔽的身躯」1407020301、1407020302、1407020303。
// helper 代表后台遐蝶。阵容、面板、复活、能量计数和逐人结算顺序均为合成配置。
// 新蕊按保命判定时的已知余额输入，致命扣血的资源换算另行核对。
fn write(key: &str, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

fn cocoon(subject: UnitId, cost: f64) -> Trigger {
    let balance = Variable {
        key: "newbud".into(),
    };
    let price = Constant { value: cost };
    let protect = Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::EventFlag {
                    flag: EventFlag::Lethal,
                },
                Condition::Compare {
                    left: Variable { key: "used".into() },
                    comparison: Comparison::Equal,
                    right: Constant { value: 0. },
                },
                Condition::Compare {
                    left: balance.clone(),
                    comparison: Comparison::GreaterEqual,
                    right: price.clone(),
                },
            ],
        },
        then_effects: vec![
            Effect::RestoreEventHpPoints { amount: 1. },
            write(
                "newbud",
                Expression::Subtract {
                    left: balance.into(),
                    right: price.into(),
                },
            ),
            write("used", Constant { value: 1. }),
        ],
        else_effects: vec![],
    };
    Trigger {
        subject: Some(subject.into()),
        ..hook(UnitId(1), BattleEvent::BeforeIncapacitation, vec![protect])
    }
}

fn scene(cost: f64, balance: f64) -> Scenario {
    let mut s = lethal_case(1000.);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: Front,
            slot: 0,
        },
        BattlePosition::Line { row: Back, slot: 0 },
    ];
    s.mechanics.dynamic_values.insert(
        UnitId(1),
        [("newbud".into(), balance), ("used".into(), 0.)].into(),
    );
    s.mechanics.triggers.extend([
        cocoon(UnitId(0), cost),
        hook(UnitId(1), BattleEvent::Heal, vec![reward(40.)]),
    ]);
    s
}

#[test]
fn each_star_threshold_prevents_once_without_healing_or_system_revival() {
    for cost in [50_000., 30_000., 10_000.] {
        for extra in [-1., 0., 123.] {
            let mut s = scene(cost, cost + extra);
            s.allies[0].stats.incoming_healing_bonus = 0.5;
            s.allies[1].stats.healing_bonus = 1.;
            let r = simulate(&s, 42).unwrap();
            let hero = state(&r, UnitId(0));
            let owner = state(&r, UnitId(1));
            let saved = extra >= 0.;
            close(hero.hp, if saved { 1. } else { 500. });
            assert_eq!(hero.revivals_left, u8::from(saved));
            close(r.penalty_av, if saved { 0. } else { 5. });
            // 死亡 +1，系统复活 +10，治疗 +40。
            close(owner.energy, if saved { 0. } else { 11. });
            close(owner.dynamic_values[&"used".into()], f64::from(saved));
            close(
                owner.dynamic_values[&"newbud".into()],
                if saved { extra } else { cost + extra },
            );
        }
    }
}

#[test]
fn insufficient_balance_leaves_the_same_front_ally_eligible_after_revival() {
    let mut s = scene(10_000., 9_999.);
    // 合成补款时点，用于检查同一监听在下次致命伤时仍然有效。
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::Revive,
        vec![write("newbud", Constant { value: 10_000. })],
    ));
    s.waves[0][0].actions[0]
        .effects
        .push(damage(1000., Target::AllEnemies));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 1.);
    assert_eq!(state(&r, UnitId(0)).revivals_left, 0);
    close(state(&r, UnitId(1)).energy, 11.);
    close(state(&r, UnitId(1)).dynamic_values[&"newbud".into()], 0.);
}

#[test]
fn next_action_uses_system_revival_after_the_one_save_is_spent() {
    let mut s = scene(10_000., 20_000.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 500.);
    assert_eq!(state(&r, UnitId(0)).revivals_left, 0);
    close(state(&r, UnitId(1)).energy, 11.);
    close(
        state(&r, UnitId(1)).dynamic_values[&"newbud".into()],
        10_000.,
    );
}

#[test]
fn two_front_allies_in_one_aoe_share_one_save_even_with_twice_the_cost() {
    let mut s = scene(30_000., 60_000.);
    s.allies.push(unit(UnitId(2), 1.));
    crate::common::number_enemies(&mut s);
    s.mechanics.ally_positions.push(BattlePosition::Line {
        row: Front,
        slot: 1,
    });
    s.mechanics.triggers.push(cocoon(UnitId(2), 30_000.));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 1.);
    assert!(!state(&r, UnitId(2)).alive);
    close(
        state(&r, UnitId(1)).dynamic_values[&"newbud".into()],
        30_000.,
    );
}

#[test]
fn lethal_front_hp_cost_and_lethal_back_row_damage_do_not_consume_the_save() {
    let mut s = scene(50_000., 50_000.);
    let mut reserve = unit(UnitId(2), 1.);
    reserve.initial_hp = 100.;
    s.allies.push(reserve);
    crate::common::number_enemies(&mut s);
    s.mechanics
        .ally_positions
        .push(BattlePosition::Line { row: Back, slot: 1 });
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::ConsumeHp {
            cost: HpCost::Current { ratio: 1. },
            minimum_hp: 0.,
            target: Target::SelfUnit,
        }],
    ));
    s.waves[0][0].actions[0].effects = vec![damage(100., Target::AllEnemies)];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 400.);
    assert_eq!(state(&r, UnitId(0)).revivals_left, 0);
    assert!(!state(&r, UnitId(2)).alive);
    close(
        state(&r, UnitId(1)).dynamic_values[&"newbud".into()],
        50_000.,
    );
    close(state(&r, UnitId(1)).dynamic_values[&"used".into()], 0.);
}
