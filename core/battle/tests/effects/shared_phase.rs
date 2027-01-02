//! 共享进度、插入切换和可选的独立倒计时。
use crate::common::{action, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    model::*,
    modifiers::{ModifierDefinition, StackMode},
};

fn scene() -> Scenario {
    let mut attacker = unit(UnitId(1), 200.);
    attacker.actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    let mut s = scenario(
        vec![unit(UnitId(0), 1.)],
        vec![vec![attacker, unit(UnitId(2), 1.)]],
    );
    for id in ["count", "active"] {
        s.mechanics.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceGlobal,
                max_stacks: 3,
                lifetime: None,
                properties: vec![],
            },
        );
    }
    s.mechanics.shared_phases.insert(
        "shared".into(),
        SharedPhase {
            enemy: true,
            gain: BattleEvent::AfterAttack,
            threshold: 2,
            exit: Some(BattleEvent::Break),
            speed: Some(125.),
            priority: InsertAbilityPriority::EnemyChangeState,
            progress: "count".into(),
            active: "active".into(),
        },
    );
    for id in [UnitId(1), UnitId(2)] {
        s.mechanics.phase_members.insert(id, vec!["shared".into()]);
    }
    s
}
#[test]
fn counts_each_attack_once_then_expires_once() {
    for (av, mark) in [
        (51., "count"),
        (101., "active"),
        (151., "active"),
        (181., ""),
    ] {
        let mut s = scene();
        s.max_av = av;
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let marks = &state(&r, id).modifiers;
            assert_eq!(marks.first().map_or("", |m| m.id.as_str()), mark, "av={av}");
            assert_eq!(marks.len(), usize::from(!mark.is_empty()));
            if mark == "count" {
                assert_eq!(marks[0].stacks, 1);
            }
        }
    }
}
#[test]
fn countdown_survives_the_attacker() {
    for av in [170., 181.] {
        let mut s = scene();
        s.max_av = av;
        s.allies[0].stats.speed = 80.;
        s.allies[0].actions = vec![action("kill", vec![damage(5., Target::EnemyLowestHp)])];
        s.waves[0][0].initial_hp = 1.;
        let r = simulate(&s, 0).unwrap();
        assert!(!state(&r, UnitId(1)).alive);
        assert_eq!(state(&r, UnitId(2)).modifiers.len(), usize::from(av < 180.));
    }
}

#[test]
fn break_ends_only_the_affected_members_phase() {
    for all in [false, true] {
        let mut s = scene();
        s.max_av = 140.;
        s.allies[0].stats.speed = 80.;
        s.mechanics.shared_phases.get_mut("shared").unwrap().speed = None;
        for u in [UnitId(1), UnitId(2)] {
            s.mechanics.toughness.insert(u, 10.);
            s.mechanics.max_toughness.insert(u, 10.);
        }
        for unit in &mut s.waves[0] {
            unit.stats.toughness_broken = false;
        }
        s.waves[0][0].initial_hp = 50.;
        s.allies[0].actions = vec![action(
            "break",
            vec![Effect::Toughness {
                amount: 10.,
                target: if all {
                    Target::AllEnemies
                } else {
                    Target::EnemyLowestHp
                },
            }],
        )];
        let r = simulate(&s, 0).unwrap();
        assert!(
            state(&r, UnitId(1)).modifiers.is_empty(),
            "{:?}",
            state(&r, UnitId(1))
        );
        assert_eq!(state(&r, UnitId(2)).modifiers.len(), usize::from(!all));
    }
}

#[test]
fn progress_tracks_the_total_across_stack_modes() {
    let mut s = scene();
    s.max_av = 101.;
    s.mechanics
        .shared_phases
        .get_mut("shared")
        .unwrap()
        .threshold = 3;
    for mode in [StackMode::AddBySource, StackMode::Independent] {
        s.mechanics
            .modifier_definitions
            .get_mut("count")
            .unwrap()
            .stack_mode = mode;
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let marks = &state(&r, id).modifiers;
            assert_eq!(marks.len(), 1);
            assert_eq!(marks[0].stacks, 2);
        }
    }
}

#[test]
fn members_count_their_own_entry_events() {
    let mut s = scene();
    s.max_av = 40.;
    s.mechanics.shared_phases.get_mut("shared").unwrap().gain = BattleEvent::EnemyEntered;
    let r = simulate(&s, 0).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        let marks = &state(&r, id).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].id, "active");
    }
}

