//! Synthetic checks for the recurring starskiff and its damage pool.
use crate::common;

use battle_core::{
    decision::DecisionPoint,
    elements::{Element, ElementProfile},
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use common::{action, close, damage, scenario, state, unit};

const STARSKIFF: &str = "62606";
const MEMBER: UnitId = UnitId(0);
const SPENT: UnitId = UnitId(1);
const FRAGILE: UnitId = UnitId(2);
const WARD: UnitId = UnitId(3);
const ARMORED: UnitId = UnitId(4);

fn with_starskiff(allies: Vec<Unit>, enemies: Vec<Unit>) -> Scenario {
    let mut input = scenario(allies, vec![enemies]);
    let profile = ElementProfile {
        damage_bonus: [(Element::Fire, 0.0)].into(),
        resistance: [(Element::Fire, 0.0)].into(),
    };
    input.mechanics.starskiff = Some(Starskiff {
        id: STARSKIFF.into(),
        stats: Stats {
            speed: 100.,
            ..input.allies[0].stats.clone()
        },
        element_profile: profile.clone(),
        members: vec![MEMBER],
        fire_base_damage: 100.0,
        trait_level: 2,
        true_damage_ratio: 0.25,
    });
    for unit in input.allies.iter().chain(&input.waves[0]) {
        input
            .mechanics
            .element_profiles
            .insert(unit.id, profile.clone());
    }
    input
}

fn once(owner: UnitId, event: BattleEvent, subject: Option<UnitId>, effect: Effect) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(EventId::Unit),
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![effect],
    }
}

fn two_activations() -> Scenario {
    let mut spent = unit(SPENT, 1.0);
    spent.initial_hp = 5.0;
    let mut fragile = unit(FRAGILE, 1.0);
    fragile.initial_hp = 150.0;
    let mut armored = unit(ARMORED, 1.0);
    armored.stats.defense = 210.0;
    let mut input = with_starskiff(
        vec![unit(MEMBER, 125.0)],
        vec![spent, fragile, unit(WARD, 1.0), armored],
    );
    input.max_av = 205.0;
    input
        .mechanics
        .element_profiles
        .get_mut(&ARMORED)
        .unwrap()
        .resistance
        .insert(Element::Fire, 0.20);
    input.mechanics.triggers.extend([
        once(
            WARD,
            BattleEvent::BattleStart,
            None,
            Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.0,
                flat: 230.0,
                max_total: 230.0,
                duration_turns: 1,
                target: Target::SelfUnit,
            },
        ),
        once(
            MEMBER,
            BattleEvent::TurnStart,
            Some(MEMBER),
            damage(100.0, Target::AllEnemies),
        ),
    ]);
    input
}

#[test]
fn an_independent_hit_triggers_the_receiver_without_a_counter_target() {
    let mut enemy = unit(UnitId(1), 1.0);
    enemy.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("counter", vec![damage(50.0, Target::AbilityTarget)])
    });
    let mut input = with_starskiff(vec![unit(MEMBER, 1.0)], vec![enemy]);
    input.max_av = 101.0;
    input.mechanics.triggers.push(once(
        UnitId(1),
        BattleEvent::AfterBeingAttacked,
        Some(UnitId(1)),
        Effect::RequestCounter {
            action: "counter".into(),
        },
    ));
    input.mechanics.triggers.push(once(
        UnitId(1),
        BattleEvent::AfterBeingAttacked,
        Some(UnitId(1)),
        Effect::Energy {
            amount: 10.0,
            target: Target::SelfUnit,
        },
    ));
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.actions, 1);
    close(state(&result, UnitId(1)).energy, 10.0);
    close(state(&result, MEMBER).hp, 1000.0);
}

