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
fn setting_a_large_balance_to_one_preserves_the_exact_target() {
    use ResourceOperation::Set;
    let mut s = stage();
    let personal = Resource::Target {
        target: Target::SelfUnit,
        kind: UnitResource::Banger,
    };
    let mut effects = vec![];
    for (resource, name) in [(Resource::Punchlines, "global"), (personal, "personal")] {
        for value in [1e25, 1.] {
            effects.push(Effect::ChangeResource {
                resource: resource.clone(),
                operation: Set,
                amount: Expression::Constant { value },
                on_result: vec![record(name, ResourceChangeField::After.read())],
            });
        }
    }
    s.mechanics
        .register_trigger(Trigger::new(HOLDER, BattleEvent::BattleStart, effects));
    let result = simulate(&s, 17).unwrap();
    assert_eq!(read(&result, "global"), 1.);
    assert_eq!(read(&result, "personal"), 1.);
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

const PROMOTION: &str = "cw/status/promoted";
const SPRITE: UnitId = UnitId(3);

fn promote(target: Target, stacks: u32) -> Effect {
    Effect::AddModifier {
        id: PROMOTION.into(),
        target,
        stacks: Expression::Constant {
            value: f64::from(stacks),
        },
    }
}

fn guarded_stage(opening: Vec<Effect>) -> Scenario {
    let mut s = stage();
    s.allies[0].initial_hp = 900.;
    s.mechanics.banger_guards.insert(HOLDER, guard());
    promotion(&mut s);
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, opening));
    let balance = Expression::Field {
        field: FieldValue::Banger,
    };
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::BattleStart,
        vec![
            Effect::GainBanger { amount: 100. },
            record("before", balance.clone()),
        ],
    ));
    for event in [BattleEvent::ModifierRemoved, BattleEvent::MemospriteExit] {
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            event,
            vec![record("after", balance.clone())],
        ));
    }
    s.waves[0][0].actions = vec![action("hit", vec![damage(600., Target::EnemyLowestHp)])];
    s
}

fn check_guard(s: &Scenario, after: Option<f64>, hp: f64) -> BattleResult {
    let r = simulate(s, 42).unwrap();
    close(read(&r, "before"), 80.);
    let observed = state(&r, HOLDER).dynamic_values.get(&"after".into());
    assert_eq!(observed.copied(), after);
    // 40 点好活可抵挡 200。保留升格时可抵挡本次伤害的一半。
    close(state(&r, HOLDER).hp, hp);
    r
}

fn sprite_promotion(mode: StatusLinkMode) -> Scenario {
    linked_promotion(mode, Target::OwnedMemosprite)
}

fn linked_promotion(mode: StatusLinkMode, target: Target) -> Scenario {
    let mut s = guarded_stage(vec![
        Effect::SummonMemosprite { id: SPRITE },
        promote(target, 1),
    ]);
    s.mechanics.memosprites.push(Memosprite {
        owner: ALLY,
        unit: unit(SPRITE, 1.),
        position: BattlePosition::Beyond,
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s.mechanics
        .memosprite_status_links
        .push(MemospriteStatusLink {
            memosprite: SPRITE,
            modifier: PROMOTION.into(),
            direction: StatusLinkDirection::SpriteToOwner,
            mode,
        });
    s
}

#[test]
fn shared_promotion_removal_clamps_before_the_callback_and_hit() {
    let mut s = sprite_promotion(StatusLinkMode::Shared);
    s.mechanics.register_trigger(Trigger::new(
        ALLY,
        BattleEvent::BattleStart,
        vec![Effect::RemoveModifier {
            id: PROMOTION.into(),
            target: Target::OwnedMemosprite,
            from_any_source: true,
        }],
    ));
    let r = check_guard(&s, Some(40.), 500.);
    assert!(state(&r, ALLY).modifiers.is_empty());
}

fn check_group_promotion_change(mut s: Scenario, source: UnitId, target: Target) {
    use battle_core::modifiers::StackMode;
    let mark = s.mechanics.modifier_definitions.get_mut(PROMOTION).unwrap();
    mark.stack_mode = StackMode::ReplaceGroup(8);
    s.mechanics.register_trigger(Trigger::new(
        source,
        BattleEvent::BattleStart,
        vec![promote(target, 1)],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HOLDER,
        BattleEvent::ModifierRemoved,
        vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: PROMOTION.into(),
                target: Target::EventTarget,
            },
            then_effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::EventSource,
            }],
            else_effects: vec![],
        }],
    ));
    let r = check_guard(&s, Some(80.), 600.);
    let star = state(&r, ALLY);
    assert_eq!(star.modifiers.len(), 1);
    assert_eq!(star.modifiers[0].source, source.into());
    close(star.energy, 1.);
}

#[test]
fn local_group_promotion_keeps_the_balance_across_sources() {
    let s = guarded_stage(vec![promote(Target::SelfUnit, 1)]);
    check_group_promotion_change(s, HOLDER, Target::AllAllies);
}

#[test]
fn shared_group_promotion_keeps_the_balance_across_sources() {
    let s = sprite_promotion(StatusLinkMode::Shared);
    check_group_promotion_change(s, SPRITE, Target::SelfUnit);
}