#[test]
fn sole_member_rejoins_with_only_the_current_progress() {
    for gain in [BattleEvent::AfterAttack, BattleEvent::Revive] {
        let mut s = scene();
        s.max_av = 140.;
        s.mechanics.phase_members.remove(&UnitId(2));
        s.mechanics.shared_phases.get_mut("shared").unwrap().gain = gain;
        s.waves[0][0].initial_hp = 1.;
        s.waves[0][0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 0.,
        });
        s.allies[0].stats.speed = 80.;
        s.allies[0].actions = vec![action("kill", vec![damage(5., Target::EnemyLowestHp)])];
        let r = simulate(&s, 0).unwrap();
        let unit = state(&r, UnitId(1));
        assert!(unit.alive);
        assert_eq!(unit.revivals_left, 0);
        if gain == BattleEvent::Revive {
            assert_eq!(unit.modifiers.len(), 1);
            assert_eq!(unit.modifiers[0].id, "count");
            assert_eq!(unit.modifiers[0].stacks, 1);
        } else {
            assert!(unit.modifiers.is_empty());
        }
    }
}

#[test]
fn progress_must_represent_the_full_threshold() {
    let mut s = scene();
    s.mechanics
        .modifier_definitions
        .get_mut("count")
        .unwrap()
        .max_stacks = 1;
    let error = simulate(&s, 0).err().unwrap();
    assert!(
        error.contains("progress count cannot represent threshold 2"),
        "{error}"
    );
}

#[test]
fn phase_marks_refresh_speed_on_entry_and_expiration() {
    use battle_core::{
        expression::Expression,
        modifiers::{Property, PropertyChange},
    };
    let mut s = scene();
    s.mechanics.base_speed.insert(UnitId(1), 200.);
    s.mechanics.base_speed.insert(UnitId(2), 1.);
    s.mechanics
        .modifier_definitions
        .get_mut("active")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::SpeedAddedRatio,
            value: Expression::Constant { value: 0.3 },
        });
    for (av, speed) in [(51., 200.), (101., 260.), (181., 200.)] {
        s.max_av = av;
        let r = simulate(&s, 0).unwrap();
        crate::common::close(state(&r, UnitId(1)).speed, speed);
    }
}

fn switch(active: bool) -> Effect {
    Effect::SetSharedPhase {
        key: "shared".into(),
        active,
    }
}

fn observe(s: &mut Scenario, owner: UnitId, event: BattleEvent, key: &str, amount: f64) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        action: Some(key.into()),
        ..Trigger::new(
            owner,
            event,
            vec![Effect::RegenerateEnergy {
                amount: battle_core::expression::Expression::Constant { value: amount },
                target: Target::EventTarget,
            }],
        )
    });
}

/// 无计时轴的阶段可与排期事件同名，两者的控制效果分别定位。
#[test]
fn phase_and_scheduled_event_share_a_label_but_keep_distinct_state() {
    let mut s = scene();
    s.max_av = 60.;
    s.mechanics.shared_phases.get_mut("shared").unwrap().speed = None;
    s.mechanics.scheduled_events.push(ScheduledEvent {
        id: "shared".into(),
        speed: 100.,
        enemy: true,
        effects: vec![switch(false)],
    });
    s.waves[0][0].actions[0].effects = vec![
        switch(true),
        Effect::ScheduleEvent {
            id: "shared".into(),
            delay: Some(0.),
        },
    ];
    let member = UnitId(2);
    observe(
        &mut s,
        member,
        BattleEvent::SharedPhaseEntered,
        "shared",
        1.,
    );
    observe(
        &mut s,
        member,
        BattleEvent::SharedPhaseExited,
        "shared",
        10.,
    );
    let r = simulate(&s, 2).unwrap();
    assert_eq!(state(&r, member).energy, 11.);
    assert!(state(&r, member).modifiers.is_empty());
}

#[test]
fn transitions_notify_the_affected_members_using_the_phase_key() {
    for (av, expect) in [(51., 0.), (101., 1.), (181., 11.)] {
        let mut s = scene();
        s.max_av = av;
        let owner = UnitId(2);
        observe(&mut s, owner, BattleEvent::SharedPhaseEntered, "shared", 1.);
        observe(&mut s, owner, BattleEvent::SharedPhaseEntered, "wrong", 30.);
        observe(&mut s, owner, BattleEvent::SharedPhaseExited, "shared", 10.);
        let r = simulate(&s, 2).unwrap();
        assert_eq!(state(&r, owner).energy, expect);
    }
}

