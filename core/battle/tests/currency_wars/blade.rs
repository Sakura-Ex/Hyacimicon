//! 前台刃的低血、追击和充能时序。
use crate::common::*;
use battle_core::expression::Expression;
use battle_core::{
    content::*,
    elements::{Element, ElementProfile},
    engine::simulate,
    model::*,
};

const BLADE: UnitId = UnitId(0);
const FOE: UnitId = UnitId(1);
const DAMAGE_BUFF: &str = "cw/blade/0/damage";

fn encounter() -> Scenario {
    let mut s = with_hp(vec![cost(1.0)], 1, 25299.0);
    s.add_permanent_wound().unwrap();
    // 合成首个动作共耗血五次，靠刃自身恢复把创伤叠满。
    s.mechanics.triggers.push(Trigger {
        owner: BLADE.into(),
        subject: Some(BLADE.into()),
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
    s
}

#[test]
fn wound_and_life_drain_chain_two_extras_at_unchanged_panel_hp() {
    let mut s = encounter();
    for (limit, stacks, remaining, av) in [
        (4, 5, 0.0, 125.0),
        (5, 6, 2.0, 200.0),
        (6, 7, 1.0, 200.0),
        (7, 8, 0.0, 200.0),
        (8, 8, 0.0, 250.0),
    ] {
        s.max_actions = limit;
        let r = simulate(&s, 42).unwrap();
        let b = state(&r, BLADE);
        close(b.max_hp, 25299.0);
        close(b.recoverable_hp_cap, 2529.9);
        close(b.hp, 2529.9);
        close(b.dynamic_values[&"blade.extra_remaining".into()], remaining);
        close(r.elapsed_av, av);
        assert_eq!(
            b.modifiers
                .iter()
                .find(|m| m.id == DAMAGE_BUFF)
                .unwrap()
                .stacks,
            stacks
        );
    }
}

#[test]
fn wound_and_life_drain_keep_chaining_with_a_relaxed_limit() {
    let mut s = encounter();
    // 仅在噬命生效后放宽追击次数，用行动预算截断对照实验。
    s.mechanics.triggers.push(Trigger {
        owner: BLADE.into(),
        subject: Some(BLADE.into()),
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
    let b = state(&r, BLADE);
    close(r.elapsed_av, 200.0);
    assert_eq!(r.actions, 37);
    close(b.hp, 2529.9);
    close(b.dynamic_values[&"blade.extra_remaining".into()], 68.0);
    assert_eq!(
        b.modifiers
            .iter()
            .find(|m| m.id == DAMAGE_BUFF)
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

// 十级天赋，额外追击的倍率再乘一次星级系数。
fn pursuit(stars: u8, extra: bool) -> f64 {
    let (ratio, power) = [(1.3, 1.75), (1.625, 2.45), (2.34, 4.)][usize::from(stars - 1)];
    1000. * ratio * power * 1.5 * if extra { ratio } else { 1. }
}
fn scene(effects: Vec<Effect>, stars: u8) -> Scenario {
    with_hp(effects, stars, 1000.0)
}

fn with_hp(effects: Vec<Effect>, stars: u8, hp: f64) -> Scenario {
    let mut blade = unit(BLADE, 100.0);
    blade.stats.max_hp = hp;
    blade.initial_hp = hp;

    let mut foe = unit(FOE, 1.0);
    foe.stats.max_hp = 100000.0;
    foe.initial_hp = 100000.0;
    let mut s = scenario(vec![blade], vec![vec![foe]]);
    for id in [BLADE, FOE] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.0)].into(),
                resistance: [(Element::Wind, 0.0)].into(),
            },
        );
    }
    super::blade_loss_scene(&mut s, stars, action("pay", effects));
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
        let blade = state(&r, BLADE);
        close(blade.max_hp, 1000.0);
        close(blade.recoverable_hp_cap, 800.0);
        close(blade.hp, 800.0);
        close(blade.accumulated_hp_loss, 1000.0);
        close(blade.dynamic_values[&"blade.charge".into()], 1.0);
    }
}

#[test]
fn threshold_is_strict_and_zero_recovers_before_incapacitation() {
    let mut s = scene(vec![cost(0.99)], 1);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, BLADE).hp, 10.0);
    s.allies[0].actions[0].effects.push(cost(0.01));
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, BLADE);
    assert!(b.alive);
    close(b.hp, 1000.0);
    close(b.dynamic_values[&"blade.extra_remaining".into()], 2.0);
    close(b.dynamic_values[&"blade.charge".into()], 1.0);
}

#[test]
fn third_loss_still_restores_and_buffs_but_only_two_attacks_run() {
    let mut s = scene(vec![cost(1.0); 3], 2);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, BLADE);
    close(b.hp, 800.0);
    assert_eq!(
        b.modifiers
            .iter()
            .find(|m| m.id == DAMAGE_BUFF)
            .unwrap()
            .stacks,
        3
    );
    close(b.dynamic_values[&"blade.extra_remaining".into()], 0.0);
    close(b.dynamic_values[&"blade.charge".into()], 1.0);
    close(state(&r, FOE).hp, 100000.0 - 2.0 * pursuit(2, true) * 1.45);
}

