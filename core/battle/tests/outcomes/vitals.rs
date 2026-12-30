//! 用合成角色核对治疗和护盾的逐笔回执、整批统计与事件重入。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("skill", effects)];
    let mut s = scenario(
        vec![hero, unit(UnitId(1), 2.)],
        vec![vec![unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    s
}

fn capture(effect: Effect) -> Effect {
    let read = |key: &str, field: OutcomeField, target| Effect::SetDynamicValue {
        key: key.into(),
        value: field.read(),
        target,
    };
    Effect::WithResult {
        effect: Box::new(effect),
        on_each: vec![
            read("requested", OutcomeField::Requested, Target::ContextTarget),
            read("actual", OutcomeField::Actual, Target::ContextTarget),
            read("overflow", OutcomeField::Overflow, Target::ContextTarget),
        ],
        on_complete: vec![
            read("count", OutcomeField::Count, Target::SelfUnit),
            read("success", OutcomeField::SuccessCount, Target::SelfUnit),
            read("total", OutcomeField::TotalActual, Target::SelfUnit),
            read(
                "blocked",
                OutcomeField::StatusCount {
                    status: EffectStatus::Blocked,
                },
                Target::SelfUnit,
            ),
        ],
    }
}

fn heal(flat: f64, target: Target) -> Effect {
    Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.,
        flat,
        target,
    }
}

fn shield(flat: f64, target: Target) -> Effect {
    Effect::Shield {
        scale: Scale::Attack,
        ratio: 0.,
        flat,
        max_total: 100.,
        duration_turns: 2,
        target,
    }
}

fn once(event: BattleEvent, effect: Effect) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        event,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![effect],
        expires_on: None,
        duration: 0,
    }
}

#[test]
fn full_health_and_partial_recovery_both_succeed() {
    let mut s = scene(vec![capture(heal(80., Target::AllAllies))]);
    s.allies[1].initial_hp = 975.;
    s.allies[1].stats.incoming_healing_bonus = 0.5;
    let result = simulate(&s, 42).unwrap();
    let hero = &state(&result, UnitId(0)).dynamic_values;
    let ally = &state(&result, UnitId(1)).dynamic_values;
    close(hero[&"success".into()], 2.);
    close(hero[&"total".into()], 25.);
    close(hero[&"actual".into()], 0.);
    close(hero[&"overflow".into()], 80.);
    close(ally[&"requested".into()], 120.);
    close(ally[&"actual".into()], 25.);
    close(ally[&"overflow".into()], 95.);
}

#[test]
fn callbacks_do_not_contribute_to_the_original_grant_or_heal() {
    for (effect, event, extra) in [
        (
            Effect::DynamicHeal {
                amount: Expression::Constant { value: 20. },
                target: Target::SelfUnit,
            },
            BattleEvent::Heal,
            heal(30., Target::SelfUnit),
        ),
        (
            Effect::HealBy {
                healer: Target::SelfUnit,
                amount: Expression::Constant { value: 20. },
                target: Target::SelfUnit,
            },
            BattleEvent::Heal,
            heal(30., Target::SelfUnit),
        ),
        (
            shield(20., Target::SelfUnit),
            BattleEvent::ShieldGained,
            shield(30., Target::SelfUnit),
        ),
    ] {
        let mut s = scene(vec![capture(effect)]);
        s.allies[0].initial_hp = 900.;
        s.mechanics.triggers.push(once(event, extra));
        let result = simulate(&s, 42).unwrap();
        let hero = state(&result, UnitId(0));
        close(hero.hp + hero.shield, 950.);
        close(hero.dynamic_values[&"count".into()], 1.);
        close(hero.dynamic_values[&"actual".into()], 20.);
        close(hero.dynamic_values[&"total".into()], 20.);
    }
}

#[test]
fn converted_support_records_the_block_without_counting_payment() {
    for effect in [heal(80., Target::AllAllies), shield(80., Target::AllAllies)] {
        let mut s = scene(vec![capture(effect)]);
        s.mechanics.support_costs.insert(
            UnitId(1),
            SupportCost {
                hp_steps: None,
                ratio: 0.5,
                max_hp_fraction: 0.25,
            },
        );
        let result = simulate(&s, 42).unwrap();
        let hero = &state(&result, UnitId(0)).dynamic_values;
        let ally = state(&result, UnitId(1));
        close(hero[&"count".into()], 2.);
        close(hero[&"success".into()], 1.);
        close(hero[&"blocked".into()], 1.);
        close(ally.hp, 960.);
        close(ally.shield, 0.);
        close(ally.dynamic_values[&"requested".into()], 80.);
        close(ally.dynamic_values[&"actual".into()], 0.);
    }
}

#[test]
fn replacing_a_layer_only_counts_the_gain_and_excess_over_the_cap() {
    let layer = |value| Effect::LayeredShield {
        key: 1,
        mode: ShieldMode::Replace,
        amount: Expression::Constant { value },
        max_total: Expression::Constant { value: 100. },
        duration_turns: 2,
        target: Target::SelfUnit,
    };
    for (value, after, gain, excess) in [(40., 40., 0., 0.), (110., 100., 20., 10.)] {
        let s = scene(vec![layer(80.), capture(layer(value))]);
        let result = simulate(&s, 42).unwrap();
        let hero = state(&result, UnitId(0));
        close(hero.shield, after);
        close(hero.dynamic_values[&"success".into()], 1.);
        close(hero.dynamic_values[&"actual".into()], gain);
        close(hero.dynamic_values[&"overflow".into()], excess);
    }
}

#[test]
fn team_shield_records_one_grant_for_the_provider() {
    let team = |value| Effect::TeamShield {
        key: 1,
        amount: Expression::Constant { value },
    };
    let s = scene(vec![team(30.), capture(team(50.))]);
    let result = simulate(&s, 42).unwrap();
    let hero = state(&result, UnitId(0));
    close(hero.dynamic_values[&"count".into()], 1.);
    close(hero.dynamic_values[&"actual".into()], 20.);
    close(state(&result, UnitId(1)).shield, 50.);
}
