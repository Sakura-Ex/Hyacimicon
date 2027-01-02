//! 阵位与生命在两次选人之间发生变化，记录实际遍历的实例序列。
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::{Expression as E, FieldValue},
    model::*,
};

const CASTER: UnitId = UnitId(0);
const OBSERVER: UnitId = UnitId(1);
const CENTER: UnitId = UnitId(3);
fn write(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
fn append(key: &str) -> Effect {
    write(
        key,
        E::Add {
            left: E::Multiply {
                left: E::Variable { key: key.into() }.into(),
                right: E::Constant { value: 10. }.into(),
            }
            .into(),
            right: E::Instance {
                target: Target::ContextTarget,
            }
            .into(),
        },
    )
}
fn selection(area: TargetArea) -> TargetSelection {
    TargetSelection {
        area,
        ..TargetSelection::new(TargetSide::Opposing)
    }
}
fn group(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: selection(area),
        effects,
    }
}
fn capture() -> Effect {
    Effect::CaptureSkillTargets {
        selection: selection(TargetArea::Blast),
        trigger: Some(Target::AbilityTarget),
        flags: 5,
    }
}
fn scene(effects: Vec<Effect>) -> Scenario {
    let mut caster = unit(CASTER, 200.);
    caster.actions = vec![action("spread", effects)];
    let mut s = scenario(
        vec![caster, unit(OBSERVER, 1.)],
        vec![(2..=5).map(|n| unit(UnitId(n), 1.)).collect()],
    );
    s.waves[0][1].initial_hp = 100.;
    s.mechanics.enemy_reserves.insert(UnitId(5), CENTER);
    s.mechanics.queue_capacity = Some(3);
    s.mechanics.register_trigger(Trigger {
        subject: Some(UnitId(2).into()),
        ..Trigger::new(
            CENTER,
            BattleEvent::EnemyDefeated,
            vec![Effect::SummonEnemyAt {
                reserve: 0,
                position: EnemyPlacement::Vacated,
                inherit_hp: false,
                delay_ratio: 0.5,
            }],
        )
    });
    s.max_av = 51.;
    for (owner, keys) in [
        (CASTER, vec!["initial", "saved", "fresh"]),
        (OBSERVER, vec!["insert"]),
    ] {
        s.mechanics
            .dynamic_values
            .insert(owner, keys.into_iter().map(|k| (k.into(), 0.)).collect());
    }
    s
}
fn remove_left() -> Effect {
    group(
        TargetArea::Slot {
            row: BattleRow::Front,
            slot: 0,
        },
        vec![damage(1000., Target::ContextTarget)],
    )
}
fn stored(r: &BattleResult, owner: UnitId, key: &str) -> f64 {
    state(r, owner).dynamic_values[&key.into()]
}

#[test]
fn frozen_blast_skips_the_dead_neighbor_and_only_reselection_accepts_the_replacement() {
    let mut s = scene(vec![
        capture(),
        group(TargetArea::SkillTargets, vec![append("initial")]),
        remove_left(),
        group(TargetArea::SkillTargets, vec![append("saved")]),
        write(
            "size",
            E::Field {
                field: FieldValue::SkillTargetCount,
            },
        ),
        capture(),
        group(TargetArea::SkillTargets, vec![append("fresh")]),
    ]);
    s.mechanics.register_trigger(Trigger {
        subject: Some(CASTER.into()),
        ..Trigger::new(
            OBSERVER,
            BattleEvent::AttackCompleted,
            vec![Effect::Conditional {
                condition: Condition::SkillHasFlags { mask: 4 },
                then_effects: vec![
                    write(
                        "trigger",
                        E::Instance {
                            target: Target::SkillTrigger,
                        },
                    ),
                    write(
                        "primary",
                        E::Instance {
                            target: Target::SkillPrimary,
                        },
                    ),
                    write(
                        "attacker",
                        E::Instance {
                            target: Target::SkillAttacker,
                        },
                    ),
                    write(
                        "flags",
                        E::Field {
                            field: FieldValue::SkillFlags,
                        },
                    ),
                    write(
                        "skill",
                        E::Field {
                            field: FieldValue::SkillAttackId,
                        },
                    ),
                    write(
                        "attack",
                        E::Event {
                            field: EventValue::AttackId,
                        },
                    ),
                ],
                else_effects: vec![],
            }],
        )
    });
    let r = simulate(&s, 53).unwrap();
    for (key, expected) in [
        ("initial", 435.),
        ("size", 3.),
        ("saved", 45.),
        ("fresh", 465.),
    ] {
        close(stored(&r, CASTER, key), expected);
    }
    for (key, expected) in [
        ("trigger", 4.),
        ("primary", 4.),
        ("attacker", 1.),
        ("flags", 5.),
        ("skill", 1.),
        ("attack", 1.),
    ] {
        close(stored(&r, OBSERVER, key), expected);
    }
}

