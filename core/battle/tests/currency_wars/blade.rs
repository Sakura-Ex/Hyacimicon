//! 前台刃的低血、追击和充能时序。
use crate::common::*;
use battle_core::expression::Expression;
use battle_core::{
    elements::{Element, ElementProfile},
    engine::simulate,
    model::*,
};

fn encounter(initial_basis: bool) -> Scenario {
    let mut s = with_hp(vec![cost(1.0)], 1, 25299.0);
    s.add_permanent_wound().unwrap();
    // 合成首个动作共耗血五次，靠刃自身恢复把创伤叠满。
    s.mechanics.triggers.push(Trigger {
        owner: "blade".into(),
        subject: Some("blade".into()),
        action: Some("pay".into()),
        event: BattleEvent::ActionStart,
        effects: vec![cost(1.0); 4],
        uses: 1,
        expires_on: None,
        duration: 0,
    });
    let drain = s.register_life_drain().unwrap();
    let foe = &mut s.waves[0][0];
    foe.stats.max_hp = 1e8;
    foe.initial_hp = 1e8;
    foe.stats.speed = 80.0;
    foe.actions = vec![action("202303005", vec![drain])];
    if initial_basis {
        // 对照组只替换追击耗血基数。
        for action in &mut s.allies[0].actions {
            if action.kind != ActionKind::FollowUp {
                continue;
            }
            for effect in &mut action.effects {
                if let Effect::ConsumeHp { cost: basis, .. } = effect {
                    *basis = HpCost::Amount {
                        value: Expression::Multiply {
                            left: Box::new(Expression::InitialMaxHp),
                            right: Box::new(Expression::Constant { value: 0.1 }),
                        },
                    };
                }
            }
        }
    }
    s
}

#[test]
fn current_max_cost_stops_after_one_extra_but_initial_cost_chains_twice() {
    for (initial, steps) in [
        (
            false,
            [
                (4, 2529.9, 5),
                (5, 2529.9, 6),
                (6, 1517.94, 6),
                (7, 1517.94, 6),
            ],
        ),
        (
            true,
            [
                (4, 2529.9, 5),
                (5, 2529.9, 6),
                (6, 2529.9, 7),
                (7, 2529.9, 8),
            ],
        ),
    ] {
        let mut s = encounter(initial);
        for (limit, hp, stacks) in steps {
            s.max_actions = limit;
            let r = simulate(&s, 42).unwrap();
            let b = state(&r, "blade");
            let damage = b
                .modifiers
                .iter()
                .find(|m| m.id == "cw/blade/blade/damage")
                .unwrap();
            println!(
                "initial={initial} actions={limit} hp={} maximum={} cap={} stacks={} extra={} av={}",
                b.hp, b.max_hp, b.recoverable_hp_cap, damage.stacks,
                b.dynamic_values["blade.extra_remaining"], r.elapsed_av
            );
            close(b.max_hp, 10119.6);
            close(b.recoverable_hp_cap, 2529.9);
            close(b.hp, hp);
            assert_eq!(damage.stacks, stacks);
            if limit == 7 {
                close(
                    b.dynamic_values["blade.extra_remaining"],
                    if initial { 0.0 } else { 1.0 },
                );
                close(r.elapsed_av, if initial { 200.0 } else { 250.0 });
            }
        }
        if initial {
            s.max_actions = 8;
            let next = simulate(&s, 42).unwrap();
            close(next.elapsed_av, 250.0);
            close(state(&next, "blade").hp, 2529.9);
        }
    }
}

#[test]
fn initial_basis_keeps_chaining_with_a_relaxed_limit() {
    let mut s = encounter(true);
    // 仅在噬命生效后放宽追击次数，用行动预算截断对照实验。
    s.mechanics.triggers.push(Trigger {
        owner: "blade".into(),
        subject: Some("blade".into()),
        action: None,
        event: BattleEvent::TurnStart,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: "cw/status/life_drain".into(),
                target: Target::SelfUnit,
            },
            then_effects: vec![Effect::SetDynamicValue {
                key: "blade.extra_remaining".into(),
                value: Expression::Constant { value: 100.0 },
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    });
    s.max_actions = 37;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, "blade");
    close(r.elapsed_av, 200.0);
    assert_eq!(r.actions, 37);
    close(b.hp, 2529.9);
    close(b.dynamic_values["blade.extra_remaining"], 67.0);
    assert_eq!(
        b.modifiers
            .iter()
            .find(|m| m.id == "cw/blade/blade/damage")
            .unwrap()
            .stacks,
        38
    );
}

fn cost(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 0.0,
        target: Target::SelfUnit,
    }
}

fn scene(effects: Vec<Effect>, stars: u8) -> Scenario {
    with_hp(effects, stars, 1000.0)
}

fn with_hp(effects: Vec<Effect>, stars: u8, hp: f64) -> Scenario {
    let mut blade = unit("blade", 100.0);
    blade.stats.max_hp = hp;
    blade.initial_hp = hp;
    blade.actions = vec![action("pay", effects)];
    let mut foe = unit("foe", 1.0);
    foe.stats.max_hp = 100000.0;
    foe.initial_hp = 100000.0;
    let mut s = scenario(vec![blade], vec![vec![foe]]);
    for id in ["blade", "foe"] {
        s.mechanics.element_profiles.insert(
            id.into(),
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.0)].into(),
                resistance: [(Element::Wind, 0.0)].into(),
            },
        );
    }
    s.add_blade_front_talents("blade", stars).unwrap();
    s.max_actions = 1;
    s
}

