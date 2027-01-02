//! 通过名字追踪一次入场的单位，在后续动作中继续绑定相同实例。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    expression::Expression,
    model::{Target::*, *},
};

fn save(key: &str, target: Target) -> Effect {
    Effect::BindNamedTarget {
        key: key.into(),
        target,
    }
}
fn read(key: &str, effects: Vec<Effect>, empty_effects: Vec<Effect>) -> Effect {
    Effect::WithNamedTarget {
        key: key.into(),
        effects,
        empty_effects,
    }
}
fn give(target: Target, amount: f64) -> Effect {
    Effect::Energy { target, amount }
}
fn summon(reserve: usize, on_created: Vec<Effect>) -> Effect {
    Effect::SummonEnemyWith {
        reserve: Some(reserve),
        position: EnemyPlacement::Last,
        inherit: Default::default(),
        delay_ratio: 1.,
        on_created,
    }
}
fn fight(reserves: usize, effects: Vec<Effect>) -> Scenario {
    let mut boss = unit(UnitId(1), 150.);
    boss.actions = vec![action("call", effects)];
    let mut wave = vec![boss];
    wave.extend((2..2 + reserves).map(|i| unit(UnitId(i), 10.)));
    let mut s = scenario(vec![unit(UnitId(0), 100.)], vec![wave]);
    for i in 2..2 + reserves {
        s.mechanics.enemy_reserves.insert(UnitId(i), UnitId(1));
    }
    s.max_actions = 2;
    s
}

#[test]
fn two_summons_keep_distinct_names_across_actions_and_restore_nested_context() {
    let mut s = fight(
        2,
        vec![
            summon(0, vec![save("left", ContextTarget)]),
            summon(1, vec![save("right", ContextTarget)]),
        ],
    );
    s.allies[0].actions[0].effects = vec![
        read(
            "left",
            vec![
                give(ContextTarget, 1.),
                read("right", vec![give(ContextTarget, 2.)], vec![]),
                Effect::ReleaseNamedTarget {
                    key: "right".into(),
                },
                read(
                    "right",
                    vec![give(SelfUnit, 99.)],
                    vec![give(ContextTarget, 3.)],
                ),
                give(ContextTarget, 4.),
            ],
            vec![give(SelfUnit, 90.)],
        ),
        save("left", SelfUnit),
        read("left", vec![give(ContextTarget, 5.)], vec![]),
    ];
    let r = simulate(&s, 1).unwrap();
    for (id, amount) in [(0, 5.), (1, 0.), (2, 8.), (3, 2.)] {
        close(state(&r, UnitId(id)).energy, amount);
    }
}

#[test]
fn name_of_defeated_reserve_does_not_follow_its_replacement() {
    let key = "initial";
    let bind_once = Effect::Conditional {
        condition: Condition::Compare {
            left: Expression::Variable { key: key.into() },
            comparison: Comparison::Greater,
            right: Expression::Constant { value: 0. },
        },
        then_effects: vec![save("part", ContextTarget)],
        else_effects: vec![],
    };
    let mut s = fight(
        1,
        vec![
            summon(0, vec![bind_once]),
            read(
                "part",
                vec![give(ContextTarget, 7.)],
                vec![give(SelfUnit, 13.)],
            ),
            Effect::SetDynamicValue {
                key: key.into(),
                target: SelfUnit,
                value: Expression::Constant { value: 0. },
            },
        ],
    );
    s.mechanics
        .dynamic_values
        .insert(UnitId(1), [(key.into(), 1.)].into());
    s.allies[0].actions[0].effects = vec![read("part", vec![damage(2000., ContextTarget)], vec![])];
    s.max_actions = 3;
    let r = simulate(&s, 1).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    assert!(state(&r, UnitId(3)).alive);
    close(state(&r, UnitId(3)).energy, 0.);
    close(state(&r, UnitId(1)).energy, 13.);
}

#[test]
fn names_must_be_nonempty_and_refer_to_single_bound_units() {
    for effect in [
        save("", SelfUnit),
        save("party", AllEnemies),
        read(" ", vec![], vec![]),
        Effect::ReleaseNamedTarget { key: " ".into() },
    ] {
        let err = simulate(&fight(0, vec![effect]), 11).unwrap_err();
        assert!(
            err.contains("target key") || err.contains("unsupported expression target"),
            "{err}"
        );
    }
}