#[test]
fn explicit_exit_clears_progress_and_cancels_the_queued_activation() {
    for threshold in [1, 3] {
        let mut s = scene();
        s.max_av = 55.;
        s.mechanics
            .shared_phases
            .get_mut("shared")
            .unwrap()
            .threshold = threshold;
        s.waves[0][0].actions[0]
            .effects
            .extend([Effect::AttackFinish, switch(false)]);
        observe(
            &mut s,
            UnitId(2),
            BattleEvent::SharedPhaseEntered,
            "shared",
            10.,
        );
        let r = simulate(&s, 1).unwrap();
        for uid in [UnitId(1), UnitId(2)] {
            assert!(state(&r, uid).modifiers.is_empty())
        }
        assert_eq!(state(&r, UnitId(2)).energy, 0.);
    }
}

#[test]
fn starting_an_active_phase_refreshes_its_clock_without_duplicate_entry() {
    for (av, active) in [(129., true), (151., false)] {
        let mut s = scene();
        s.max_av = av;
        s.allies[0].stats.speed = 150.;
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![switch(true)],
        ));
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(0).into()),
            uses: 1,
            ..Trigger::new(UnitId(1), BattleEvent::TurnEnd, vec![switch(true)])
        });
        observe(
            &mut s,
            UnitId(2),
            BattleEvent::SharedPhaseEntered,
            "shared",
            2.,
        );
        let r = simulate(&s, 3).unwrap();
        let holder = state(&r, UnitId(2));
        assert_eq!(holder.energy, 2.);
        assert_eq!(holder.modifiers.iter().any(|m| m.id == "active"), active);
    }
}

#[test]
fn invalid_phase_name_fails_at_execution() {
    let mut s = scene();
    s.waves[0][0].actions = vec![action(
        "unknown",
        vec![Effect::SetSharedPhase {
            key: "unknown".into(),
            active: true,
        }],
    )];
    assert!(simulate(&s, 0)
        .unwrap_err()
        .contains("unknown shared phase"));
}

#[test]
fn member_notification_observes_the_complete_group_and_break_emits_only_one_exit() {
    let mut s = scene();
    s.max_av = 181.;
    s.allies[0].stats.speed = 80.;
    s.allies[0].actions = vec![action(
        "break",
        vec![Effect::Toughness {
            amount: 10.,
            target: Target::EnemyLowestHp,
        }],
    )];
    s.waves[0][0].initial_hp = 100.;
    for unit in &mut s.waves[0] {
        unit.stats.toughness_broken = false;
        s.mechanics.toughness.insert(unit.id, 10.);
        s.mechanics.max_toughness.insert(unit.id, 10.);
    }
    let peers = Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: "active".into(),
                target: Target::ContextTarget,
            },
            then_effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(UnitId(1), BattleEvent::SharedPhaseEntered, vec![peers])
    });
    observe(
        &mut s,
        UnitId(1),
        BattleEvent::SharedPhaseExited,
        "shared",
        10.,
    );
    observe(
        &mut s,
        UnitId(2),
        BattleEvent::SharedPhaseExited,
        "shared",
        20.,
    );
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, UnitId(1)).energy, 11.);
    assert_eq!(state(&r, UnitId(2)).energy, 20.);
}

fn threshold(n: u32) -> Effect {
    Effect::SetSharedPhaseThreshold {
        key: "shared".into(),
        threshold: n,
    }
}
#[test]
fn threshold_change_rechecks_current_count_and_can_cancel_pending_activation() {
    for (changes, expected) in [
        (vec![threshold(1)], "active"),
        (vec![threshold(1), threshold(3)], "count"),
    ] {
        let mut s = scene();
        s.max_av = 51.;
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(1).into()),
            ..Trigger::new(UnitId(1), BattleEvent::ActionEnd, changes)
        });
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let marks = &state(&r, id).modifiers;
            assert_eq!(marks.len(), 1);
            assert_eq!(marks[0].id, expected);
            assert_eq!(marks[0].stacks, 1);
        }
    }
}
#[test]
fn buff_applied_can_raise_the_threshold_while_writing_progress() {
    for (av, expected) in [(51., "count"), (101., "active")] {
        let mut s = scene();
        s.max_av = av;
        s.mechanics
            .shared_phases
            .get_mut("shared")
            .unwrap()
            .threshold = 1;
        s.mechanics.status_rules.insert(
            "count".into(),
            StatusRule {
                kind: StatusKind::Buff,
                dispellable: false,
                chance: None,
            },
        );
        s.mechanics.register_trigger(Trigger {
            subject: Some(UnitId(1).into()),
            ..Trigger::new(UnitId(1), BattleEvent::BuffApplied, vec![threshold(2)])
        });
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let marks = &state(&r, id).modifiers;
            assert_eq!(marks.len(), 1);
            assert_eq!(marks[0].id, expected, "av={av}");
            assert_eq!(marks[0].stacks, 1);
        }
    }
}

