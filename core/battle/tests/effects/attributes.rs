//! 用可手算的效果组合验证属性读写，不依赖具体角色配置。
mod health;
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression as E,
    mechanics::attributes::{Attribute::*, Layer, Read},
    model::*,
    modifiers::*,
};

fn num(value: f64) -> E {
    E::Constant { value }
}
fn times(left: E, ratio: f64) -> E {
    E::Multiply {
        left: Box::new(left),
        right: Box::new(num(ratio)),
    }
}
fn apply(s: &mut Scenario, id: &str, property: Property, value: E) -> Effect {
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 2,
            lifetime: None,
            burn_ratio: None,
            properties: vec![PropertyChange { property, value }],
        },
    );
    Effect::AddModifier {
        id: id.into(),
        target: Target::SelfUnit,
        stacks: num(1.0),
    }
}
fn setup() -> Scenario {
    let mut hero = unit("hero", 100.0);
    hero.initial_hp = 100.0;
    let mut s = scenario(vec![hero], vec![vec![unit("enemy", 1.0)]]);
    s.max_actions = 1;
    s
}
fn heal() -> Effect {
    Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.0,
        flat: 100.0,
        target: Target::SelfUnit,
    }
}

#[test]
fn shared_break_effect_counts_for_total_damage_but_not_basic_healing() {
    let mut s = setup();
    let shared = apply(
        &mut s,
        "shared",
        Property::conversion(BreakEffect),
        num(0.24),
    );
    let dmg = apply(
        &mut s,
        "dmg",
        Property::Conversion {
            target: DamageBonus,
            layer: Layer::Basic,
        },
        E::Attribute {
            stat: BreakEffect,
            read: Read::Total,
        },
    );
    let healing = apply(
        &mut s,
        "healing",
        Property::conversion(HealingBonus),
        times(E::attribute(BreakEffect), 0.5),
    );
    let ordinary = apply(&mut s, "ordinary", Property::Bonus(BreakEffect), num(0.188));
    let hit = damage(100.0, Target::AbilityTarget);
    s.allies[0].actions = vec![action(
        "test",
        vec![
            dmg,
            healing,
            ordinary,
            shared,
            hit.clone(),
            heal(),
            Effect::RemoveModifier {
                id: "shared".into(),
                target: Target::SelfUnit,
                from_any_source: true,
            },
            hit,
            heal(),
        ],
    )];
    let result = simulate(&s, 7).unwrap();
    close(state(&result, "hero").hp, 100.0 + 2.0 * 109.4);
    close(state(&result, "enemy").hp, 1000.0 - 142.8 - 118.8);
}

#[test]
fn healing_ignores_shared_break_but_tracks_ordinary_break_until_expiry() {
    let mut s = setup();
    s.allies[0].stats.max_hp = 1500.0;
    s.allies[0].stats.healing_bonus = 0.3455;
    let base = apply(&mut s, "base", Property::Bonus(BreakEffect), num(1.005));
    let share = apply(
        &mut s,
        "share",
        Property::conversion(BreakEffect),
        num(0.24),
    );
    let passive = apply(
        &mut s,
        "passive",
        Property::conversion(HealingBonus),
        times(E::attribute(BreakEffect), 0.5),
    );
    s.mechanics
        .modifier_definitions
        .get_mut("base")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::NormalTurnStartEnd,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.allies[0].actions = vec![action(
        "test",
        vec![heal(), base, passive, heal(), share, heal()],
    )];
    s.max_actions = 2;
    // 第二轮开头只剩额外区；重施时限制被动为一层。
    s.mechanics
        .modifier_definitions
        .get_mut("passive")
        .unwrap()
        .max_stacks = 1;
    close(
        state(&simulate(&s, 7).unwrap(), "hero").hp,
        100.0 + 2.0 * 134.55 + 4.0 * 184.8,
    );
}

#[test]
fn attack_conversion_excludes_the_whole_extra_buff_and_counts_basic_snapshot() {
    let mut s = setup();
    s.allies[0].stats.attack = 2488.0;
    s.allies[0].stats.max_hp = 4205.0;
    let steps = E::Floor {
        value: Box::new(E::Divide {
            left: Box::new(E::Subtract {
                left: Box::new(E::attribute(Attack)),
                right: Box::new(num(1800.0)),
            }),
            right: Box::new(num(10.0)),
        }),
    };
    let core = apply(
        &mut s,
        "core",
        Property::conversion(BreakEffect),
        times(steps, 0.008),
    );
    let report = apply(
        &mut s,
        "report",
        Property::conversion(DamageBonus),
        E::Attribute {
            stat: BreakEffect,
            read: Read::Total,
        },
    );
    let extra = apply(
        &mut s,
        "extra",
        Property::conversion(Attack),
        E::Add {
            left: Box::new(times(E::attribute(Attack), 0.228)),
            right: Box::new(num(200.0)),
        },
    );
    let flat = apply(
        &mut s,
        "flat",
        Property::Snapshot {
            target: Attack,
            layer: Layer::Basic,
        },
        times(E::MaxHp, 0.03),
    );
    let hit = damage(100.0, Target::AbilityTarget);
    s.allies[0].actions = vec![action(
        "test",
        vec![core, report, extra, hit.clone(), flat, hit],
    )];
    close(
        state(&simulate(&s, 7).unwrap(), "enemy").hp,
        1000.0 - 154.4 - 164.8,
    );
}

#[test]
fn live_and_snapshot_read_the_applying_unit_at_different_times() {
    let mut s = setup();
    let mut ally = unit("ally", 90.0);
    ally.stats.attack = 20.0;
    ally.actions = vec![action(
        "hit",
        vec![Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.0,
            flat: 0.0,
            hits: 1,
            can_crit: false,
            target: Target::AbilityTarget,
        }],
    )];
    s.allies.push(ally);
    s.max_actions = 2;
    let mut live = apply(
        &mut s,
        "live",
        Property::conversion(Attack),
        E::attribute(Attack),
    );
    let mut snap = apply(
        &mut s,
        "snap",
        Property::snapshot(Attack),
        E::attribute(Attack),
    );
    for effect in [&mut live, &mut snap] {
        if let Effect::AddModifier { target, .. } = effect {
            *target = Target::AllAllies;
        }
    }
    let bonus = apply(&mut s, "bonus", Property::Bonus(Attack), num(5.0));
    s.allies[0].actions = vec![action("give", vec![live, snap, bonus.clone(), bonus])];
    close(
        state(&simulate(&s, 7).unwrap(), "enemy").hp,
        1000.0 - (20.0 + 10.0 + 20.0),
    );
}

#[test]
fn total_read_back_into_same_attribute_rejects_cycle() {
    let mut s = setup();
    let cycle = apply(
        &mut s,
        "loop",
        Property::conversion(DamageBonus),
        E::Attribute {
            stat: DamageBonus,
            read: Read::Total,
        },
    );
    s.allies[0].actions = vec![action(
        "test",
        vec![cycle, damage(100.0, Target::AbilityTarget)],
    )];
    assert!(simulate(&s, 7).unwrap_err().contains("cyclic attribute"));
}
