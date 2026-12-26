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
    let mut hero = unit("hero", 100.);
    hero.actions = vec![action("strike", vec![effect])];
    let mut s = scenario(vec![hero], vec![enemies]);
    s.max_actions = 1;
    s
}

#[test]
fn reselects_after_lethal_hit_and_counts_repeats_per_instance() {
    let mut first = unit("first", 1.);
    first.initial_hp = 9.;
    let s = scene(4, vec![strike()], vec![unit("other", 1.), first]);
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "first").alive);
    // 另外三段分别造成 10、5 + 1、2.5 + 2。
    close(state(&r, "other").hp, 979.5);
}

#[test]
fn no_remaining_candidates_stops_before_another_segment() {
    let mut last = unit("last", 1.);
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
    assert!(!state(&r, "last").alive);
    close(state(&r, "hero").energy, 2.);
}

#[test]
fn rejects_invalid_counts_and_decay() {
    for (hits, factor) in [(0, 1.), (1, -0.1), (2, 1.1), (2, f64::NAN)] {
        let mut s = scene(hits, vec![strike()], vec![unit("last", 1.)]);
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
        vec![unit("left", 1.), unit("right", 1.)],
    );
    s.waves[0][0].initial_hp = 500.;
    for u in &mut s.waves[0] {
        u.stats.toughness_broken = false;
        s.mechanics.toughness.insert(u.id.clone(), 40.);
        s.mechanics.max_toughness.insert(u.id.clone(), 40.);
    }
    let r = &replay_bounces(&s, Some("right"), &["left", "right", "left", "right"]).unwrap();
    // right 承受第 1、3、5 段，left 承受第 2、4 段，未破韧伤害乘 0.9。
    close(state(r, "right").toughness, 31.);
    close(state(r, "left").toughness, 34.);
    close(state(r, "right").hp, 981.55);
    close(state(r, "left").hp, 485.6);
}