#[test]
fn the_starskiff_uses_its_own_axis_without_a_policy_action_or_hp_pool() {
    let input = two_activations();
    let mut session = BattleSession::new(&input, 42).unwrap();
    let mut saw_opening_axis = false;
    let mut manual_turns = Vec::new();
    while let BattleStep::Decision(decision) = session.advance().unwrap() {
        let observation = &decision.observation;
        assert!(observation
            .units
            .iter()
            .map(|unit| unit.id)
            .eq([MEMBER, SPENT, FRAGILE, WARD, ARMORED]));
        if observation.now == 0.0 {
            let position = observation
                .axis
                .iter()
                .find(|unit| unit.id == EventId::Axis(STARSKIFF.into()))
                .unwrap();
            close(position.remaining_distance, 10_000.0);
            close(position.waiting_av, 100.0);
            saw_opening_axis = true;
        }
        if decision.point != DecisionPoint::Insert {
            assert_eq!(decision.point, DecisionPoint::NormalTurn);
            assert_eq!(decision.legal.len(), 1);
            assert_eq!(observation.units[decision.legal[0].actor].id, MEMBER);
            manual_turns.push(observation.now);
        } else {
            assert!(decision.legal.is_empty());
        }
        let (id, choice) = (decision.id, decision.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
    assert!(saw_opening_axis);
    assert_eq!(manual_turns.len(), 2);
    close(manual_turns[0], 80.0);
    close(manual_turns[1], 160.0);

    let result = session.into_result().unwrap();
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    assert_eq!(result.actions, 4);
    assert!(result
        .units
        .iter()
        .map(|unit| unit.id)
        .eq([MEMBER, SPENT, FRAGILE, WARD, ARMORED]));
    assert!(!state(&result, SPENT).alive);
    assert!(!state(&result, FRAGILE).alive);
    close(state(&result, WARD).shield, 0.0);
    close(state(&result, WARD).hp, 886.25);
    close(state(&result, ARMORED).hp, 826.25);
}

#[test]
fn the_starskiff_is_neither_a_target_nor_a_surviving_ally() {
    let mut enemy = unit(UnitId(1), 200.0);
    enemy.actions = vec![action("sweep", vec![damage(1000.0, Target::AllEnemies)])];
    let input = with_starskiff(vec![unit(MEMBER, 1.0)], vec![enemy]);
    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.outcome, Outcome::Defeat);
    assert_eq!(result.termination, Termination::AlliesDefeated);
    assert_eq!(result.actions, 1);
    assert_eq!(result.units.len(), 2);
    close(result.elapsed_av, 50.0);
    close(state(&result, UnitId(1)).hp, 1000.0);
    #[cfg(feature = "diagnostics")]
    {
        let report = battle_core::diagnostics::simulate(&input, 42, true).unwrap();
        let hits: Vec<_> = report
            .events
            .iter()
            .filter(|event| event.kind == "damage")
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].target, Some(MEMBER.into()));
    }
}