#[test]
fn changed_threshold_survives_phase_end_and_respects_progress_capacity() {
    let mut s = scene();
    s.max_av = 151.;
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![threshold(1)],
    ));
    let r = simulate(&s, 0).unwrap();
    assert_eq!(state(&r, UnitId(1)).modifiers[0].id, "active");
    for n in [0, 4] {
        let mut s = scene();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![threshold(n)],
        ));
        assert!(simulate(&s, 0).unwrap_err().contains("threshold"));
    }
}

fn phase_with_callback(member: UnitId, event: BattleEvent, effects: Vec<Effect>) -> Scenario {
    let mut s = scene();
    s.max_av = 101.;
    s.mechanics.status_rules.insert(
        "active".into(),
        StatusRule {
            kind: StatusKind::Buff,
            dispellable: false,
            chance: None,
        },
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(member.into()),
        uses: 1,
        ..Trigger::new(member, event, effects)
    });
    for id in [UnitId(1), UnitId(2)] {
        observe(&mut s, id, BattleEvent::SharedPhaseEntered, "shared", 1.);
    }
    s
}

#[test]
fn closing_during_sync_stops_marking_and_notifying_members() {
    for (event, mode) in [
        (BattleEvent::ModifierRemoved, StackMode::ReplaceGlobal),
        (BattleEvent::ModifierRemoved, StackMode::Independent),
        (BattleEvent::BuffApplied, StackMode::ReplaceGlobal),
    ] {
        let mut s = phase_with_callback(UnitId(1), event, vec![switch(false)]);
        s.mechanics
            .modifier_definitions
            .get_mut("count")
            .unwrap()
            .stack_mode = mode;
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let member = state(&r, id);
            assert!(member.modifiers.is_empty(), "{event:?} {mode:?} {id:?}");
            assert_eq!(member.energy, 0., "{event:?} {id:?}");
        }
    }
}

#[test]
fn reentry_supersedes_pending_notifications_but_refresh_preserves_them() {
    for (event, effects, first_entries) in [
        (BattleEvent::BuffApplied, vec![switch(true)], 1.),
        (
            BattleEvent::BuffApplied,
            vec![switch(false), switch(true)],
            1.,
        ),
        (
            BattleEvent::SharedPhaseEntered,
            vec![switch(false), switch(true)],
            2.,
        ),
    ] {
        let s = phase_with_callback(UnitId(1), event, effects);
        let r = simulate(&s, 0).unwrap();
        assert_eq!(state(&r, UnitId(1)).energy, first_entries, "{event:?}");
        assert_eq!(state(&r, UnitId(2)).energy, 1., "{event:?}");
    }
}

#[test]
fn new_member_receives_one_entry_when_its_buff_reopens_the_phase() {
    let mut s = phase_with_callback(
        UnitId(2),
        BattleEvent::BuffApplied,
        vec![switch(false), switch(true)],
    );
    s.max_av = 10.;
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![
            switch(true),
            Effect::SummonEnemyAt {
                reserve: 0,
                position: EnemyPlacement::AfterCaster,
                inherit_hp: false,
                delay_ratio: 1.,
            },
        ],
    ));
    let r = simulate(&s, 0).unwrap();
    assert_eq!(state(&r, UnitId(1)).energy, 2.);
    assert_eq!(state(&r, UnitId(2)).energy, 1.);
}

fn gain_on_removal(s: &mut Scenario, subject: UnitId) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(subject.into()),
        uses: 1,
        ..Trigger::new(
            subject,
            BattleEvent::ModifierRemoved,
            vec![Effect::ConsumeHp {
                target: Target::SelfUnit,
                cost: HpCost::Max { ratio: 0.1 },
                minimum_hp: 1.,
            }],
        )
    });
}