#[cfg(feature = "diagnostics")]
/// 指定首目标时手动施放，省略时由传统召唤物在首个插入窗口后自动出手。
fn replay_bounces(
    s: &Scenario,
    first: Option<&str>,
    draws: &[&str],
) -> Result<BattleResult, String> {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
    let mut steps = vec![json!({"point":"insert","choice":{"kind":"skip"}})];
    if let Some(first) = first {
        steps.push(json!({"point":"normal_turn","choice":{"kind":"action","actor":"hero","action":"strike","target":first}}));
    }
    let outcomes: Vec<_> = draws
        .iter()
        .map(|target| {
            json!({
                "step":steps.len() - 1, "actor":"hero", "action":"strike",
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
        owner: "hero".into(),
        event,
        subject: Some("hero".into()),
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
            ["a", "b", "c", "d"].map(|id| unit(id, 1.)).to_vec(),
        );
        s.mechanics.triggers.extend([
            track_target(BattleEvent::AttackSegmentEnd),
            track_target(BattleEvent::AfterAttack),
        ]);
        let r = replay_bounces(&s, Some("b"), &["c"]).unwrap();
        // 固定中心两次邻位都是 a、c。逐段定位时，第二段邻位为 b、d。
        for (id, loss) in ["a", "b", "c", "d"].into_iter().zip(losses) {
            close(state(&r, id).accumulated_hp_loss, loss);
        }
        // 第一段与攻击收尾的目标都是 b，第二段上报 c。
        close(state(&r, "b").energy, 3.);
        close(state(&r, "c").energy, 2.);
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
        vec![unit("hero", 100.)],
        vec![["a", "b", "c", "d"].map(|id| unit(id, 1.)).to_vec()],
    );
    s.mechanics.traditional_summons.push(TraditionalSummon {
        owner: "hero".into(),
        id: "lightning_lord".into(),
        speed: 120.,
        action: attack,
    });
    s.max_actions = 1;
    s.mechanics
        .dynamic_values
        .insert("hero".into(), [("segments".into(), 3.)].into());
    s.mechanics
        .triggers
        .push(track_target(BattleEvent::AttackSegmentEnd));
    let r = replay_bounces(&s, None, &["b", "c", "b"]).unwrap();
    close(state(&r, "hero").dynamic_values[&"segments".into()], 1.);
    for (id, loss, energy) in [
        ("a", 7.5, 0.),
        ("b", 20., 4.),
        ("c", 17.5, 2.),
        ("d", 5., 0.),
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
        ["a", "b", "c", "d"].map(|id| unit(id, 1.)).to_vec(),
    );
    s.waves[0][1].initial_hp = 9.;
    let r = replay_bounces(&s, Some("b"), &["c"]).unwrap();
    // b 阵亡时 a、c 仍受到扩散伤害。c 再扩散时 b 留空，a 不能补位。
    for (id, hp) in [("a", 995.), ("b", 0.), ("c", 985.), ("d", 995.)] {
        close(state(&r, id).hp, hp);
    }
}

#[test]
fn random_first_reselects_when_the_ability_target_is_already_dead() {
    let mut first = unit("first", 1.);
    first.initial_hp = 9.;
    let mut s = scene(2, vec![strike()], vec![first, unit("last", 1.)]);
    s.allies[0].actions[0]
        .effects
        .insert(0, damage(10., Target::AbilityTarget));
    let fixed = simulate(&s, 42).unwrap();
    close(state(&fixed, "last").hp, 1000.);
    s.allies[0].actions[0].effects[1] = Effect::DynamicBounce {
        hits: Expression::Constant { value: 2. },
        selection: BounceSelection::Random,
        repeat_factor: 0.5,
        effects: vec![strike()],
    };
    let random = simulate(&s, 42).unwrap();
    close(state(&random, "last").hp, 984.);
}

#[test]
fn context_spread_requires_an_opposing_context_target() {
    for area in [TargetArea::ContextSplash, TargetArea::ContextBlast] {
        let mut s = scene(1, vec![], vec![unit("foe", 1.)]);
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
    let mut owner = unit("owner", 100.);
    owner.actions = vec![action(
        "call",
        vec![Effect::SummonMemosprite {
            id: "sprite".into(),
        }],
    )];
    let mut sprite = unit("sprite", 1.);
    sprite.initial_hp = 9.;
    let mut enemy = unit("enemy", 80.);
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
    let mut s = scenario(vec![owner, unit("far", 1.)], vec![vec![enemy]]);
    s.max_actions = 2;
    let slot = |slot| BattlePosition::Line {
        row: BattleRow::Front,
        slot,
    };
    s.mechanics.ally_positions = vec![slot(0), slot(3)];
    s.mechanics.memosprites.push(Memosprite {
        owner: "owner".into(),
        unit: sprite,
        position: slot(1),
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "sprite").alive);
    // 忆灵阵亡即退场，仍以 1 号格为中心。2 号格留空，3 号格不受影响。
    close(state(&r, "owner").hp, 989.);
    close(state(&r, "far").hp, 1000.);

    // 改为首段击杀 3 号格，次段落到 1 号格的忆灵。扩散按落点原格命中 0 号格。
    s.allies[1].initial_hp = 5.;
    let Effect::DynamicBounce { hits, .. } = &mut s.waves[0][0].actions[0].effects[0] else {
        unreachable!()
    };
    *hits = Expression::Constant { value: 2. };
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, "far").alive);
    assert!(!state(&r, "sprite").alive);
    close(state(&r, "owner").hp, 988.);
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

    let mut support = unit("support", 1.);
    support.stats.attack = 3.;
    let mut s = scenario(
        vec![unit("hero", 100.), support],
        vec![["a", "b", "c", "d", "unhit"]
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
        owner: "hero".into(),
        id: "lightning_lord".into(),
        speed: 120.,
        action: attack,
    });
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            u.id.clone(),
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.)].into(),
                resistance: [(Element::Wind, 0.)].into(),
            },
        );
    }
    // 以能量记录队友读取的命中人数。每个命中者按队友攻击力结算一笔附伤，随机选中者再获 7 点能量。
    s.mechanics.triggers.push(Trigger {
        owner: "support".into(),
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
    let script = |listener: &str, chosen: &str| -> ReplayScript {
        let mut draws = ["b", "c", "b"]
            .map(|target| {
                json!({
                    "step":0, "actor":"hero", "action":"strike",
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
    let error = replay(&file, 42, &script("hero", "b")).unwrap_err();
    assert!(
        error.contains(r#"expected hit_retarget from "support"/"strike""#),
        "{error}"
    );
    let error = replay(&file, 42, &script("support", "unhit")).unwrap_err();
    assert!(
        error.contains("illegal hit_retarget target \"unhit\""),
        "{error}"
    );
    for chosen in ["b", "a", "c", "d"] {
        let script = script("support", chosen);
        let report = replay(&file, 42, &script).unwrap();
        let r = report.battle_result();
        assert_eq!(r.actions, 1);
        close(state(r, "hero").energy, 2.); // 一次开始，一次收尾。
        close(state(r, "support").energy, 4.);
        close(state(r, "support").dynamic_values[&"hits".into()], 9.);
        let hits: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .map(|e| {
                (
                    e.actor.as_str(),
                    e.target.as_deref().unwrap(),
                    e.amount.unwrap(),
                )
            })
            .collect();
        assert_eq!(
            hits,
            [
                ("hero", "b", 10.),
                ("hero", "a", 5.),
                ("hero", "c", 5.),
                ("hero", "c", 10.),
                ("hero", "b", 5.),
                ("hero", "d", 5.),
                ("hero", "b", 10.),
                ("hero", "a", 5.),
                ("hero", "c", 5.),
                // 队友附伤沿用首次命中顺序，重复命中不增加次数。
                ("support", "b", 3.),
                ("support", "a", 3.),
                ("support", "c", 3.),
                ("support", "d", 3.),
            ]
        );
        for (id, loss) in [("a", 13.), ("b", 28.), ("c", 23.), ("d", 8.), ("unhit", 0.)] {
            close(state(r, id).accumulated_hp_loss, loss);
            close(state(r, id).energy, if id == chosen { 7. } else { 0. });
        }
    }
}
