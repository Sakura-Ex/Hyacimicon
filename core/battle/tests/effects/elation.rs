//! 合成参演者、共享好活和临时资源。
mod damage;
mod moment;
mod turn;

use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession},
    expression::{Expression, FieldValue},
    model::*,
};

const HOLDER: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);

fn register_performer(s: &mut Scenario, owner: UnitId, effects: Vec<Effect>) {
    s.allies[owner.index()].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("show", effects)
    });
    s.mechanics
        .aha_moment
        .as_mut()
        .unwrap()
        .performers
        .push(AhaPerformer {
            owner,
            action: "show".into(),
            promoted_action: None,
            number: u32::try_from(owner.index()).unwrap() + 1,
        });
}

fn stage() -> Scenario {
    let mut s = scenario(
        vec![unit(HOLDER, 100.), unit(ALLY, 1.)],
        vec![vec![unit(FOE, 200.)]],
    );
    s.mechanics.aha_moment = Some(AhaMoment {
        base_damage: 100.,
        speed: 1.,
        ..Default::default()
    });
    register_performer(&mut s, HOLDER, vec![]);
    s.max_actions = 1;
    s
}

fn guard() -> BangerGuard {
    BangerGuard {
        max_banger: 40.,
        promoted_max_banger: 80.,
        damage_ratio: 0.5,
        value_per_banger: 5.,
        scale_with_shield: false,
        front_only: false,
    }
}

fn record(key: &str, value: Expression) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value,
    }
}

fn read(result: &BattleResult, key: &str) -> f64 {
    state(result, HOLDER).dynamic_values[&key.into()]
}

#[test]
fn guard_absorbs_in_hit_order_before_shields_and_spends_only_the_balance() {
    for (scaled, remaining, hp) in [(false, 0., 845.), (true, 3., 915.)] {
        let mut s = stage();
        s.allies[0].stats.shield_bonus = 1.;
        s.mechanics.banger_guards.insert(
            HOLDER,
            BangerGuard {
                scale_with_shield: scaled,
                ..guard()
            },
        );
        s.mechanics.opening_ally_shield_percent = vec![10, 0];
        s.waves[0][0].actions = vec![action("sweep", vec![damage(170., Target::AllEnemies)])];
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::AfterAttack,
            vec![record(
                "remaining",
                Expression::Field {
                    field: FieldValue::Banger,
                },
            )],
        ));
        let result = simulate(&s, 1).unwrap();
        // 首人从 100 点盾中扣 85。第二人最多再抵挡 15 点，开启护盾加成时可抵挡 85。
        close(state(&result, HOLDER).shield, 15.);
        close(state(&result, ALLY).hp, hp);
        close(read(&result, "remaining"), remaining);
    }
}

fn promotion(s: &mut Scenario) -> Effect {
    s.allies[1].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("last", vec![])
    });
    s.mechanics.finale = Some(FinaleRules {
        owner: ALLY,
        action: "last".into(),
        enhanced: false,
        borrow: None,
        team_merrymaking: 0.,
        ally_banger_ratio: 0.,
        speed_tiers: vec![],
        promotion: Some(PromotionRules {
            status: "cw/status/promoted".into(),
            include_back: true,
            refund_step: None,
        }),
        designation: None,
        reward: None,
    });
    timed_status(
        s,
        "promoted",
        StatusKind::Buff,
        1,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap()
}

#[test]
fn replacing_the_promotion_clamps_balances_before_the_removal_callback() {
    use battle_core::modifiers::StackMode;
    let mut s = stage();
    s.mechanics.banger_guards.insert(HOLDER, guard());
    let promote = promotion(&mut s);
    let replace = timed_status(
        &mut s,
        "other",
        StatusKind::Buff,
        1,
        &[],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    for key in ["cw/status/promoted", "cw/status/other"] {
        s.mechanics
            .modifier_definitions
            .get_mut(key)
            .unwrap()
            .stack_mode = StackMode::ReplaceGroup(8);
    }
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![promote]));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![
            Effect::GainBanger { amount: 100. },
            record(
                "promoted",
                Expression::Field {
                    field: FieldValue::Banger,
                },
            ),
        ],
    ));
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![replace]));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::ModifierRemoved,
        vec![record(
            "lowered",
            Expression::Field {
                field: FieldValue::Banger,
            },
        )],
    ));
    let result = simulate(&s, 7).unwrap();
    close(read(&result, "promoted"), 80.);
    close(read(&result, "lowered"), 40.);
}