#[test]
fn progress_gained_while_removing_active_marks_survives_the_exit() {
    for subject in [UnitId(2), UnitId(1)] {
        let mut s = scene();
        s.max_av = 51.;
        s.mechanics.shared_phases.get_mut("shared").unwrap().gain = BattleEvent::HpLost;
        s.waves[0][0].actions = vec![action("toggle", vec![switch(true), switch(false)])];
        gain_on_removal(&mut s, subject);
        for id in [UnitId(1), UnitId(2)] {
            observe(&mut s, id, BattleEvent::SharedPhaseExited, "shared", 1.);
        }
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let member = state(&r, id);
            assert_eq!(member.energy, 1., "{subject:?} {id:?}");
            assert_eq!(member.modifiers.len(), 1, "{subject:?} {id:?}");
            assert_eq!(member.modifiers[0].id, "count");
            assert_eq!(member.modifiers[0].stacks, 1);
        }
    }
}

fn shared_pool_scene(event: BattleEvent, owner_cost: f64) -> Scenario {
    let mut s = scene();
    s.max_av = 10.;
    let owner = UnitId(1);
    let part = UnitId(2);
    s.mechanics.enemy_reserves.insert(part, owner);
    s.mechanics.shared_hp_reserves.insert(part);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger::new(
        owner,
        event,
        vec![
            Effect::SummonEnemyAt {
                reserve: 0,
                position: EnemyPlacement::First,
                inherit_hp: false,
                delay_ratio: 1.,
            },
            switch(true),
            Effect::ConsumeHp {
                target: Target::SelfUnit,
                cost: HpCost::Max { ratio: owner_cost },
                minimum_hp: 0.,
            },
        ],
    ));
    for id in [owner, part] {
        observe(&mut s, id, BattleEvent::SharedPhaseExited, "shared", 1.);
    }
    s
}

#[test]
fn reviving_the_pool_removes_stale_phase_marks_from_each_member() {
    for both in [true, false] {
        let mut s = shared_pool_scene(BattleEvent::BattleStart, 1.);
        if !both {
            s.mechanics.phase_members.remove(&UnitId(1));
        }
        let r = simulate(&s, 1).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let member = state(&r, id);
            assert_eq!(member.hp, 500.);
            assert!(
                member.modifiers.is_empty(),
                "{both} {id:?} {:?}",
                member.modifiers
            );
            assert_eq!(member.energy, if both || id == UnitId(2) { 1. } else { 0. });
        }
    }
}

#[test]
fn reviving_the_pool_counts_one_event_and_keeps_progress_from_removal() {
    for gain in [BattleEvent::Revive, BattleEvent::HpLost] {
        let mut s = shared_pool_scene(BattleEvent::BattleStart, 1.);
        s.mechanics.shared_phases.get_mut("shared").unwrap().gain = gain;
        if gain == BattleEvent::HpLost {
            gain_on_removal(&mut s, UnitId(1));
        }
        let r = simulate(&s, 1).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let member = state(&r, id);
            assert_eq!(member.energy, 1.);
            assert_eq!(member.modifiers.len(), 1, "{gain:?} {id:?}");
            assert_eq!(member.modifiers[0].id, "count");
            assert_eq!(member.modifiers[0].stacks, 1);
        }
    }
}

#[test]
fn reopening_on_the_owners_exit_supersedes_the_parts_pending_exit() {
    let mut s = shared_pool_scene(BattleEvent::BattleStart, 1.);
    observe(
        &mut s,
        UnitId(2),
        BattleEvent::SharedPhaseEntered,
        "shared",
        10.,
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        uses: 1,
        ..Trigger::new(
            UnitId(1),
            BattleEvent::SharedPhaseExited,
            vec![switch(true)],
        )
    });
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, UnitId(1)).energy, 1.);
    // 首次开启与再次进入各一次，旧的退出通知已撤销。
    assert_eq!(state(&r, UnitId(2)).energy, 20.);
    for id in [UnitId(1), UnitId(2)] {
        let marks = &state(&r, id).modifiers;
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].id, "active");
    }
}

