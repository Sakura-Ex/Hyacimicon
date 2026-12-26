mod dynamic;

use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::{Expression, TargetContextField as Field},
    model::*,
};

fn field(field: Field) -> Expression {
    Expression::TargetContext { field }
}

fn strike() -> Effect {
    Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: field(Field::RepeatFactor),
        flat: field(Field::PreviousHits),
        hits: 1,
        can_crit: false,
        target: Target::ContextTarget,
    }
}

fn scene(hits: u8, effects: Vec<Effect>, enemies: Vec<Unit>) -> Scenario {
    single_effect(
        Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant {
                value: f64::from(hits),
            },
            repeat_factor: 0.5,
            effects,
        },
        enemies,
    )
}

fn single_effect(effect: Effect, enemies: Vec<Unit>) -> Scenario {
    let mut hero = unit(UnitId(0), 100.);
    hero.actions = vec![action("strike", vec![effect])];
    let mut s = scenario(vec![hero], vec![enemies]);
    s.max_actions = 1;
    s
}

#[test]
fn reselects_after_lethal_hit_and_counts_repeats_per_instance() {
    let mut first = unit(UnitId(2), 1.);
    first.initial_hp = 9.;
    let s = scene(4, vec![strike()], vec![unit(UnitId(1), 1.), first]);
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    // 另外三段分别造成 10、5 + 1、2.5 + 2。
    close(state(&r, UnitId(1)).hp, 979.5);
}

#[test]
fn no_remaining_candidates_stops_before_another_segment() {
    let mut last = unit(UnitId(1), 1.);
    last.initial_hp = 11.;
    let s = scene(
        8,
        vec![
            strike(),
            Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            },
        ],
        vec![last],
    );
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(1)).alive);
    close(state(&r, UnitId(0)).energy, 2.);
}

#[test]
fn rejects_invalid_counts_and_decay() {
    for (hits, factor) in [(0, 1.), (1, -0.1), (2, 1.1), (2, f64::NAN)] {
        let mut s = scene(hits, vec![strike()], vec![unit(UnitId(1), 1.)]);
        let Effect::DynamicBounce { repeat_factor, .. } = &mut s.allies[0].actions[0].effects[0]
        else {
            unreachable!()
        };
        *repeat_factor = factor;
        assert!(simulate(&s, 42).unwrap_err().contains("bounce"));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn manual_first_target_then_one_recorded_draw_per_remaining_segment() {
    let mut s = scene(
        5,
        vec![
            strike(),
            Effect::DynamicToughness {
                amount: field(Field::BounceIndex),
                target: Target::ContextTarget,
            },
        ],
        vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)],
    );
    s.waves[0][0].initial_hp = 500.;
    for u in &mut s.waves[0] {
        u.stats.toughness_broken = false;
        s.mechanics.toughness.insert(u.id, 40.);
        s.mechanics.max_toughness.insert(u.id, 40.);
    }
    let r = &replay_bounces(
        &s,
        Some(UnitId(2)),
        &[UnitId(1), UnitId(2), UnitId(1), UnitId(2)],
    )
    .unwrap();
    // right 承受第 1、3、5 段，left 承受第 2、4 段，未破韧伤害乘 0.9。
    close(state(r, UnitId(2)).toughness, 31.);
    close(state(r, UnitId(1)).toughness, 34.);
    close(state(r, UnitId(2)).hp, 981.55);
    close(state(r, UnitId(1)).hp, 485.6);
}

#[cfg(feature = "diagnostics")]
/// 指定首目标时手动施放，省略时由传统召唤物在首个插入窗口后自动出手。
fn replay_bounces(
    s: &Scenario,
    first: Option<UnitId>,
    draws: &[UnitId],
) -> Result<BattleResult, String> {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
    let mut steps = vec![json!({"point":"insert","choice":{"kind":"skip"}})];
    if let Some(first) = first {
        steps.push(json!({"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike","target":first}}));
    }
    let outcomes: Vec<_> = draws
        .iter()
        .map(|target| {
            json!({
                "step":steps.len() - 1, "actor":0, "action":"strike",
                "result":{"kind":"uniform_enemy", "target":target}
            })
        })
        .collect();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1,
        "steps": steps,
        "random_outcomes": outcomes
    }))
    .unwrap();
    Ok(replay(&file, 42, &script)?.battle_result().clone())
}

fn track_target(event: BattleEvent) -> Trigger {
    Trigger {
        owner: UnitId(0).into(),
        event,
        subject: Some(UnitId(0).into()),
        action: Some("strike".into()),
        uses: 0,
        effects: vec![Effect::DynamicEnergy {
            amount: Expression::Event {
                field: EventValue::SegmentIndex,
            },
            target: Target::EventTarget,
        }],
        expires_on: None,
        duration: 0,
    }
}

