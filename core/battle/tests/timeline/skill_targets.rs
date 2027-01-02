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
            vec![Effect::RequestAttackInsert {
                action: "inspect".into(),
            }],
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