#[test]
fn reviving_a_part_preserves_its_owners_early_exit() {
    let owner = UnitId(1);
    let part = UnitId(2);
    // 等首批敌人的入场同步结束，再让主体提前退出。
    let mut s = shared_pool_scene(BattleEvent::WaveStart, 0.1);
    s.mechanics.shared_phases.get_mut("shared").unwrap().exit = Some(BattleEvent::HpLost);
    s.waves[0][1].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger {
        subject: Some(owner.into()),
        uses: 1,
        ..Trigger::new(
            part,
            BattleEvent::SharedPhaseExited,
            vec![Effect::ForceDefeatSelf],
        )
    });
    let r = simulate(&s, 1).unwrap();
    let owner = state(&r, owner);
    let part = state(&r, part);
    assert_eq!(owner.energy, 1.);
    assert!(owner.modifiers.is_empty());
    assert_eq!(part.revivals_left, 0);
    assert_eq!(part.hp, 900.);
    assert_eq!(part.energy, 0.);
    assert_eq!(part.modifiers.len(), 1);
    assert_eq!(part.modifiers[0].id, "active");
}

#[test]
fn resetting_progress_in_a_buff_callback_clears_every_member() {
    let mut s = scene();
    s.max_av = 51.;
    s.mechanics.status_rules.insert(
        "count".into(),
        StatusRule {
            kind: StatusKind::Buff,
            dispellable: false,
            chance: None,
        },
    );
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(UnitId(1), BattleEvent::BuffApplied, vec![switch(false)])
    });
    let r = simulate(&s, 0).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        assert!(state(&r, id).modifiers.is_empty(), "{id:?}");
    }
}

#[test]
fn next_qualifying_attack_can_request_a_phase_again_after_wave_change() {
    for n in [1, 2] {
        for trigger_again in [false, true] {
            // 第一波清场的一击恰好集满进度。下一波开场时仍应停留在进度状态。
            let mut s = scene();
            let phase = s.mechanics.shared_phases.get_mut("shared").unwrap();
            phase.enemy = false;
            phase.threshold = n;
            phase.speed = None;
            let lead = UnitId(0);
            s.mechanics.phase_members.clear();
            s.mechanics
                .phase_members
                .insert(lead, vec!["shared".into()]);
            s.allies[0].stats.speed = 200.;
            s.allies[0].actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
            s.waves = vec![vec![unit(UnitId(1), 1.)], vec![unit(UnitId(2), 1.)]];
            s.waves[0][0].initial_hp = f64::from(n);
            s.max_av = f64::from(n) * 50. + if trigger_again { 51. } else { 1. };
            let r = simulate(&s, 42).unwrap();
            let marks = &state(&r, lead).modifiers;
            assert_eq!(
                state(&r, UnitId(2)).hp,
                if trigger_again { 999. } else { 1000. }
            );
            assert_eq!(marks.len(), 1);
            if trigger_again {
                assert_eq!(marks[0].id, "active");
            } else {
                assert_eq!(marks[0].id, "count");
                assert_eq!(marks[0].stacks, n);
            }
        }
    }
}

#[test]
fn all_members_exiting_on_clear_allows_the_first_gain_of_the_next_wave() {
    let lead = UnitId(0);
    for threshold in [1, 2] {
        for av in [101., 201.] {
            let mut s = scene();
            let phase = s.mechanics.shared_phases.get_mut("shared").unwrap();
            phase.enemy = false;
            phase.threshold = threshold;
            phase.gain = BattleEvent::AttackStart;
            phase.speed = Some(20.);
            phase.exit = Some(BattleEvent::AfterAttack);
            s.mechanics.phase_members = [(lead, vec!["shared".into()])].into();
            s.allies[0].stats.speed = 100.;
            s.allies[0].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
            s.waves = vec![vec![unit(UnitId(1), 1.)], vec![unit(UnitId(2), 1.)]];
            s.waves[0][0].initial_hp = 5.;
            s.max_av = av;
            // 首次施放时仍在阶段内。清场前最后一名成员已收到退出通知。
            s.mechanics.register_trigger(Trigger::new(
                lead,
                BattleEvent::BattleStart,
                vec![switch(true)],
            ));
            observe(&mut s, lead, BattleEvent::SharedPhaseEntered, "shared", 1.);
            observe(&mut s, lead, BattleEvent::SharedPhaseExited, "shared", 10.);
            let r = simulate(&s, 42).unwrap();
            let owner = state(&r, lead);
            if av < 200. {
                assert!(owner.modifiers.is_empty());
                assert_eq!(owner.energy, 11.);
            } else {
                let entered = threshold == 1;
                assert_eq!(owner.modifiers.len(), 1);
                assert_eq!(
                    owner.modifiers[0].id,
                    if entered { "active" } else { "count" }
                );
                assert_eq!(owner.energy, if entered { 12. } else { 11. });
            }
        }
    }
}