#[test]
fn lethal_loss_counts_with_either_wound_and_recovery_listener_order() {
    for wound_first in [true, false] {
        let mut s = scene(vec![cost(1.0)], 1);
        s.add_permanent_wound().unwrap();
        if wound_first {
            s.mechanics.triggers.rotate_right(1);
        }
        let r = simulate(&s, 42).unwrap();
        let blade = state(&r, "blade");
        close(blade.max_hp, 800.0);
        close(blade.hp, 800.0);
        close(blade.accumulated_hp_loss, 1000.0);
        close(blade.dynamic_values["blade.charge"], 1.0);
    }
}

#[test]
fn threshold_is_strict_and_zero_recovers_before_incapacitation() {
    let mut s = scene(vec![cost(0.99)], 1);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "blade").hp, 10.0);
    s.allies[0].actions[0].effects.push(cost(0.01));
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, "blade");
    assert!(b.alive);
    close(b.hp, 1000.0);
    close(b.dynamic_values["blade.extra_remaining"], 1.0);
    close(b.dynamic_values["blade.charge"], 1.0);
}

#[test]
fn third_loss_still_restores_and_buffs_but_only_two_attacks_run() {
    let mut s = scene(vec![cost(1.0); 3], 2);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, "blade");
    close(b.hp, 800.0);
    assert_eq!(b.modifiers[0].stacks, 3);
    close(b.dynamic_values["blade.extra_remaining"], 0.0);
    close(b.dynamic_values["blade.charge"], 1.0);
    close(state(&r, "foe").hp, 100000.0 - 2.0 * 1625.0 * 1.45);
}

#[test]
fn only_blades_own_turn_replenishes_the_two_requests() {
    let mut s = scene(vec![cost(1.0); 2], 2);
    s.max_actions = 6;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, "blade");
    assert_eq!(b.modifiers[0].stacks, 4);
    close(b.hp, 800.0);
    close(state(&r, "foe").hp, 100000.0 - 2.0 * 1625.0 * (1.3 + 1.6));
    close(b.dynamic_values["blade.extra_remaining"], 0.0);
}

#[test]
fn extra_precedes_charged_attack_and_both_pay_ten_percent() {
    let mut s = scene(vec![cost(1.0)], 3);
    s.mechanics
        .dynamic_values
        .get_mut("blade")
        .unwrap()
        .insert("blade.charge".into(), 4.0);
    for (limit, hp, charge) in [(2, 900.0, 5.0), (3, 800.0, 0.0)] {
        s.max_actions = limit;
        let r = simulate(&s, 42).unwrap();
        let b = state(&r, "blade");
        close(b.hp, hp);
        close(b.dynamic_values["blade.charge"], charge);
        close(
            state(&r, "foe").hp,
            100000.0 - f64::from(limit - 1) * 2340.0 * 1.2,
        );
    }
}

#[test]
fn extra_attack_cost_can_trigger_another_recovery_without_building_charge() {
    // 首次归零先回满并排队，原动作继续扣至 10%，追加攻击收尾再次归零。
    let mut s = scene(vec![cost(1.0), cost(0.9)], 1);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, "blade");
    close(b.hp, 900.0);
    assert_eq!(b.modifiers[0].stacks, 2);
    close(b.dynamic_values["blade.extra_remaining"], 0.0);
    close(b.dynamic_values["blade.charge"], 1.0);
    close(state(&r, "foe").hp, 100000.0 - 1300.0 * (1.1 + 1.2));
}

#[test]
fn recorded_hp_totals_preserve_fractional_costs_and_charge() {
    for hp in [28306.0, 34051.0] {
        let mut s = with_hp(vec![cost(1.0)], 3, hp);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        let b = state(&r, "blade");
        close(b.hp, hp * 0.9);
        close(b.dynamic_values["blade.charge"], 1.0);
    }
}

#[test]
fn conversion_at_high_hp_can_trigger_recovery_even_from_full_healing() {
    let heal = Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.0,
        flat: 440.0,
        target: Target::SelfUnit,
    };
    let mut s = with_hp(vec![heal], 3, 28306.0);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "blade").hp, 28306.0 - 290.4);
    s.allies[0].initial_hp = 288.0;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "blade").hp, 28306.0);
    assert_eq!(state(&r, "blade").modifiers[0].stacks, 1);
    assert!(s.add_blade_front_talents("blade", 3).is_err());
}

#[test]
fn enemy_turn_does_not_refresh_extra_attacks() {
    let mut s = scene(vec![cost(1.0); 2], 1);
    s.waves[0][0].stats.speed = 80.0;
    s.waves[0][0].actions = vec![action("hit", vec![damage(1500.0, Target::AllEnemies)])];
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, "blade");
    close(b.hp, 1000.0);
    assert_eq!(b.modifiers[0].stacks, 3);
    close(b.dynamic_values["blade.extra_remaining"], 0.0);
    close(state(&r, "foe").hp, 100000.0 - 2.0 * 1300.0 * 1.2);
}