#[test]
#[cfg(feature = "diagnostics")]
fn fire_precedes_true_damage_and_the_pool_resets_each_action() {
    use battle_core::diagnostics::simulate;

    let mut input = two_activations();
    input.mechanics.triggers.push(Trigger {
        owner: MEMBER.into(),
        event: BattleEvent::AfterAttack,
        subject: Some(EventId::Axis(STARSKIFF.into())),
        action: Some("starskiff_attack".into()),
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            amount: 7.0,
            target: Target::SelfUnit,
        }],
    });
    let report = simulate(&input, 42, true).unwrap();
    let star_events = |kind| {
        report.events.iter().filter(move |event| {
            event.actor == EventId::Axis(STARSKIFF.into()) && event.kind == kind
        })
    };
    let turns: Vec<_> = star_events("starskiff_turn").collect();
    let snapshots: Vec<_> = star_events("starskiff_damage_snapshot").collect();
    let resets: Vec<_> = star_events("starskiff_damage_reset").collect();
    assert_eq!(turns.len(), 2);
    assert_eq!(snapshots.len(), 2);
    assert_eq!(resets.len(), 2);
    close(turns[0].av, 100.0);
    close(turns[1].av, 200.0);
    // The member resolved three 100-point hits and a 50-point hit. One hit
    // overkilled and the ward's shield absorbed another in full.
    close(snapshots[0].amount.unwrap(), 350.0);
    close(snapshots[1].amount.unwrap(), 0.0);
    for reset in &resets {
        close(reset.amount.unwrap(), 0.0);
    }

    let hits: Vec<_> = star_events("damage").collect();
    let expected = [
        (FRAGILE, AttackType::Insert, 100.0),
        (WARD, AttackType::Insert, 100.0),
        (ARMORED, AttackType::Insert, 40.0),
        (WARD, AttackType::TrueDamage, 43.75),
        (ARMORED, AttackType::TrueDamage, 43.75),
        (WARD, AttackType::Insert, 100.0),
        (ARMORED, AttackType::Insert, 40.0),
    ];
    assert_eq!(hits.len(), expected.len());
    for (hit, (target, attack_type, amount)) in hits.iter().zip(expected) {
        assert_eq!(hit.action.as_deref(), Some("starskiff_attack"));
        assert_eq!(hit.target, Some(target.into()));
        assert_eq!(hit.attack_type, Some(attack_type));
        close(hit.amount.unwrap(), amount);
    }
    for (wave, hits) in [&hits[..5], &hits[5..]].into_iter().enumerate() {
        assert!(snapshots[wave].index < hits[0].index);
        assert!(hits.last().unwrap().index < resets[wave].index);
    }
    let finishes: Vec<_> = report
        .events
        .iter()
        .filter(|event| {
            event.kind == "trigger" && event.target == Some(EventId::Axis(STARSKIFF.into()))
        })
        .collect();
    assert_eq!(finishes.len(), 2);
    for ((finish, hit), reset) in finishes.iter().zip([hits[4], hits[6]]).zip(&resets) {
        assert!(hit.index < finish.index && finish.index < reset.index);
    }
    close(state(&report, MEMBER).energy, 14.0);

    let mut lethal = input;
    lethal.waves[0][3].initial_hp = 125.0;
    let result = simulate(&lethal, 42, true).unwrap();
    assert!(!state(&result, ARMORED).alive);
    assert!(result.events.iter().any(|event| event.kind == "death"
        && event.target == Some(ARMORED.into())
        && event.av == 100.0));
}

#[test]
#[cfg(feature = "diagnostics")]
fn fleet_burn_and_summon_count_but_an_outsider_cannot_fund_true_damage() {
    use battle_core::{
        diagnostics::simulate,
        expression::Expression,
        modifiers::{Lifetime, ModifierDefinition, StackMode, TickUnit},
    };

    let member = unit(MEMBER, 1.0);
    let mut outsider = unit(UnitId(1), 110.0);
    outsider.actions = vec![action(
        "outsider_attack",
        vec![damage(40.0, Target::EnemyLowestHp)],
    )];
    let mut input = with_starskiff(vec![member, outsider], vec![unit(UnitId(2), 160.0)]);
    input.max_av = 110.0;
    let mut summon_attack = action("summon_attack", vec![damage(30.0, Target::EnemyLowestHp)]);
    summon_attack.kind = ActionKind::FollowUp;
    input.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: MEMBER,
        speed: 125.0,
        action: summon_attack,
    });
    input.mechanics.modifier_definitions.insert(
        "burn".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            properties: vec![battle_core::modifiers::PropertyChange {
                property: battle_core::modifiers::Property::Dot(
                    battle_core::elements::Element::Fire,
                ),
                value: Expression::Constant { value: 7.0 },
            }],
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 1,
            }),
        },
    );
    input.mechanics.triggers.push(once(
        MEMBER,
        BattleEvent::BattleStart,
        None,
        Effect::AddModifier {
            id: "burn".into(),
            stacks: Expression::Constant { value: 1.0 },
            target: Target::AllEnemies,
        },
    ));

    for (level, expected_hp) in [(2, 735.0), (1, 760.0)] {
        input.mechanics.starskiff.as_mut().unwrap().trait_level = level;
        let result = simulate(&input, 42, true).unwrap();
        close(state(&result, UnitId(2)).hp, expected_hp);
        let hits: Vec<_> = result
            .events
            .iter()
            .filter(|event| event.kind == "damage")
            .collect();
        assert_eq!(hits.len(), if level == 2 { 5 } else { 4 });
        assert_eq!(hits[0].actor, EventId::Unit(MEMBER));
        assert_eq!(hits[0].attack_type, Some(AttackType::Dot));
        close(hits[0].amount.unwrap(), 70.0);
        assert_eq!(hits[1].actor, EventId::Unit(MEMBER));
        assert_eq!(hits[1].action.as_deref(), Some("summon_attack"));
        close(hits[1].amount.unwrap(), 30.0);
        assert_eq!(hits[2].actor, EventId::Unit(UnitId(1)));
        close(hits[2].amount.unwrap(), 40.0);
        assert_eq!(hits[3].attack_type, Some(AttackType::Insert));
        if level == 2 {
            assert_eq!(hits[4].attack_type, Some(AttackType::TrueDamage));
            close(hits[4].amount.unwrap(), 25.0);
        }
        let credits: Vec<_> = result
            .events
            .iter()
            .filter(|event| event.kind == "starskiff_damage_accumulated")
            .collect();
        assert_eq!(credits.len(), 2);
        assert_eq!(credits[0].actor, EventId::Unit(MEMBER));
        assert_eq!(credits[1].actor, EventId::Unit(MEMBER));
        close(credits[0].amount.unwrap(), 70.0);
        close(credits[1].amount.unwrap(), 100.0);
    }
}

