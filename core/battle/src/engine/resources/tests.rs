//! 结算口径和真实事件的边界回归。
use super::*;

const LARGE: f64 = 9_007_199_254_740_992.; // 2^53，正向相邻余额相差两点。

#[test]
fn real_delta_preserves_cancellation_across_zero() {
    for (before, minimum, maximum) in [(-1e16, -1e16, 1.), (1e16, -1., 1e16)] {
        let change = ValueChange::bounded(
            before,
            Request::Delta(-before),
            minimum,
            maximum,
            ChangeReason::Assign,
        );
        assert_eq!(
            (change.after, change.overflow, change.underflow),
            (0., 0., 0.)
        );
    }
}

#[test]
fn real_receipts_keep_low_bits_at_the_limit_and_across_overflow() {
    let tiny = f64::from_bits(1);
    let next = f64::from_bits(1_f64.to_bits() + 1);
    let half = f64::EPSILON / 2.;
    for (before, amount, cap, overflow) in [
        (0.1, 0.2, 0.3, 2_f64.powi(-55)),
        (tiny, 1., 1., tiny),
        (1., half, 1., half),
        (1., next, 1., next),
        (f64::MAX, f64::MAX, f64::MAX, f64::MAX),
    ] {
        let change = Range::capped(cap)
            .settle(before, Request::Delta(amount), ChangeReason::Assign)
            .unwrap();
        assert_eq!(
            (change.after, change.overflow, change.underflow),
            (cap, overflow, 0.)
        );
    }
    let unbounded = Range::capped(f64::INFINITY);
    assert!(unbounded
        .settle(f64::MAX, Request::Delta(f64::MAX), ChangeReason::Assign)
        .unwrap_err()
        .contains("resource balance"));
}

#[test]
fn energy_preserves_both_endpoints_and_reports_excess_before_rounding() {
    let delta = |before, amount, cap, reason| {
        Range::capped(cap)
            .settle(before, Request::Delta(amount), reason)
            .unwrap()
    };
    let reason = ChangeReason::Energy(FixedEffect);
    for (requested, expected, actual, overflow) in [
        (1., LARGE, 0., 0.),
        (3., LARGE + 4., 4., 0.),
        (5., LARGE + 4., 4., 1.),
    ] {
        let change = delta(LARGE, requested, LARGE + 4., reason);
        assert_eq!((change.before, change.after), (LARGE, expected));
        assert_eq!((change.requested, change.actual), (requested, actual));
        assert_eq!((change.overflow, change.underflow), (overflow, 0.));
    }
    let full = delta(f64::MAX, f64::MAX, f64::MAX, reason);
    assert_eq!(
        (full.after, full.actual, full.overflow),
        (f64::MAX, 0., f64::MAX)
    );
    let drained = delta(1.25, -3.5, 5., reason);
    assert_eq!(
        (
            drained.after,
            drained.actual,
            drained.overflow,
            drained.underflow
        ),
        (0., -1.25, 0., 2.25)
    );
}

#[test]
fn assignment_preserves_the_target_even_when_the_delta_loses_it() {
    let tiny = f64::from_bits(1);
    let change = ValueChange::assign(f64::MAX, tiny, None, ChangeReason::Assign);
    assert_eq!(change.actual, -f64::MAX);
    assert_eq!(change.after.to_bits(), 1);
    assert_ne!(change.before + change.actual, change.after);
    let negative = ValueChange::assign(0., -2., None, ChangeReason::Assign);
    assert_eq!((negative.after, negative.underflow), (-2., 0.));
    let restored = ValueChange::assign(1., -2., Some(7.), ChangeReason::Restore);
    assert_eq!(
        (restored.after, restored.actual, restored.underflow),
        (0., -1., 2.)
    );
    assert_eq!(restored.reason, ChangeReason::Restore);
    let zero = ValueChange::assign(1., -0., Some(7.), ChangeReason::Assign);
    assert!(zero.after.is_sign_negative());
    let stronger = ValueChange::assign(
        8.,
        6.,
        Some(3.),
        ChangeReason::Shield(ShieldMode::KeepStronger),
    );
    assert_eq!(
        (
            stronger.after,
            stronger.actual,
            stronger.overflow,
            stronger.underflow
        ),
        (8., 0., 3., 5.)
    );
}

