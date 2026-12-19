//! 资源事件按实际支付或恢复的数量触发。
use super::{hook, record, reward};
use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession},
    expression::Expression as E,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::*,
};

fn num(value: f64) -> E {
    E::Constant { value }
}
fn points(value: f64) -> Effect {
    Effect::SkillPoints { amount: num(value) }
}
fn scene(effects: Vec<Effect>) -> Scenario {
    let mut hero = unit("hero", 100.0);
    hero.actions = vec![action("basic", effects)];
    let mut s = scenario(
        vec![hero, unit("helper", 1.0)],
        vec![vec![unit("foe", 2.0)]],
    );
    s.max_actions = 1;
    s
}

#[test]
fn invalid_energy_is_rejected_before_the_first_action_even_for_later_waves() {
    for invalid in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut s = scene(vec![]);
        s.waves.push(vec![unit("later", 1.0)]);
        s.waves[1][0].actions[0].energy_cost = invalid;
        let error = BattleSession::new(&s, 42).err().unwrap();
        assert!(error.contains("energy_cost") && error.contains("later"));

        s.waves[1][0].actions[0].energy_cost = 0.0;
        s.waves[1][0].actions[0].energy_gain = invalid;
        assert!(BattleSession::new(&s, 42)
            .err()
            .unwrap()
            .contains("energy_gain"));

        let mut s = scene(vec![]);
        s.allies[0].initial_energy = invalid;
        assert!(BattleSession::new(&s, 42).is_err());
        s.allies[0].initial_energy = 0.0;
        s.allies[0].max_energy = invalid;
        assert!(BattleSession::new(&s, 42).is_err());
    }
}

#[test]
fn fixed_energy_can_still_be_spent_from_a_fractional_cap() {
    let mut s = scene(vec![
        reward(-0.5),
        Effect::DynamicEnergy {
            amount: num(-0.5),
            target: Target::SelfUnit,
        },
    ]);
    s.allies[0].max_energy = 1.5;
    s.allies[0].initial_energy = 2.0;
    assert!(BattleSession::new(&s, 42).is_err());
    s.allies[0].initial_energy = 1.5;
    s.allies[1].max_energy = 0.0;
    close(state(&simulate(&s, 42).unwrap(), "hero").energy, 0.5);
}

#[test]
fn regular_energy_effect_requires_a_nonnegative_evaluated_amount() {
    let s = scene(vec![Effect::RegenerateEnergy {
        amount: num(-0.5),
        target: Target::SelfUnit,
    }]);
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("negative regular energy gain"));
}

#[test]
fn fixed_energy_skips_regeneration_bonus_and_regular_energy_uses_recipient_rate() {
    let mut s = scene(vec![reward(10.0)]);
    s.allies[0].actions[0].energy_gain = 20.0;
    s.mechanics.modifier_definitions.insert(
        "rate".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 1,
            lifetime: None,
            burn_ratio: None,
            properties: vec![PropertyChange {
                property: Property::Bonus(Attribute::EnergyRegenRate),
                value: num(0.5),
            }],
        },
    );
    s.mechanics.triggers = vec![
        hook(
            "hero",
            BattleEvent::BattleStart,
            vec![Effect::AddModifier {
                id: "rate".into(),
                stacks: num(1.0),
                target: Target::SelfUnit,
            }],
        ),
        hook(
            "helper",
            BattleEvent::BattleStart,
            vec![Effect::RegenerateEnergy {
                amount: num(10.0),
                target: Target::AllAllies,
            }],
        ),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "hero").energy, 55.0);
    close(state(&r, "helper").energy, 10.0);
}

#[test]
fn caps_report_only_actual_amounts_and_do_not_spend_opposing_points() {
    let mut s = scene(vec![
        points(-9.0),
        points(-1.0),
        points(12.0),
        points(1.0),
        reward(50.0),
        reward(10.0),
    ]);
    s.ally_skill_points.initial = 3;
    s.enemy_skill_points.initial = 2;
    s.allies[0].initial_energy = 93.0;
    s.mechanics.triggers = vec![
        hook(
            "helper",
            BattleEvent::SkillPointsSpent,
            vec![record("paid", EventValue::ResourceAmount), reward(1.0)],
        ),
        hook(
            "helper",
            BattleEvent::SkillPointsGained,
            vec![record("gained", EventValue::ResourceAmount), reward(1.0)],
        ),
        Trigger {
            subject: Some("hero".into()),
            ..hook(
                "helper",
                BattleEvent::EnergyGained,
                vec![record("energy", EventValue::ResourceAmount), reward(1.0)],
            )
        },
    ];
    let r = simulate(&s, 42).unwrap();
    let helper = state(&r, "helper");
    close(helper.energy, 3.0);
    close(helper.dynamic_values["paid"], 3.0);
    close(helper.dynamic_values["gained"], 5.0);
    close(helper.dynamic_values["energy"], 7.0);
    assert_eq!((r.ally_skill_points, r.enemy_skill_points), (5, 2));
}

#[test]
fn ordinary_and_prepaid_actions_each_report_payment_once() {
    for inserted in [false, true] {
        let mut s = scene(vec![reward(0.0)]);
        s.ally_skill_points.initial = 3;
        s.allies[0].initial_energy = 30.0;
        let paid = Action {
            kind: if inserted {
                ActionKind::Ultimate
            } else {
                ActionKind::Basic
            },
            sp_cost: 2,
            sp_gain: 1,
            energy_cost: 30.0,
            ..action("paid", vec![reward(0.0)])
        };
        if inserted {
            s.allies[0].actions.push(paid);
            s.mechanics.triggers.push(hook(
                "hero",
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::Ultimate,
                    action: Some("paid".into()),
                    target: Target::SelfUnit,
                }],
            ));
        } else {
            s.allies[0].actions = vec![paid];
        }
        for (event, key) in [
            (BattleEvent::SkillPointsSpent, "sp"),
            (BattleEvent::EnergySpent, "energy"),
            (BattleEvent::SkillPointsGained, "gain"),
        ] {
            s.mechanics.triggers.push(hook(
                "helper",
                event,
                vec![record(key, EventValue::ResourceAmount), reward(1.0)],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        let u = state(&r, "helper");
        close(u.energy, 3.0);
        close(u.dynamic_values["sp"], 2.0);
        close(u.dynamic_values["energy"], 30.0);
        close(u.dynamic_values["gain"], 1.0);
        assert_eq!(r.ally_skill_points, 2);
        close(r.elapsed_av, if inserted { 0.0 } else { 100.0 });
    }
}

#[test]
fn elapsed_recharge_ignores_revival_penalty_and_boundary_rechecks() {
    let mut s = scene(vec![damage(1500.0, Target::AllEnemies)]);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.0,
        av_penalty: 25.0,
    });
    s.allies[0].max_energy = 1000.0;
    s.max_actions = 2;
    s.mechanics.triggers.push(hook(
        "hero",
        BattleEvent::TimeAdvanced,
        vec![Effect::DynamicEnergy {
            amount: E::Multiply {
                left: Box::new(E::Event {
                    field: EventValue::ElapsedAv,
                }),
                right: Box::new(num(2.0)),
            },
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 200.0);
    close(r.penalty_av, 25.0);
    close(state(&r, "hero").energy, 400.0);
}

#[test]
fn fractional_skill_points_are_invalid() {
    assert!(simulate(&scene(vec![points(0.5)]), 42)
        .unwrap_err()
        .contains("integer"));
}