#[test]
fn invalid_starskiff_values_are_rejected_before_the_first_decision() {
    let input = two_activations();
    type InvalidCase = (fn(&mut Starskiff), &'static str);
    let invalid_cases: [InvalidCase; 4] = [
        (|star| star.stats.speed = 0.0, "speed"),
        (|star| star.fire_base_damage = -1.0, "fire_base_damage"),
        (
            |star| star.true_damage_ratio = f64::NAN,
            "true_damage_ratio",
        ),
        (|star| star.members.push(MEMBER), "fleet ally"),
    ];
    for (mutate, field) in invalid_cases {
        let mut bad = input.clone();
        mutate(bad.mechanics.starskiff.as_mut().unwrap());
        let Err(error) = BattleSession::new(&bad, 42) else {
            panic!("expected an error for {field}");
        };
        assert!(
            error.contains(field),
            "unexpected error for {field}: {error}"
        );
    }
}

#[test]
fn a_later_wave_action_keeps_its_public_index_after_both_hidden_events() {
    let mut input = with_starskiff(vec![unit(MEMBER, 1.0)], vec![unit(UnitId(1), 1.0)]);
    input.max_av = 65.0;
    let mut late = unit(UnitId(2), 200.0);
    late.actions = vec![action("strike", vec![damage(137.0, Target::AllEnemies)])];
    input.waves.push(vec![late]);
    let mut opening = action("opening", vec![damage(1000.0, Target::AllEnemies)]);
    opening.kind = ActionKind::FollowUp;
    input.mechanics.opening_battle_event = Some(OpeningBattleEvent {
        id: "62603".into(),
        stats: input.allies[0].stats.clone(),
        action: opening,
    });

    let mut session = BattleSession::new(&input, 42).unwrap();
    let mut normal_turns = 0;
    while let BattleStep::Decision(decision) = session.advance().unwrap() {
        if decision.point == DecisionPoint::NormalTurn {
            normal_turns += 1;
            let legal = &decision.legal[0];
            assert_eq!(decision.observation.units[legal.actor].id, UnitId(2));
        }
        let (id, choice) = (decision.id, decision.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
    let result = session.into_result().unwrap();
    assert_eq!(normal_turns, 1);
    assert_eq!(result.actions, 2);
    assert_eq!(result.termination, Termination::AvBudgetExhausted);
    close(state(&result, MEMBER).hp, 863.0);
}

#[test]
fn only_the_source_membership_controls_whether_a_resolved_hit_counts() {
    let mut input = with_starskiff(vec![unit(MEMBER, 1.0)], vec![unit(UnitId(1), 1.0)]);
    input.max_av = 101.0;
    input.mechanics.triggers.push(once(
        MEMBER,
        BattleEvent::BattleStart,
        None,
        damage(100.0, Target::SelfUnit),
    ));

    let result = simulate(&input, 42).unwrap();
    assert_eq!(result.actions, 1);
    close(state(&result, MEMBER).hp, 900.0);
    close(state(&result, UnitId(1)).hp, 875.0);
}

#[test]
fn timer_death_revival_and_fleet_each_observe_the_same_hit_once() {
    let mut s = with_starskiff(vec![unit(MEMBER, 1.)], vec![unit(UnitId(1), 1.)]);
    s.max_av = 110.;
    s.allies[0].initial_hp = 10.;
    s.mechanics.currency_wars_revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 5.,
    });
    s.mechanics.register_trigger(once(
        MEMBER,
        BattleEvent::BattleStart,
        None,
        Effect::SetTimer {
            key: "ping".into(),
            speed: 100.,
            remaining_av: battle_core::expression::Expression::Constant { value: 10. },
        },
    ));
    s.mechanics.register_trigger(Trigger::on_timer(
        MEMBER,
        "ping",
        vec![damage(100., Target::SelfUnit)],
    ));
    s.mechanics.register_trigger(once(
        MEMBER,
        BattleEvent::Revive,
        Some(MEMBER),
        Effect::Energy {
            target: Target::SelfUnit,
            amount: 7.,
        },
    ));
    let result = simulate(&s, 42).unwrap();
    // 星槎记录扣血前的 100，复活在死亡结算后扣除 5 AV。计时条不消耗动作。
    assert_eq!(result.actions, 1);
    close(result.penalty_av, 5.);
    close(result.elapsed_av, 105.);
    close(state(&result, MEMBER).hp, 500.);
    close(state(&result, MEMBER).energy, 7.);
    close(state(&result, UnitId(1)).hp, 875.);
}

#[test]
fn the_starskiff_and_a_unit_share_the_fractional_deadline_tie_policy() {
    let mut input = with_starskiff(vec![unit(MEMBER, 139.0)], vec![unit(UnitId(1), 1.0)]);
    input.mechanics.starskiff.as_mut().unwrap().stats.speed = 139.0;
    input.max_av = 10_000.0 / 139.0;
    for (unit_before_cycle, expected_actions, expected_hp) in [(true, 2, 900.0), (false, 0, 1000.0)]
    {
        input.mechanics.unit_before_cycle = unit_before_cycle;
        let result = simulate(&input, 42).unwrap();
        assert_eq!(result.actions, expected_actions);
        assert_eq!(result.termination, Termination::AvBudgetExhausted);
        close(result.elapsed_av, input.max_av);
        close(state(&result, UnitId(1)).hp, expected_hp);
    }
}

#[test]
fn fleet_counts_modified_member_damage_once_and_excludes_opening_hp_loss() {
    let mut member = unit(MEMBER, 125.0);
    member.actions = vec![action("attack", vec![damage(100.0, Target::AllEnemies)])];
    let mut input = with_starskiff(vec![member], vec![unit(UnitId(1), 1.0)]);
    input.max_av = 110.0;
    input.mechanics.opening_enemy_hp_loss_percent = 12;
    input.mechanics.ally_damage_percent = vec![DamagePercent {
        dealt: 200,
        taken: 100,
    }];
    let result = simulate(&input, 42).unwrap();
    // 开幕雷击扣 120，成员打 200，星槎打 100 火伤与 50 真伤。
    close(state(&result, UnitId(1)).hp, 530.0);
    input.mechanics.currency_wars.push(CurrencyWarsPanel {
        lucky_hit_rate: 1.0,
        ..Default::default()
    });
    let ineligible = simulate(&input, 42).unwrap();
    close(state(&ineligible, UnitId(1)).hp, 530.0);
    if let Effect::Damage { can_crit, .. } = &mut input.allies[0].actions[0].effects[0] {
        *can_crit = true;
    }
    let lucky = simulate(&input, 42).unwrap();
    // 成员幸运一击造成 400，星槎记录 400 并造成 100 火伤和 100 真伤。
    close(state(&lucky, UnitId(1)).hp, 280.0);
}