#[test]
fn explicit_fill_preserves_the_cap_even_when_the_computed_gap_rounds_down() {
    let (before, cap) = (16.1_f64, 100.8_f64);
    let gap = cap - before;
    let short = f64::from_bits(gap.to_bits() - 1);
    for reason in [ChangeReason::Energy(FixedEffect), ChangeReason::Ultimate] {
        let filled = Range::capped(cap)
            .settle(before, Request::Set(cap), reason)
            .unwrap();
        assert_eq!(
            (filled.after, filled.actual, filled.overflow),
            (cap, gap, 0.)
        );
        for amount in [short, gap] {
            let added = Range::capped(cap)
                .settle(before, Request::Delta(amount), reason)
                .unwrap();
            assert_eq!(added.after, before + amount);
            assert!(added.after < cap);
        }
    }
    for reason in [ChangeReason::Healing, ChangeReason::Supply] {
        let filled = ValueChange::replenish(before, 100., cap, reason);
        assert_eq!(
            (filled.after, filled.actual, filled.overflow),
            (cap, gap, 100. - gap)
        );
        assert!(ValueChange::replenish(before, short, cap, reason).after < cap);
    }
    let floor = ValueChange::hp_cost(104., 104. - 10.4, 10.4);
    assert_eq!((floor.after, floor.underflow), (10.4, 0.));
}

#[test]
fn credited_healing_paid_costs_and_measured_deltas_round_differently() {
    for reason in [ChangeReason::Healing, ChangeReason::Supply] {
        let change = ValueChange::replenish(LARGE, 1., LARGE + 4., reason);
        assert_eq!(
            (change.after, change.actual, change.overflow),
            (LARGE, 1., 0.)
        );
    }
    let paid = ValueChange::payment(2. * LARGE, 1.);
    assert_eq!((paid.after, paid.actual), (2. * LARGE, -1.));
    let consumed = ValueChange::hp_cost(2. * LARGE, 1., 0.);
    assert_eq!(
        (consumed.after, consumed.actual, consumed.underflow),
        (2. * LARGE, 0., 0.)
    );
    let guarded = ValueChange::hp_cost(3., 5., 1.);
    assert_eq!(
        (guarded.after, guarded.actual, guarded.underflow),
        (1., -2., 3.)
    );
    let protected = ValueChange::hp_cost(3., 5., 4.);
    assert_eq!(
        (protected.after, protected.actual, protected.underflow),
        (3., 0., 5.)
    );
}

#[test]
fn points_keep_large_integer_requests_and_reject_invalid_payments() {
    let reason = ChangeReason::SkillPoints(FixedEffect);
    for invalid in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 0.25] {
        assert_eq!(
            ValueChange::points(1, invalid, 5, reason).unwrap_err(),
            "skill point change must be an integer"
        );
    }
    let gain = ValueChange::points(1, 1000., 255, reason).unwrap();
    assert_eq!(
        (gain.before, gain.after, gain.actual, gain.overflow),
        (1, 255, 254., 746.)
    );
    let drain = ValueChange::points(1, -1000., 255, reason).unwrap();
    assert_eq!((drain.after, drain.actual, drain.underflow), (0, -1., 999.));
    assert_eq!(
        ValueChange::point_payment(1, 2).unwrap_err(),
        "insufficient skill points"
    );
}

#[cfg(feature = "diagnostics")]
mod battle {
    use super::*;
    use crate::expression::Expression;

    const OWNER: UnitId = UnitId(0);

    fn duel() -> Scenario {
        crate::diagnostics::ScenarioFile::from_slice(include_bytes!("../../../examples/duel.json"))
            .unwrap()
            .battle
    }