#[test]
fn the_first_hit_already_carries_both_ordered_neighbors_into_the_queue() {
    let mut s = scene(vec![
        group(TargetArea::Blast, vec![damage(3., Target::ContextTarget)]),
        Effect::ResolveAttackInserts,
        group(TargetArea::SkillTargets, vec![append("saved")]),
    ]);
    s.allies[1].actions.push(Action::insert_effects(
        "inspect",
        vec![
            group(TargetArea::InsertTargets, vec![append("insert")]),
            write(
                "source",
                E::Instance {
                    target: Target::InsertAttacker,
                },
            ),
            write(
                "id",
                E::Field {
                    field: FieldValue::InsertAttackId,
                },
            ),
        ],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(CASTER.into()),
        uses: 1,
        ..Trigger::new(
            OBSERVER,
            BattleEvent::Hit,
            vec![Effect::request_attack_insert("inspect")],
        )
    });
    let r = simulate(&s, 53).unwrap();
    close(stored(&r, CASTER, "saved"), 435.);
    close(stored(&r, OBSERVER, "insert"), 435.);
    close(stored(&r, OBSERVER, "source"), 1.);
    close(stored(&r, OBSERVER, "id"), 1.);
}

#[test]
fn seeded_draws_filter_the_original_lives_without_resampling_the_formation() {
    let random = TargetSelection {
        order: TargetOrder::Random,
        count: Some(1),
        ..selection(TargetArea::SkillTargets)
    };
    let s = scene(vec![
        capture(),
        remove_left(),
        Effect::WithTargets {
            selection: random,
            effects: vec![append("saved")],
        },
    ]);
    let mut seen = [false; 2];
    for seed in 0..24 {
        let r = simulate(&s, seed).unwrap();
        let draw = stored(&r, CASTER, "saved");
        close(draw, stored(&simulate(&s, seed).unwrap(), CASTER, "saved"));
        assert!([4., 5.].contains(&draw));
        seen[(draw as usize) - 4] = true;
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn friendly_snapshot_allows_a_fresh_exclusion_of_the_caster() {
    let allies = TargetSelection::new(TargetSide::Friendly);
    let s = scene(vec![
        Effect::CaptureSkillTargets {
            selection: allies,
            trigger: None,
            flags: 0,
        },
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::SkillTargets,
                exclude_self: true,
                ..allies
            },
            effects: vec![append("saved")],
        },
        write(
            "size",
            E::Field {
                field: FieldValue::SkillTargetCount,
            },
        ),
    ]);
    let r = simulate(&s, 0).unwrap();
    close(stored(&r, CASTER, "saved"), 2.);
    close(stored(&r, CASTER, "size"), 2.);
}

#[test]
fn an_immediate_revival_requires_a_new_selection_before_it_can_be_included() {
    let mut s = scene(vec![
        capture(),
        remove_left(),
        group(TargetArea::SkillTargets, vec![append("saved")]),
        group(TargetArea::Blast, vec![append("fresh")]),
    ]);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let r = simulate(&s, 13).unwrap();
    close(state(&r, UnitId(2)).hp, 500.);
    close(stored(&r, CASTER, "saved"), 45.);
    close(stored(&r, CASTER, "fresh"), 435.);
}

#[test]
fn a_direct_area_hit_saves_its_recipients_without_a_separate_selector() {
    let s = scene(vec![
        write(
            "center",
            E::Instance {
                target: Target::AbilityTarget,
            },
        ),
        damage(1., Target::AllEnemies),
        group(TargetArea::SkillTargets, vec![append("saved")]),
    ]);
    let r = simulate(&s, 6).unwrap();
    // 群攻同样在起手时绑定默认中心。快照先列中心，再列阵位两侧。
    close(stored(&r, CASTER, "center"), 4.);
    close(stored(&r, CASTER, "saved"), 435.);
}