#[test]
fn guard_remains_available_until_the_shared_batch_finishes() {
    for (shared, expected) in [(false, 890.), (true, 931.25)] {
        let mut s = stage();
        if shared {
            let share = timed_status(
                &mut s,
                "share",
                StatusKind::Buff,
                1,
                &[],
                None,
                Target::AllAllies,
            )
            .unwrap();
            s.mechanics
                .damage_shares
                .insert("cw/status/share".into(), 0.5);
            s.mechanics.attack_damage_shares.insert(
                "cw/status/share".into(),
                AttackShareRecipient::AliveOrPendingZero,
            );
            s.mechanics.register_trigger(Trigger::new(
                HOLDER,
                BattleEvent::BattleStart,
                vec![share],
            ));
        }
        s.mechanics.banger_guards.insert(HOLDER, guard());
        s.allies[0].initial_hp = 20.;
        s.waves[0][0].actions = vec![action(
            "sweep",
            vec![
                damage(55., Target::AllEnemies),
                damage(55., Target::AllEnemies),
            ],
        )];
        let result = simulate(&s, 1).unwrap();
        assert!(!state(&result, HOLDER).alive);
        // 分摊批次内先分走一半，再抵挡剩下的一半。无分摊时首人已退场。
        close(state(&result, ALLY).hp, expected);
    }
}

#[test]
fn guard_caps_opening_and_gained_points_and_keeps_them_across_normal_turns() {
    let mut s = stage();
    s.mechanics.banger_guards.insert(
        HOLDER,
        BangerGuard {
            max_banger: 12.5,
            ..guard()
        },
    );
    s.waves[0][0].stats.speed = 1.;
    s.max_actions = 4;
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![
            record(
                "opening",
                Expression::Field {
                    field: FieldValue::Banger,
                },
            ),
            Effect::GainBanger { amount: 12. },
        ],
    ));
    s.allies[0].actions[0] = action(
        "observe",
        vec![record(
            "held",
            Expression::Field {
                field: FieldValue::Banger,
            },
        )],
    );
    let result = simulate(&s, 1).unwrap();
    close(read(&result, "opening"), 12.5);
    close(read(&result, "held"), 12.5);
}

#[test]
fn invalid_guard_rules_fail_during_setup() {
    for invalid in [
        BangerGuard {
            max_banger: 0.,
            ..guard()
        },
        BangerGuard {
            promoted_max_banger: 39.,
            ..guard()
        },
        BangerGuard {
            damage_ratio: 1.1,
            ..guard()
        },
        BangerGuard {
            value_per_banger: f64::INFINITY,
            ..guard()
        },
    ] {
        let mut s = stage();
        s.mechanics.banger_guards.insert(HOLDER, invalid);
        let err = BattleSession::new(&s, 1).err().unwrap();
        assert!(err.contains("invalid banger guard"), "{err}");
    }
}

#[test]
fn front_only_guard_filters_the_victim_instead_of_the_provider() {
    for (front_only, hp) in [(false, 965.), (true, 930.)] {
        let mut s = stage();
        s.mechanics.ally_positions = [BattleRow::Back, BattleRow::Front]
            .map(|row| BattlePosition::Line { row, slot: 0 })
            .into();
        s.mechanics.banger_guards.insert(
            HOLDER,
            BangerGuard {
                front_only,
                ..guard()
            },
        );
        s.waves[0][0].actions = vec![action(
            "line",
            vec![Effect::AttackInstance {
                effects: [BattleRow::Back, BattleRow::Front]
                    .map(|row| Effect::WithTargets {
                        selection: TargetSelection {
                            area: TargetArea::Slot { row, slot: 0 },
                            ..TargetSelection::new(TargetSide::Opposing)
                        },
                        effects: vec![damage(70., Target::ContextTarget)],
                    })
                    .into(),
            }],
        )];
        let result = simulate(&s, 42).unwrap();
        close(state(&result, HOLDER).hp, hp);
        close(state(&result, ALLY).hp, 965.);
    }
}