    fn start(scene: &Scenario) -> State<'_, StandardDamage> {
        State::new(State::prepare(scene, StandardDamage).unwrap(), 1, false)
    }

    fn record(key: &str, field: EventValue) -> Effect {
        Effect::SetDynamicValue {
            target: Target::SelfUnit,
            key: key.into(),
            value: Expression::Event { field },
        }
    }

    fn value(state: &State<'_, StandardDamage>, key: &str) -> Option<f64> {
        state.units[OWNER].dynamic_values.get(&key.into()).copied()
    }

    #[test]
    fn payment_rejects_partial_debits_and_caps_written_in_either_order() {
        let mut scene = duel();
        let cap = ValueKey::from("capacity");
        let stock = ValueKey::from("stock");
        scene
            .mechanics
            .dynamic_values
            .insert(OWNER, [(cap.clone(), 5.), (stock.clone(), 4.)].into());
        scene
            .mechanics
            .resource_limits
            .entry(OWNER)
            .or_default()
            .insert(
                stock.clone(),
                ResourceLimit {
                    minimum: 1.,
                    maximum: ResourceMaximum::Variable(cap.clone()),
                    domain: ResourceDomain::Integer,
                },
            );
        let mut state = start(&scene);
        for writes in [
            [(&cap, 2.), (&stock, 3.)],
            [(&stock, 3.), (&cap, 2.)],
            [(&stock, 0.), (&cap, 2.)],
        ] {
            assert!(state.prepare_payment_fields(OWNER, OWNER, writes).is_err());
            assert_eq!(value(&state, "capacity"), Some(5.));
            assert_eq!(value(&state, "stock"), Some(4.));
        }
        // 余额和上限同时扩大，按任一顺序声明都能写入新的合法区间。
        for writes in [[(&cap, 7.), (&stock, 6.)], [(&stock, 6.), (&cap, 7.)]] {
            let mut next = state.clone();
            let fields = next.prepare_payment_fields(OWNER, OWNER, writes).unwrap();
            next.write_values(|batch| {
                fields.stage(batch);
                Ok(())
            })
            .unwrap();
            assert_eq!(value(&next, "capacity"), Some(7.));
            assert_eq!(value(&next, "stock"), Some(6.));
        }
        let fields = state
            .prepare_payment_fields(OWNER, OWNER, [(&cap, 2.), (&stock, 1.)])
            .unwrap();
        state
            .write_values(|write| {
                fields.stage(write);
                Ok(())
            })
            .unwrap();
        assert_eq!(value(&state, "stock"), Some(1.));
    }

    #[test]
    fn zero_cap_converts_only_for_dedicated_resources() {
        for dedicated in [false, true] {
            let mut scene = duel();
            scene.allies[0].max_energy = 0.;
            if dedicated {
                let mut ultimate = scene.allies[0].actions[0].clone();
                ultimate.kind = ActionKind::Ultimate;
                ultimate.id = "burst".into();
                scene.allies[0].actions.push(ultimate);
                scene
                    .mechanics
                    .resources
                    .insert(OWNER, ResourceDefinition::paid(2., 8., 6.));
            }
            scene.mechanics.register_trigger(Trigger::new(
                OWNER,
                BattleEvent::EnergyChanged,
                vec![
                    record("request", EventValue::RequestedEnergy),
                    record("actual", EventValue::EnergyDelta),
                    record("overflow", EventValue::EnergyOverflowAmount),
                ],
            ));
            for (event, key) in [
                (BattleEvent::EnergyGained, "gain_event"),
                (BattleEvent::EnergySpent, "spent_event"),
                (BattleEvent::EnergyOverflow, "overflow_event"),
            ] {
                scene.mechanics.register_trigger(Trigger::new(
                    OWNER,
                    event,
                    vec![record(key, EventValue::ResourceAmount)],
                ));
            }
            let mut state = start(&scene);
            let tagged = ResourceOrigin::TaggedFixedEffect(3);
            for request in [0., -4., 10.] {
                state
                    .change_energy(OWNER, OWNER, "change".into(), request, tagged)
                    .unwrap();
                assert_eq!(value(&state, "request"), Some(request));
                assert_eq!(value(&state, "actual"), Some(0.));
                assert_eq!(
                    value(&state, "overflow"),
                    Some(if dedicated { 0. } else { request.max(0.) })
                );
                assert_eq!(state.units[OWNER].energy, 0.);
            }
            assert_eq!(value(&state, "gain_event"), None);
            assert_eq!(value(&state, "spent_event"), None);
            assert_eq!(value(&state, "overflow_event"), (!dedicated).then_some(10.));
            if let Some(balance) = state.units[OWNER].ultimate_resource {
                assert_eq!(balance.amount(&state.units[OWNER]), 2.);
            }
        }
    }

    #[test]
    fn nonfinite_requests_fail_before_writing_or_notifying() {
        let mut scene = duel();
        scene.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::EnergyChanged,
            vec![record("energy", EventValue::RequestedEnergy)],
        ));
        let mut state = start(&scene);
        let initial_points = state.skill_points();
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let action = "invalid".into();
            assert_eq!(
                state
                    .change_energy(OWNER, OWNER, action, invalid, FixedEffect)
                    .unwrap_err(),
                "nonfinite energy change"
            );
            assert_eq!(
                state
                    .change_points(OWNER, action, invalid, TargetSide::Friendly, FixedEffect)
                    .unwrap_err(),
                "skill point change must be an integer"
            );
            assert_eq!(state.units[OWNER].energy, 0.);
            assert_eq!(state.skill_points(), initial_points);
            assert_eq!(value(&state, "energy"), None);
        }
    }

    #[test]
    fn rejected_assists_preserve_balances_charges_and_markers() {
        let rule = AssistSkill {
            action: "assist".into(),
            charges: "charges".into(),
            self_use: "self".into(),
            partner_index: "partner".into(),
            flag_turns: "flag".into(),
            ..Default::default()
        };
        for (points, energy, locked) in [(0, 10., false), (1, 9., false), (1, 10., true)] {
            let mut scene = duel();
            scene.ally_skill_points.initial = points;
            scene.allies[0].initial_energy = energy;
            let mut action = scene.allies[0].actions[0].clone();
            action.id = rule.action.clone();
            action.kind = ActionKind::Skill;
            action.sp_cost = 1;
            action.energy_cost = 10.;
            scene.allies[0].actions.push(action.clone());
            scene.mechanics.assist_skills.insert(OWNER, rule.clone());
            scene.mechanics.dynamic_values.insert(
                OWNER,
                [(rule.self_use.clone(), 0.), (rule.charges.clone(), 1.)].into(),
            );
            let mut state = start(&scene);
            if locked {
                state
                    .set_timer(OWNER, &rule.charges, 100., 1., None)
                    .unwrap();
            }
            assert!(state
                .pay_assist(OWNER, OWNER, &action, &rule, CastMode::Normal)
                .is_err());
            assert_eq!(
                (state.skill_points()[0], state.units[OWNER].energy),
                (points, energy)
            );
            assert_eq!(value(&state, "charges"), Some(1.));
            assert_eq!(value(&state, "self"), Some(0.));
            assert_eq!(
                state.units[OWNER].dynamic_values.slot(&rule.partner_index),
                None
            );
        }
    }

    #[test]
    fn over_cap_points_keep_payment_effect_and_recovery_rules_separate() {
        let mut scene = duel();
        scene.ally_skill_points.initial = 8;
        scene.allies[0].actions[0].sp_cost = 1;
        let mut state = start(&scene);
        let action = &scene.allies[0].actions[0];
        assert_eq!(state.pay(OWNER, action, CastMode::Normal).unwrap(), 1);
        assert_eq!(state.skill_points()[0], 7);

        let reserve = ValueKey::from("reserve");
        let origin = "recover".into();
        let error = state
            .recover_skill_points(OWNER, origin, 1, &reserve, 3)
            .unwrap_err();
        assert_eq!(error, "skill points exceed maximum");
        assert_eq!(state.skill_points()[0], 7);
        state
            .change_points(OWNER, origin, 0., TargetSide::Friendly, FixedEffect)
            .unwrap();
        assert_eq!(state.skill_points()[0], 7);
        state
            .change_points(OWNER, origin, -1., TargetSide::Friendly, FixedEffect)
            .unwrap();
        assert_eq!(state.skill_points()[0], 5);
    }

    #[test]
    fn reserve_refill_stops_at_the_declared_floor_even_on_repeated_requests() {
        let mut scene = duel();
        let reserve = ValueKey::from("reserve");
        scene.ally_skill_points.initial = 0;
        scene
            .mechanics
            .dynamic_values
            .entry(OWNER)
            .or_default()
            .insert(reserve.clone(), 2.);
        scene
            .mechanics
            .resource_limits
            .entry(OWNER)
            .or_default()
            .insert(
                reserve.clone(),
                ResourceLimit {
                    minimum: 1.,
                    maximum: ResourceMaximum::Fixed(5.),
                    domain: ResourceDomain::Integer,
                },
            );
        let mut state = start(&scene);
        assert_eq!(state.field_debit(OWNER, &reserve, 1.).unwrap(), Some(1.));
        assert_eq!(state.field_debit(OWNER, &reserve, 2.).unwrap(), None);
        for _ in 0..2 {
            state
                .refill_skill_points(OWNER, "restore".into(), &reserve)
                .unwrap();
            assert_eq!(state.skill_points()[0], 1);
            assert_eq!(value(&state, "reserve"), Some(1.));
            assert_eq!(state.field_debit(OWNER, &reserve, 1.).unwrap(), None);
        }
    }

    #[test]
    fn payment_checks_the_requested_cost_before_subtraction() {
        let mut scene = duel();
        let stock = ValueKey::from("stock");
        let largest = 9_007_199_254_740_991.;
        scene
            .mechanics
            .dynamic_values
            .insert(OWNER, [(stock.clone(), largest)].into());
        scene
            .mechanics
            .resource_limits
            .entry(OWNER)
            .or_default()
            .insert(
                stock.clone(),
                ResourceLimit {
                    minimum: 0.,
                    maximum: ResourceMaximum::Fixed(largest),
                    domain: ResourceDomain::Integer,
                },
            );
        let state = start(&scene);
        for cost in [0.5, -1., f64::INFINITY, f64::NAN] {
            assert!(
                state.field_debit(OWNER, &stock, cost).is_err(),
                "cost={cost}"
            );
        }
        assert_eq!(
            state.field_debit(OWNER, &stock, 1.).unwrap(),
            Some(largest - 1.)
        );
        assert_eq!(value(&state, "stock"), Some(largest));
    }

    #[test]
    fn reserve_uses_the_original_overflow_after_a_nested_spend() {
        let mut scene = duel();
        let reserve = ValueKey::from("reserve");
        scene
            .mechanics
            .dynamic_values
            .insert(OWNER, [(reserve.clone(), 0.)].into());
        scene.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(
                OWNER,
                BattleEvent::SkillPointsGained,
                vec![
                    record("gain", EventValue::ResourceAmount),
                    Effect::SkillPoints {
                        amount: Expression::Constant { value: -2. },
                    },
                ],
            )
        });
        scene.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::SkillPointsRestored,
            vec![record("restored", EventValue::ResourceAmount)],
        ));
        scene.ally_skill_points.initial = scene.ally_skill_points.maximum - 1;
        let mut state = start(&scene);
        let cap = state.sp_max(0);
        state
            .recover_skill_points(OWNER, "recover".into(), 4, &reserve, 5)
            .unwrap();
        assert_eq!(state.skill_points()[0], cap - 2);
        assert_eq!(value(&state, "gain"), Some(1.));
        assert_eq!(value(&state, "restored"), Some(4.));
        assert_eq!(value(&state, "reserve"), Some(3.));
        state
            .refill_skill_points(OWNER, "refill".into(), &reserve)
            .unwrap();
        assert_eq!(state.skill_points()[0], cap);
        assert_eq!(value(&state, "restored"), Some(1.));
        assert_eq!(value(&state, "reserve"), Some(1.));
    }

    #[test]
    fn nested_spending_cannot_extend_the_initial_refill_count() {
        let mut scene = duel();
        let reserve = ValueKey::from("reserve");
        scene
            .mechanics
            .dynamic_values
            .insert(OWNER, [(reserve.clone(), 3.)].into());
        scene.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::SkillPointsGained,
            vec![Effect::SkillPoints {
                amount: Expression::Constant { value: -1. },
            }],
        ));
        scene.ally_skill_points.initial = scene.ally_skill_points.maximum - 1;
        let mut state = start(&scene);
        let cap = state.sp_max(0);
        state
            .refill_skill_points(OWNER, "refill".into(), &reserve)
            .unwrap();
        assert_eq!(state.skill_points()[0], cap - 1);
        assert_eq!(value(&state, "reserve"), Some(2.));
    }

    #[test]
    fn tiny_healing_is_credited_even_when_the_balance_rounds_back() {
        let mut scene = duel();
        scene.mechanics.register_trigger(Trigger::new(
            OWNER,
            BattleEvent::Heal,
            vec![
                record("raw", EventValue::Healing),
                record("actual", EventValue::EffectiveHealing),
                record("excess", EventValue::Overhealing),
            ],
        ));
        scene.allies[0].initial_hp = LARGE;
        scene.allies[0].stats.max_hp = LARGE + 4.;
        let mut state = start(&scene);
        state
            .apply_effects(
                OWNER,
                "heal".into(),
                &[Effect::Heal {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 1.,
                    target: Target::SelfUnit,
                }],
            )
            .unwrap();
        assert_eq!(state.units[OWNER].hp, LARGE);
        assert_eq!(value(&state, "raw"), Some(1.));
        assert_eq!(value(&state, "actual"), Some(1.));
        assert_eq!(value(&state, "excess"), Some(0.));
    }
}
