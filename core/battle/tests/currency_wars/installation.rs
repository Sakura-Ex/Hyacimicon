//! 角色与小队词缀的安装、实例隔离和重复模拟。
use crate::common::*;
use battle_core::{engine::simulate, model::*};

#[test]
fn blade_binds_two_owners_and_resets_each_simulation() {
    let mut s = scenario(
        vec![unit("first", 100.0), unit("second", 90.0)],
        vec![vec![unit("enemy", 1.0)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 1.0 },
            minimum_hp: 0.0,
            target: Target::AllAllies,
        }],
    )];
    s.add_blade_front_talents("first", 3).unwrap();
    s.add_blade_front_talents("second", 3).unwrap();
    for _ in 0..2 {
        let r = simulate(&s, 42).unwrap();
        for owner in ["first", "second"] {
            let u = state(&r, owner);
            close(u.hp, 1000.0);
            assert_eq!(u.modifiers[0].id, format!("cw/blade/{owner}/damage"));
            assert_eq!(u.modifiers[0].source, owner);
            close(u.dynamic_values["blade.extra_remaining"], 1.0);
        }
    }
}

#[test]
fn rejects_conflicts_before_mutating_the_scene() {
    let mut s = scenario(vec![unit("a", 100.0)], vec![vec![unit("enemy", 1.0)]]);
    assert!(s.add_blade_front_talents("unknown", 2).is_err());
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        row: BattleRow::Back,
        ..Default::default()
    });
    assert!(s.add_blade_front_talents("a", 2).is_err());
    s.mechanics.currency_wars.clear();
    s.allies[0].actions.push(action("blade.charged", vec![]));
    assert!(s.add_blade_front_talents("a", 2).is_err());
    assert!(s.mechanics.triggers.is_empty());
    assert!(s.mechanics.modifier_definitions.is_empty());
    assert!(s.mechanics.dynamic_values.is_empty());
    assert!(s.mechanics.support_costs.is_empty());
    assert_eq!(s.allies[0].actions.len(), 2);
}

#[test]
fn team_wound_is_local_to_each_owner_and_installation_is_atomic() {
    let mut s = scenario(
        vec![unit("a", 100.0), unit("b", 90.0)],
        vec![vec![unit("enemy", 1.0)]],
    );
    s.max_actions = 1;
    s.allies[0].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.5 },
            minimum_hp: 0.0,
            target: Target::SelfUnit,
        }],
    )];
    let mut conflict = s.clone();
    conflict
        .mechanics
        .dynamic_values
        .entry("b".into())
        .or_default()
        .insert("permanent_wound.reduction".into(), 123.0);
    assert!(conflict.add_permanent_wound().is_err());
    assert!(conflict.mechanics.triggers.is_empty());
    assert!(conflict.mechanics.modifier_definitions.is_empty());
    close(
        conflict.mechanics.dynamic_values["b"]["permanent_wound.reduction"],
        123.0,
    );
    assert!(!conflict.mechanics.dynamic_values.contains_key("a"));
    s.add_permanent_wound().unwrap();
    assert!(s.add_permanent_wound().is_err());
    for _ in 0..2 {
        let result = simulate(&s, 42).unwrap();
        close(state(&result, "a").max_hp, 1000.0);
        close(state(&result, "a").recoverable_hp_cap, 900.0);
        close(state(&result, "b").max_hp, 1000.0);
        close(
            state(&result, "b").dynamic_values["permanent_wound.reduction"],
            0.0,
        );
        assert!(!state(&result, "enemy")
            .dynamic_values
            .contains_key("permanent_wound.reduction"));
    }
}

#[test]
fn life_drain_refreshes_all_living_opponents_and_can_be_removed() {
    let mut s = scenario(
        vec![unit("a", 90.0), unit("b", 80.0)],
        vec![vec![unit("caster", 100.0)]],
    );
    let effect = s.register_life_drain().unwrap();
    assert!(s.register_life_drain().is_err());
    s.waves[0][0].actions = vec![action("202303005", vec![effect.clone(), effect])];
    s.allies[0].actions = vec![action(
        "cleanse",
        vec![Effect::RemoveModifier {
            id: "cw/status/life_drain".into(),
            from_any_source: true,
            target: Target::SelfUnit,
        }],
    )];
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "caster").recoverable_hp_cap, 1000.0);
    close(state(&r, "a").recoverable_hp_cap, 1000.0);
    close(state(&r, "a").hp, 700.0);
    close(state(&r, "b").recoverable_hp_cap, 700.0);
    close(state(&r, "b").max_hp, 1000.0);
    close(state(&r, "b").accumulated_hp_loss, 0.0);
}

#[test]
fn blade_checks_stars_and_explicit_position_before_installing() {
    let mut s = scenario(vec![unit("a", 100.)], vec![vec![unit("e", 1.)]]);
    for stars in [0, 4] {
        assert!(s.add_blade_front_talents("a", stars).is_err());
    }
    s.mechanics.ally_positions.push(BattlePosition::Line {
        row: BattleRow::Back,
        slot: 0,
    });
    assert!(s.add_blade_front_talents("a", 1).is_err());
    s.mechanics.ally_positions[0] = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 0,
    };
    s.add_blade_front_talents("a", 1).unwrap();
    assert!(s.add_blade_front_talents("a", 1).is_err());
    assert_eq!(s.mechanics.triggers.len(), 2);
    assert_eq!(s.allies[0].actions.len(), 3);
}

#[test]
fn invalid_recovery_reductions_leave_both_status_maps_unchanged() {
    use battle_core::expression::Expression;
    let mut s = scenario(vec![unit("a", 100.)], vec![vec![unit("e", 1.)]]);
    s.register_life_drain().unwrap();
    let id = "cw/status/life_drain";
    let rule = s.mechanics.status_rules[id];
    for value in [-0.1, 1.1, f64::NAN] {
        let mut def = s.mechanics.modifier_definitions[id].clone();
        def.properties[0].value = Expression::Constant { value };
        assert!(s
            .register_status("invalid", def, rule, Target::AllEnemies)
            .is_err());
        assert_eq!(s.mechanics.status_rules.len(), 1);
        assert_eq!(s.mechanics.modifier_definitions.len(), 1);
    }
}