#[test]
fn group_promotion_is_shared_before_delay_triggers_a_nested_removal() {
    use battle_core::modifiers::{Property, PropertyChange, StackMode};
    let mut s = sprite_promotion(StatusLinkMode::Shared);
    let mark = s.mechanics.modifier_definitions.get_mut(PROMOTION).unwrap();
    mark.stack_mode = StackMode::ReplaceGroup(8);
    mark.properties.push(PropertyChange {
        property: Property::DelayOnApplication,
        value: Expression::Constant { value: 0.1 },
    });
    let token = timed_status(
        &mut s,
        "token",
        StatusKind::Buff,
        2,
        &[Property::RemoveOnDelay],
        None,
        Target::OwnedMemosprite,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![token]));
    s.mechanics.register_trigger(Trigger::new(
        SPRITE,
        BattleEvent::BattleStart,
        vec![promote(Target::SelfUnit, 1)],
    ));
    // 延后先移除 token，随后才通知换源。第一次回调就应能读到新镜像。
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            ALLY,
            BattleEvent::ModifierRemoved,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: PROMOTION.into(),
                    target: Target::SelfUnit,
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        )
    });
    let r = check_guard(&s, Some(80.), 600.);
    assert_eq!(state(&r, SPRITE).modifiers.len(), 1);
    close(state(&r, ALLY).energy, 1.);
}

#[test]
fn group_promotion_transfer_checks_the_original_holder_after_linking() {
    use battle_core::modifiers::{Property, PropertyChange, StackMode};
    for (shared, balance, hp, cap) in [(true, 80., 600., 1200.), (false, 40., 500., 1000.)] {
        let mut s = linked_promotion(StatusLinkMode::Shared, Target::SelfUnit);
        if !shared {
            s.mechanics.memosprite_status_links.clear();
        }
        let mark = s.mechanics.modifier_definitions.get_mut(PROMOTION).unwrap();
        mark.stack_mode = StackMode::ReplaceGroup(8);
        mark.properties.push(PropertyChange {
            property: Property::MaxHpFlat,
            value: Expression::Constant { value: 200. },
        });
        s.mechanics.register_trigger(Trigger::new(
            ALLY,
            BattleEvent::BattleStart,
            vec![
                Effect::SetHpFraction {
                    fraction: 1.,
                    target: Target::SelfUnit,
                },
                Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                },
            ],
        ));
        s.mechanics.register_trigger(Trigger::new(
            ALLY,
            BattleEvent::EnergyGained,
            vec![Effect::TransferModifier {
                id: PROMOTION.into(),
                target: Target::OwnedMemosprite,
            }],
        ));
        let r = check_guard(&s, Some(balance), hp);
        let star = state(&r, ALLY);
        close(star.hp, cap);
        close(star.max_hp, cap);
        close(state(&r, SPRITE).max_hp, 1200.);
    }
}

#[test]
fn rejected_promotion_source_change_withdraws_the_stale_mirror() {
    use battle_core::modifiers::{Property, StackMode};
    let mut s = sprite_promotion(StatusLinkMode::Shared);
    let mark = s.mechanics.modifier_definitions.get_mut(PROMOTION).unwrap();
    mark.stack_mode = StackMode::ReplaceGlobal;
    let immunity = timed_status(
        &mut s,
        "immune",
        StatusKind::Buff,
        2,
        &[Property::Immunity(StatusKind::Buff)],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![immunity]));
    // 忆灵以自己为新来源替换原件，主人拒绝新镜像。
    s.mechanics.register_trigger(Trigger::new(
        SPRITE,
        BattleEvent::BattleStart,
        vec![promote(Target::SelfUnit, 1)],
    ));
    let r = check_guard(&s, Some(40.), 500.);
    assert_eq!(state(&r, SPRITE).modifiers[0].source, SPRITE.into());
    assert!(state(&r, ALLY).modifiers.iter().all(|m| m.id != PROMOTION));
}

#[test]
fn dismissing_the_sprite_withdraws_only_shared_promotion_before_exit() {
    for (mode, balance, hp) in [
        (StatusLinkMode::Shared, 40., 500.),
        (StatusLinkMode::Copy, 80., 600.),
    ] {
        let mut s = sprite_promotion(mode);
        s.mechanics.register_trigger(Trigger::new(
            ALLY,
            BattleEvent::BattleStart,
            vec![Effect::DismissMemosprite { id: SPRITE }],
        ));
        let r = check_guard(&s, Some(balance), hp);
        assert_eq!(
            state(&r, ALLY).modifiers.is_empty(),
            mode == StatusLinkMode::Shared
        );
    }
}

#[test]
fn paying_with_the_last_promotion_stack_clamps_before_the_callback_and_hit() {
    for (stacks, after, hp) in [(2, None, 600.), (1, Some(40.), 500.)] {
        let mut s = guarded_stage(vec![promote(Target::SelfUnit, stacks)]);
        s.max_actions = 2;
        s.allies[1].stats.speed = 300.;
        s.allies[1].actions[0].sp_cost = 1;
        let mark = s.mechanics.modifier_definitions.get_mut(PROMOTION).unwrap();
        mark.max_stacks = 2;
        mark.lifetime.as_mut().unwrap().ticks = 3;
        s.mechanics
            .skill_point_substitutes
            .insert(ALLY, PROMOTION.into());
        let r = check_guard(&s, after, hp);
        assert_eq!(state(&r, ALLY).modifiers.is_empty(), stacks == 1);
    }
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
