//! 多施加者、覆盖策略与逐层消耗。
use super::{hook, record, reward, when};
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

fn shield(key: u32, amount: f64, turns: u16, mode: ShieldMode) -> Effect {
    Effect::LayeredShield {
        key,
        amount: Expression::Constant { value: amount },
        mode,
        max_total: Expression::Constant { value: 100.0 },
        duration_turns: turns,
        target: Target::AllAllies,
    }
}

#[test]
fn short_layer_expires_without_refreshing_another_casters_layer() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.0), unit(UnitId(1), 1.0)],
        vec![vec![unit(UnitId(2), 2.0)]],
    );
    s.max_actions = 1;
    s.mechanics.triggers = vec![
        hook(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![shield(1, 80.0, 3, ShieldMode::Stack)],
        ),
        hook(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![shield(1, 40.0, 1, ShieldMode::Stack)],
        ),
        hook(
            UnitId(1),
            BattleEvent::ShieldExpired,
            vec![
                when(EventFlag::SourceIsSelf, reward(1.0)),
                record("expired", EventValue::ShieldAmount),
            ],
        ),
        hook(UnitId(1), BattleEvent::ShieldBroken, vec![reward(10.0)]),
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).shield, 80.0);
    let b = state(&r, UnitId(1));
    close(b.shield, 120.0);
    close(b.energy, 1.0);
    close(b.dynamic_values[&"expired".into()], 40.0);
}

#[test]
fn stacking_replacing_and_keeping_stronger_are_scoped_to_one_key() {
    for (mode, total, gained) in [
        (ShieldMode::Stack, 120.0, 3.0),
        (ShieldMode::Replace, 50.0, 2.0),
        (ShieldMode::KeepStronger, 100.0, 2.0),
    ] {
        let mut s = scenario(
            vec![unit(UnitId(0), 100.0)],
            vec![vec![unit(UnitId(1), 2.0)]],
        );
        s.max_actions = 1;
        s.allies[0].actions = vec![action(
            "cast",
            vec![
                shield(1, 80.0, 2, mode),
                shield(2, 20.0, 2, mode),
                shield(1, 30.0, 2, mode),
            ],
        )];
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::ShieldGained,
            vec![reward(1.0)],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).shield, total);
        close(state(&r, UnitId(0)).energy, gained);
    }
}

#[test]
fn hit_breaks_soonest_expiring_first_then_opening_shield_last() {
    for (amount, remaining, hp, count) in [(45.0, 135.0, 1000.0, 1.0), (200.0, 0.0, 980.0, 3.0)] {
        let mut s = scenario(
            vec![unit(UnitId(0), 1.0)],
            vec![vec![unit(UnitId(1), 100.0)]],
        );
        s.max_actions = 1;
        s.mechanics.opening_ally_shield_percent = vec![10];
        s.waves[0][0].actions = vec![action("strike", vec![damage(amount, Target::AllEnemies)])];
        s.mechanics.triggers = vec![
            hook(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![
                    shield(1, 50.0, 3, ShieldMode::Stack),
                    shield(2, 30.0, 1, ShieldMode::Stack),
                ],
            ),
            hook(
                UnitId(0),
                BattleEvent::ShieldBroken,
                vec![
                    reward(1.0),
                    Effect::Conditional {
                        condition: Condition::ShieldKey { key: 2 },
                        then_effects: vec![record("broken", EventValue::ShieldAmount)],
                        else_effects: vec![],
                    },
                ],
            ),
        ];
        let r = simulate(&s, 42).unwrap();
        let a = state(&r, UnitId(0));
        close(a.shield, remaining);
        close(a.hp, hp);
        close(a.energy, count);
        close(a.dynamic_values[&"broken".into()], 30.0);
    }
}