fn spread(area: TargetArea, effect: Effect) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![effect],
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn bound_and_context_spreads_use_their_own_centers_and_events_report_each_bounce() {
    for (area, losses) in [
        (TargetArea::ContextSplash, [5., 15., 15., 5.]),
        (TargetArea::Splash, [10., 10., 20., 0.]),
        (TargetArea::ContextBlast, [5., 20., 20., 5.]),
        (TargetArea::Blast, [10., 20., 20., 0.]),
    ] {
        let mut s = scene(
            2,
            vec![strike(), spread(area, damage(5., Target::ContextTarget))],
            [UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
                .map(|id| unit(id, 1.))
                .to_vec(),
        );
        s.mechanics.triggers.extend([
            track_target(BattleEvent::AttackSegmentEnd),
            track_target(BattleEvent::AfterAttack),
        ]);
        let r = replay_bounces(&s, Some(UnitId(2)), &[UnitId(3)]).unwrap();
        // 固定中心两次邻位都是 a、c。逐段定位时，第二段邻位为 b、d。
        for (id, loss) in [UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
            .into_iter()
            .zip(losses)
        {
            close(state(&r, id).accumulated_hp_loss, loss);
        }
        // 第一段与攻击收尾的目标都是 b，第二段上报 c。
        close(state(&r, UnitId(2)).energy, 3.);
        close(state(&r, UnitId(3)).energy, 2.);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn random_bounce_draws_every_segment_and_blast_uses_its_own_primary_and_distance() {
    // 模拟神君的逐段随机扩散。合成数值为主目标 10、邻位 5，另设重复衰减检验嵌套取值。
    let hit = Effect::DynamicDamage {
        scale: Scale::Attack,
        ratio: Expression::Multiply {
            left: Expression::Add {
                left: field(Field::IsPrimary).into(),
                right: Expression::Multiply {
                    left: field(Field::Distance).into(),
                    right: Expression::Constant { value: 0.5 }.into(),
                }
                .into(),
            }
            .into(),
            right: field(Field::RepeatFactor).into(),
        },
        flat: Expression::Constant { value: 0. },
        hits: 1,
        can_crit: false,
        target: Target::ContextTarget,
    };
    let mut attack = action(
        "strike",
        vec![Effect::DynamicBounce {
            hits: Expression::Variable {
                key: "segments".into(),
            },
            selection: BounceSelection::Random,
            repeat_factor: 0.5,
            // 首段改写来源时，本轮仍按进入时读到的三段结算。
            effects: vec![
                Effect::SetDynamicValue {
                    key: "segments".into(),
                    value: Expression::Constant { value: 1. },
                    target: Target::SelfUnit,
                },
                spread(TargetArea::ContextBlast, hit),
            ],
        }],
    );
    attack.kind = ActionKind::FollowUp;
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![[UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
            .map(|id| unit(id, 1.))
            .to_vec()],
    );
    s.mechanics.traditional_summons.push(TraditionalSummon {
        owner: UnitId(0),
        id: "lightning_lord".into(),
        speed: 120.,
        action: attack,
    });
    s.max_actions = 1;
    s.mechanics
        .dynamic_values
        .insert(UnitId(0), [("segments".into(), 3.)].into());
    s.mechanics
        .triggers
        .push(track_target(BattleEvent::AttackSegmentEnd));
    let r = replay_bounces(&s, None, &[UnitId(2), UnitId(3), UnitId(2)]).unwrap();
    close(state(&r, UnitId(0)).dynamic_values[&"segments".into()], 1.);
    for (id, loss, energy) in [
        (UnitId(1), 7.5, 0.),
        (UnitId(2), 20., 4.),
        (UnitId(3), 17.5, 2.),
        (UnitId(4), 5., 0.),
    ] {
        close(state(&r, id).accumulated_hp_loss, loss);
        close(state(&r, id).energy, energy);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn lethal_center_still_splashes_and_the_next_segment_respects_the_gap() {
    let mut s = scene(
        2,
        vec![
            damage(10., Target::ContextTarget),
            spread(TargetArea::ContextSplash, damage(5., Target::ContextTarget)),
        ],
        [UnitId(1), UnitId(2), UnitId(3), UnitId(4)]
            .map(|id| unit(id, 1.))
            .to_vec(),
    );
    s.waves[0][1].initial_hp = 9.;
    let r = replay_bounces(&s, Some(UnitId(2)), &[UnitId(3)]).unwrap();
    // b 阵亡时 a、c 仍受到扩散伤害。c 再扩散时 b 留空，a 不能补位。
    for (id, hp) in [
        (UnitId(1), 995.),
        (UnitId(2), 0.),
        (UnitId(3), 985.),
        (UnitId(4), 995.),
    ] {
        close(state(&r, id).hp, hp);
    }
}

#[test]
fn random_first_reselects_when_the_ability_target_is_already_dead() {
    let mut first = unit(UnitId(1), 1.);
    first.initial_hp = 9.;
    let mut s = scene(2, vec![strike()], vec![first, unit(UnitId(2), 1.)]);
    s.allies[0].actions[0]
        .effects
        .insert(0, damage(10., Target::AbilityTarget));
    let fixed = simulate(&s, 42).unwrap();
    close(state(&fixed, UnitId(2)).hp, 1000.);
    s.allies[0].actions[0].effects[1] = Effect::DynamicBounce {
        hits: Expression::Constant { value: 2. },
        selection: BounceSelection::Random,
        repeat_factor: 0.5,
        effects: vec![strike()],
    };
    let random = simulate(&s, 42).unwrap();
    close(state(&random, UnitId(2)).hp, 984.);
}

#[test]
fn context_spread_requires_an_opposing_context_target() {
    for area in [TargetArea::ContextSplash, TargetArea::ContextBlast] {
        let mut s = scene(1, vec![], vec![unit(UnitId(1), 1.)]);
        let effect = spread(area, damage(5., Target::ContextTarget));
        s.allies[0].actions[0].effects = vec![effect.clone()];
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("requires an opposing context target"),
            "{error}"
        );
        s.allies[0].actions[0].effects = vec![Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Friendly),
            effects: vec![effect],
        }];
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("requires an opposing context target"),
            "{error}"
        );
        s.allies[0].actions[0].effects = vec![Effect::WithTargets {
            selection: TargetSelection {
                area,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![],
        }];
        let error = simulate(&s, 42).unwrap_err();
        assert!(error.contains("invalid target selection"), "{error}");
    }
}

#[test]
fn same_segment_splash_keeps_the_removed_memosprites_original_slot() {
    let mut owner = unit(UnitId(0), 100.);
    owner.actions = vec![action(
        "call",
        vec![Effect::SummonMemosprite { id: UnitId(3) }],
    )];
    let mut sprite = unit(UnitId(3), 1.);
    sprite.initial_hp = 9.;
    let mut enemy = unit(UnitId(2), 80.);
    enemy.actions = vec![action(
        "strike",
        vec![Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 1. },
            repeat_factor: 1.,
            effects: vec![
                damage(10., Target::ContextTarget),
                spread(
                    TargetArea::ContextSplash,
                    Effect::DynamicDamage {
                        scale: Scale::Attack,
                        ratio: field(Field::Distance),
                        flat: field(Field::BounceIndex),
                        hits: 1,
                        can_crit: false,
                        target: Target::ContextTarget,
                    },
                ),
            ],
        }],
    )];
    let mut s = scenario(vec![owner, unit(UnitId(1), 1.)], vec![vec![enemy]]);
    s.max_actions = 2;
    let slot = |slot| BattlePosition::Line {
        row: BattleRow::Front,
        slot,
    };
    s.mechanics.ally_positions = vec![slot(0), slot(3)];
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(0),
        unit: sprite,
        position: slot(1),
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(3)).alive);
    // 忆灵阵亡即退场，仍以 1 号格为中心。2 号格留空，3 号格不受影响。
    close(state(&r, UnitId(0)).hp, 989.);
    close(state(&r, UnitId(1)).hp, 1000.);

    // 改为首段击杀 3 号格，次段落到 1 号格的忆灵。扩散按落点原格命中 0 号格。
    s.allies[1].initial_hp = 5.;
    let Effect::DynamicBounce { hits, .. } = &mut s.waves[0][0].actions[0].effects[0] else {
        unreachable!()
    };
    *hits = Expression::Constant { value: 2. };
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(1)).alive);
    assert!(!state(&r, UnitId(3)).alive);
    close(state(&r, UnitId(0)).hp, 988.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn ally_after_summon_bounces_counts_and_retargets_the_same_distinct_hits() {
    use battle_core::{
        diagnostics::{
            replay::{replay, ReplayScript},
            ScenarioFile,
        },
        elements::{DamageElement, Element, ElementProfile},
    };
    use serde_json::json;

    let mut support = unit(UnitId(1), 1.);
    support.stats.attack = 3.;
    let mut s = scenario(
        vec![unit(UnitId(0), 100.), support],
        vec![[UnitId(2), UnitId(3), UnitId(4), UnitId(5), UnitId(6)]
            .map(|id| unit(id, 1.))
            .to_vec()],
    );
    s.max_actions = 1;
    let mut attack = action(
        "strike",
        vec![Effect::DynamicBounce {
            hits: Expression::Constant { value: 3. },
            selection: BounceSelection::Random,
            repeat_factor: 1.,
            effects: vec![
                damage(10., Target::ContextTarget),
                spread(TargetArea::ContextSplash, damage(5., Target::ContextTarget)),
            ],
        }],
    );
    attack.kind = ActionKind::FollowUp;
    s.mechanics.traditional_summons.push(TraditionalSummon {
        owner: UnitId(0),
        id: "lightning_lord".into(),
        speed: 120.,
        action: attack,
    });
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            u.id,
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.)].into(),
                resistance: [(Element::Wind, 0.)].into(),
            },
        );
    }
    // 以能量记录队友读取的命中人数。每个命中者按队友攻击力结算一笔附伤，随机选中者再获 7 点能量。
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(1)),
        effects: vec![
            Effect::DynamicEnergy {
                amount: Expression::Event {
                    field: EventValue::TargetCount,
                },
                target: Target::SelfUnit,
            },
            Effect::ForEachAttackTarget {
                effects: vec![Effect::AdditionalDamage {
                    from_context: false,
                    scale: Scale::Attack,
                    ratio: Expression::Constant { value: 1. },
                    flat: Expression::Constant { value: 0. },
                    element: DamageElement::Fixed {
                        element: Element::Wind,
                    },
                    attack_type: AttackType::Pursued,
                    can_crit: false,
                    target: Target::ContextTarget,
                    counts_as_hit: false,
                }],
            },
            Effect::RetargetAttackRandom {
                effects: vec![Effect::Energy {
                    amount: 7.,
                    target: Target::ContextTarget,
                }],
                empty_effects: vec![],
            },
            Effect::SetDynamicValue {
                key: "hits".into(),
                value: Expression::Event {
                    field: EventValue::HitIndex,
                },
                target: Target::SelfUnit,
            },
        ],
        ..track_target(BattleEvent::AfterAttack)
    });
    // 对所有来源计数，队友的附伤也在监听范围内。
    for event in [BattleEvent::AttackStart, BattleEvent::AfterAttack] {
        s.mechanics.triggers.push(Trigger {
            subject: None,
            action: None,
            effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
            ..track_target(event)
        });
    }

    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let script = |listener: UnitId, chosen: UnitId| -> ReplayScript {
        let mut draws = [UnitId(3), UnitId(4), UnitId(3)]
            .map(|target| {
                json!({
                    "step":0, "actor":0, "action":"strike",
                    "result":{"kind":"uniform_enemy", "target":target}
                })
            })
            .to_vec();
        draws.push(json!({
            "step":0, "actor":listener, "action":"strike",
            "result":{"kind":"hit_retarget", "target":chosen}
        }));
        serde_json::from_value(json!({
            "schema_version":1,
            "steps":[{"point":"insert", "choice":{"kind":"skip"}}],
            "random_outcomes":draws,
        }))
        .unwrap()
    };
    let error = replay(&file, 42, &script(UnitId(0), UnitId(3))).unwrap_err();
    assert!(
        error.contains(r#"expected hit_retarget from UnitId(1)/"strike""#),
        "{error}"
    );
    let error = replay(&file, 42, &script(UnitId(1), UnitId(6))).unwrap_err();
    assert!(error.contains("illegal hit_retarget target 6"), "{error}");
    for chosen in [UnitId(3), UnitId(2), UnitId(4), UnitId(5)] {
        let script = script(UnitId(1), chosen);
        let report = replay(&file, 42, &script).unwrap();
        let r = report.battle_result();
        assert_eq!(r.actions, 1);
        close(state(r, UnitId(0)).energy, 2.); // 一次开始，一次收尾。
        close(state(r, UnitId(1)).energy, 4.);
        close(state(r, UnitId(1)).dynamic_values[&"hits".into()], 9.);
        let hits: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .map(|e| {
                (
                    e.actor.clone(),
                    e.target.clone().unwrap(),
                    e.amount.unwrap(),
                )
            })
            .collect();
        assert_eq!(
            hits,
            [
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(3)), 10.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(2)), 5.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(4)), 5.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(4)), 10.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(3)), 5.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(5)), 5.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(3)), 10.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(2)), 5.),
                (EventId::Unit(UnitId(0)), EventId::Unit(UnitId(4)), 5.),
                // 队友附伤沿用首次命中顺序，重复命中不增加次数。
                (EventId::Unit(UnitId(1)), EventId::Unit(UnitId(3)), 3.),
                (EventId::Unit(UnitId(1)), EventId::Unit(UnitId(2)), 3.),
                (EventId::Unit(UnitId(1)), EventId::Unit(UnitId(4)), 3.),
                (EventId::Unit(UnitId(1)), EventId::Unit(UnitId(5)), 3.),
            ]
        );
        for (id, loss) in [
            (UnitId(2), 13.),
            (UnitId(3), 28.),
            (UnitId(4), 23.),
            (UnitId(5), 8.),
            (UnitId(6), 0.),
        ] {
            close(state(r, id).accumulated_hp_loss, loss);
            close(state(r, id).energy, if id == chosen { 7. } else { 0. });
        }
    }
}