#[test]
fn only_blades_own_turn_replenishes_the_two_requests() {
    let mut s = scene(vec![cost(1.0); 2], 2);
    s.max_actions = 6;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, BLADE);
    assert_eq!(
        b.modifiers
            .iter()
            .find(|m| m.id == DAMAGE_BUFF)
            .unwrap()
            .stacks,
        4
    );
    close(b.hp, 800.0);
    close(
        state(&r, FOE).hp,
        100000.0 - 2.0 * pursuit(2, true) * (1.3 + 1.6),
    );
    close(b.dynamic_values[&"blade.extra_remaining".into()], 0.0);
}

#[test]
fn extra_precedes_charged_attack_and_both_pay_ten_percent() {
    let mut s = scene(vec![cost(1.0)], 3);
    s.mechanics
        .dynamic_values
        .get_mut(&BLADE)
        .unwrap()
        .insert("blade.charge".into(), 4.0);
    for (limit, hp, charge) in [(2, 900.0, 5.0), (3, 800.0, 0.0)] {
        s.max_actions = limit;
        let r = simulate(&s, 42).unwrap();
        let b = state(&r, BLADE);
        close(b.hp, hp);
        close(b.dynamic_values[&"blade.charge".into()], charge);
        close(
            state(&r, FOE).hp,
            100000.0 - (pursuit(3, true) + f64::from(limit - 2) * pursuit(3, false)) * 1.2,
        );
    }
}

#[test]
fn extra_attack_cost_can_trigger_another_recovery_without_building_charge() {
    // 首次归零先回满并排队，原动作继续扣至 10%，额外追击首段前再次归零，两次追击均享受两层增伤。
    let mut s = scene(vec![cost(1.0), cost(0.9)], 1);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, BLADE);
    close(b.hp, 900.0);
    assert_eq!(
        b.modifiers
            .iter()
            .find(|m| m.id == DAMAGE_BUFF)
            .unwrap()
            .stacks,
        2
    );
    close(b.dynamic_values[&"blade.extra_remaining".into()], 0.0);
    close(b.dynamic_values[&"blade.charge".into()], 1.0);
    close(state(&r, FOE).hp, 100000.0 - pursuit(1, true) * (1.2 + 1.2));
}

#[test]
fn recorded_hp_totals_preserve_fractional_costs_and_charge() {
    for hp in [28306.0, 34051.0] {
        let mut s = with_hp(vec![cost(1.0)], 3, hp);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        let b = state(&r, BLADE);
        close(b.hp, hp * 0.9);
        close(b.dynamic_values[&"blade.charge".into()], 1.0);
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
    close(state(&r, BLADE).hp, 28306.0 - 290.4);
    s.allies[0].initial_hp = 288.0;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, BLADE).hp, 28306.0);
    assert_eq!(
        state(&r, BLADE)
            .modifiers
            .iter()
            .find(|m| m.id == DAMAGE_BUFF)
            .unwrap()
            .stacks,
        1
    );
    assert!(s
        .install_lineup(&[CharacterBuild::new(BLADE, 120502)], TeamBuild::default())
        .is_err());
}

#[test]
fn enemy_turn_does_not_refresh_extra_attacks() {
    let mut s = scene(vec![cost(1.0); 2], 1);
    s.waves[0][0].stats.speed = 80.0;
    s.waves[0][0].actions = vec![action("hit", vec![damage(1500.0, Target::AllEnemies)])];
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    let b = state(&r, BLADE);
    close(b.hp, 1000.0);
    assert_eq!(
        b.modifiers
            .iter()
            .find(|m| m.id == DAMAGE_BUFF)
            .unwrap()
            .stacks,
        3
    );
    close(b.dynamic_values[&"blade.extra_remaining".into()], 0.0);
    close(state(&r, FOE).hp, 100000.0 - 2.0 * pursuit(1, true) * 1.2);
}

#[test]
fn front_stars_scale_both_the_hit_and_the_low_hp_bonus() {
    for (stars, bonus) in [(1, 0.10), (2, 0.15), (3, 0.20)] {
        let mut s = scene(vec![cost(1.0)], stars);
        s.max_actions = 2;
        let result = simulate(&s, 42).unwrap();
        close(
            state(&result, FOE).hp,
            100000. - pursuit(stars, true) * (1. + bonus),
        );
        let blade = state(&result, BLADE);
        close(blade.hp, 900.);
        close(blade.dynamic_values[&"blade.charge".into()], 1.);
    }
}

#[test]
fn recovery_spends_each_free_attack_at_execution_even_when_three_are_requested() {
    let mut s = scene(vec![cost(1.); 3], 2);
    for (actions, left) in [(1, 2.), (2, 1.), (3, 0.)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, BLADE).dynamic_values[&"blade.extra_remaining".into()],
            left,
        );
    }
}