#[test]
fn preselection_is_visible_before_use_and_explicit_capture_replaces_it() {
    for preselect in [false, true] {
        let count = E::Field {
            field: FieldValue::SkillTargetCount,
        };
        let mut s = scene(vec![
            capture(),
            write("body", count.clone()),
            Effect::CaptureSkillTargets {
                selection: selection(TargetArea::Primary),
                trigger: None,
                flags: 0,
            },
        ]);
        s.allies[0].actions[0].preselection = preselect.then(|| selection(TargetArea::Blast));
        s.mechanics.register_trigger(Trigger::new(
            CASTER,
            BattleEvent::BeforeSkillUse,
            vec![
                write("before", count.clone()),
                group(TargetArea::SkillTargets, vec![append("initial")]),
            ],
        ));
        s.mechanics.register_trigger(Trigger::new(
            CASTER,
            BattleEvent::ActionEnd,
            vec![write("after", count)],
        ));
        let r = simulate(&s, 53).unwrap();
        close(
            stored(&r, CASTER, "before"),
            if preselect { 3. } else { 1. },
        );
        close(
            stored(&r, CASTER, "initial"),
            if preselect { 435. } else { 4. },
        );
        close(stored(&r, CASTER, "body"), 3.);
        close(stored(&r, CASTER, "after"), 1.);
    }
}

#[test]
fn stable_keys_break_ties_before_formation_and_truncation() {
    use TargetSortKey::*;
    let mut s = scene(vec![]);
    s.mechanics.triggers.clear();
    s.mechanics.enemy_reserves.clear();
    s.mechanics.queue_capacity = Some(5);
    s.waves[0].push(unit(UnitId(6), 1.));
    war_buff(&mut s, "mark", &[]);
    for (u, (hp, level, stacks)) in s.waves[0].iter_mut().zip([
        (900., 90, 1),
        (400., 90, 2),
        (500., 40, 2),
        (500., 60, 2),
        (500., 60, 2),
    ]) {
        u.initial_hp = hp;
        u.stats.level = level;
        s.mechanics.register_trigger(Trigger::new(
            u.id,
            BattleEvent::BattleStart,
            vec![Effect::ApplyModifier {
                id: "mark".into(),
                target: Target::SelfUnit,
                stacks: E::Constant {
                    value: stacks as f64,
                },
                options: Default::default(),
            }],
        ));
    }
    s.mechanics
        .target_orders
        .insert(1, vec![MostStacks("mark".into()), HighestHp, HighestLevel]);
    for (count, expected) in [(None, 67543.), (Some(1), 6.)] {
        s.allies[0].actions[0].effects = vec![Effect::WithTargets {
            selection: TargetSelection {
                order: TargetOrder::Stable(1),
                count,
                ..selection(TargetArea::All)
            },
            effects: vec![append("initial")],
        }];
        let r = simulate(&s, 53).unwrap();
        close(stored(&r, CASTER, "initial"), expected);
    }
}

#[test]
fn a_slot_excluding_the_center_keeps_the_original_primary() {
    let slot = selection(TargetArea::Slot {
        row: BattleRow::Front,
        slot: 0,
    });
    let mut s = scene(vec![
        write(
            "current",
            E::Instance {
                target: Target::AbilityTarget,
            },
        ),
        write(
            "original",
            E::Instance {
                target: Target::SkillPrimary,
            },
        ),
        write(
            "count",
            E::Field {
                field: FieldValue::SkillTargetCount,
            },
        ),
        group(TargetArea::SkillTargets, vec![append("saved")]),
        Effect::CaptureSkillTargets {
            selection: slot,
            trigger: None,
            flags: 0,
        },
        write(
            "again",
            E::Instance {
                target: Target::SkillPrimary,
            },
        ),
    ]);
    s.allies[0].actions[0].preselection = Some(slot);
    let r = simulate(&s, 6).unwrap();
    for key in ["current", "original", "again"] {
        close(stored(&r, CASTER, key), 4.);
    }
    close(stored(&r, CASTER, "count"), 1.);
    close(stored(&r, CASTER, "saved"), 3.);
}

#[test]
fn trigger_and_primary_skip_the_replacement_life() {
    for target in [Target::SkillPrimary, Target::SkillTrigger] {
        let mut s = scene(vec![
            capture(),
            damage(500., Target::AbilityTarget),
            damage(7., target),
        ]);
        s.waves[0][1].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let r = simulate(&s, 6).unwrap();
        close(state(&r, CENTER).hp, 500.);
    }
}

fn with_revival(effects: Vec<Effect>) -> Scenario {
    let mut s = scene(effects);
    s.waves[0][1].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s
}
#[test]
fn lazy_selection_cannot_rebind_the_original_center_after_revival() {
    for area in [
        TargetArea::All,
        TargetArea::Blast,
        TargetArea::Slot {
            row: BattleRow::Front,
            slot: 0,
        },
    ] {
        let s = with_revival(vec![
            damage(500., Target::AbilityTarget),
            group(area, vec![append("fresh")]),
            damage(7., Target::SkillPrimary),
            group(TargetArea::SkillTargets, vec![append("saved")]),
        ]);
        let r = simulate(&s, 6).unwrap();
        close(state(&r, CENTER).hp, 500.);
        close(
            stored(&r, CASTER, "saved"),
            if area == TargetArea::All || area == TargetArea::Blast {
                35.
            } else {
                3.
            },
        );
    }
}

#[test]
fn late_attack_inserts_use_the_same_life_for_center_and_list() {
    for event in [BattleEvent::Hit, BattleEvent::AttackCompleted] {
        for pre in [None, Some(selection(TargetArea::Primary))] {
            let mut s = with_revival(vec![
                damage(500., Target::AbilityTarget),
                Effect::ResolveAttackInserts,
            ]);
            s.allies[0].actions[0].preselection = pre;
            s.allies[1].actions.push(Action::insert_effects(
                "reply",
                vec![
                    write("insert", E::Constant { value: 1. }),
                    damage(11., Target::InsertPrimary),
                    group(
                        TargetArea::InsertTargets,
                        vec![damage(7., Target::ContextTarget)],
                    ),
                ],
            ));
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                action: Some("spread".into()),
                ..Trigger::new(
                    OBSERVER,
                    event,
                    vec![Effect::request_attack_insert("reply")],
                )
            });
            let r = simulate(&s, 6).unwrap();
            close(stored(&r, OBSERVER, "insert"), 1.);
            close(state(&r, CENTER).hp, 500.);
        }
    }
}

#[test]
fn explicit_recapture_can_bind_a_new_life() {
    let s = with_revival(vec![
        damage(500., Target::AbilityTarget),
        capture(),
        damage(7., Target::SkillPrimary),
    ]);
    let r = simulate(&s, 6).unwrap();
    close(state(&r, CENTER).hp, 493.);
}

#[test]
fn late_insert_does_not_rebuild_a_secondary_hit_from_its_unit_id() {
    let mut s = with_revival(vec![
        write(
            "origin",
            E::Instance {
                target: Target::AbilityTarget,
            },
        ),
        damage(1000., Target::EnemyRandomUniform),
        Effect::ResolveAttackInserts,
    ]);
    for u in &mut s.waves[0] {
        u.revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
    }
    s.allies[1].actions.push(Action::insert_effects(
        "reply",
        vec![
            write("insert", E::Constant { value: 1. }),
            group(
                TargetArea::InsertTargets,
                vec![damage(7., Target::ContextTarget)],
            ),
        ],
    ));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        action: Some("spread".into()),
        ..Trigger::new(
            OBSERVER,
            BattleEvent::AttackCompleted,
            vec![Effect::request_attack_insert("reply")],
        )
    });
    let mut secondary = false;
    for seed in 0..16 {
        let r = simulate(&s, seed).unwrap();
        let first = (2..=4)
            .map(UnitId)
            .find(|&id| state(&r, id).revivals_left == 0)
            .unwrap();
        close(stored(&r, OBSERVER, "insert"), 1.);
        if (first.0 + 1) as f64 != stored(&r, CASTER, "origin") {
            secondary = true;
        }
        close(state(&r, first).hp, 500.);
    }
    assert!(secondary);
}
