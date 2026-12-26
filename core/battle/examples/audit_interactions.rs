//! 机制交互审查。先打印固定种子的对照结果，再测量补位和友方选人的耗时。
//! 对待确认的行为保留两组输出，避免将当前差异固定为预期。
#[path = "../tests/common.rs"]
mod common;
use battle_core::{elements::Element, engine::simulate, model::*};
use common::*;
use std::{hint::black_box, time::Instant};
fn group(side: TargetSide, area: TargetArea, e: Effect) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(side)
        },
        effects: vec![e],
    }
}
/// 固定种子下完整诊断结果的摘要，用于跨版本比较。
#[cfg(feature = "diagnostics")]
fn trace_digest() {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut queue = scenario(
        vec![unit(UnitId(0), 200.)],
        vec![(1..=40).map(|i| unit(UnitId(i), 100.)).collect()],
    );
    queue.mechanics.queue_capacity = Some(4);
    queue.max_av = 10000.;
    queue.allies[0].actions = vec![action(
        "sweep",
        vec![damage(2000., Target::EnemyRandomUniform)],
    )];
    queue.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
    queue.waves[0][2].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 5.,
    });
    for s in [
        queue,
        battle_core::diagnostics::ScenarioFile::from_slice(include_bytes!("team-waves.json"))
            .unwrap()
            .battle,
        battle_core::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "anaxa-s2-full-battle.json"
        ))
        .unwrap()
        .battle,
    ] {
        for seed in 0..16 {
            let r = battle_core::diagnostics::simulate(&s, seed, true).unwrap();
            hash.update(serde_json::to_vec(&r).unwrap());
        }
    }
    println!("48 runs {:x}", hash.finalize());
}
fn main() {
    #[cfg(feature = "diagnostics")]
    trace_digest();
    check_break_bonus();
    compare_lifetimes();
    compare_refills();
    compare_prevention();
    compare_freeze();
    compare_centers();
    measure_queue();
    measure_selection();
    measure_weakness();
    measure_dynamic_updates();
}
// 击破增幅在击破前生效。普通火击破基础量 15，增幅 50% 后为 22.5。
fn check_break_bonus() {
    let mut s = scenario(
        vec![unit(UnitId(0), 200.)],
        vec![vec![unit(UnitId(1), 100.)]],
    );
    s.max_actions = 1;
    s.mechanics.toughness.insert(UnitId(1), 10.);
    s.mechanics.max_toughness.insert(UnitId(1), 10.);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    let buff = war_buff(
        &mut s,
        "bonus",
        &[(
            battle_core::modifiers::CurrencyWarsProperty::BreakBonus,
            0.5,
        )],
    );
    s.allies[0].actions = vec![action("attack", vec![buff, elemental_break(Element::Fire)])];
    let r = simulate(&s, 5).unwrap();
    close(state(&r, UnitId(1)).hp, 977.5);
}
fn elemental_break(element: Element) -> Effect {
    Effect::ElementalToughness {
        element,
        amount: 10.,
        ignore_weakness: 1.,
        efficiency: 0.,
        super_break: None,
        break_damage: BreakDamage {
            level_multiplier: 10.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::AllEnemies,
    }
}
fn compare_prevention() {
    for gate in [None, Some(Target::EventTarget), Some(Target::SelfUnit)] {
        let hero = unit(UnitId(0), 1.);
        let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 100.)]]);
        s.mechanics.currency_wars_revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 5.,
        });
        s.max_actions = 1;
        s.waves[0][0].actions = vec![action("kill", vec![damage(1200., Target::AllEnemies)])];
        let restore = Effect::RestoreEventHp { fraction: 0.3 };
        let effects = match gate {
            None => vec![restore],
            Some(target) => vec![Effect::Chance {
                chance: Chance::Fixed(1.),
                target,
                effects: vec![restore],
            }],
        };
        s.mechanics.triggers.push(Trigger {
            owner: UnitId(0).into(),
            subject: Some(UnitId(0).into()),
            event: BattleEvent::BeforeIncapacitation,
            action: None,
            uses: 1,
            duration: 0,
            expires_on: None,
            effects,
        });
        let r = simulate(&s, 5).unwrap();
        let u = state(&r, UnitId(0));
        println!("gate {gate:?}: HP {} revivals {}", u.hp, u.revivals_left);
    }
}
fn compare_lifetimes() {
    // 同速基准外，保留原有的 100 和 80 速度组合。控制时间按实例分别扣减。
    for speed in [80., 100.] {
        let mut s = scenario(
            vec![unit(UnitId(0), 200.)],
            vec![vec![unit(UnitId(1), 100.), unit(UnitId(2), speed)]],
        );
        s.mechanics.queue_capacity = Some(2);
        s.max_av = 140.;
        let lock = crate::common::restrict_turn(
            &mut s,
            "lock",
            Permission::Action,
            Target::AllEnemies,
            None,
        );
        let mut skill = action("lock", vec![lock]);
        skill.sp_cost = 1;
        s.ally_skill_points.initial = 1;
        s.allies[0].actions = vec![skill, idle()];
        for u in &mut s.waves[0] {
            u.actions = vec![action("reply", vec![damage(100., Target::AllEnemies)])];
        }
        let r = simulate(&s, 5).unwrap();
        println!("lock second_speed={speed} HP {}", state(&r, UnitId(0)).hp);
    }
}
fn compare_refills() {
    // 同模板敌人按实例登记，分别比较仅补位者、两者和仅首位持有监听的结果。
    for owners in [&[UnitId(2)][..], &[UnitId(1), UnitId(2)], &[UnitId(1)]] {
        let mut s = scenario(
            vec![unit(UnitId(0), 200.)],
            vec![vec![unit(UnitId(1), 100.), unit(UnitId(2), 100.)]],
        );
        s.mechanics.queue_capacity = Some(1);
        s.max_av = 160.;
        let mut skill = action("kill", vec![damage(1200., Target::AllEnemies)]);
        skill.sp_cost = 1;
        s.ally_skill_points.initial = 1;
        s.allies[0].actions = vec![skill, idle()];
        for &id in owners {
            s.mechanics.triggers.push(Trigger {
                owner: id.into(),
                subject: Some(id.into()),
                event: BattleEvent::TurnStart,
                action: None,
                uses: 0,
                duration: 0,
                expires_on: None,
                effects: vec![damage(100., Target::AllEnemies)],
            });
        }
        let r = simulate(&s, 5).unwrap();
        println!("refill listeners={owners:?} hp {}", state(&r, UnitId(0)).hp);
    }
}
fn compare_freeze() {
    for elem in [Element::Fire, Element::Ice] {
        let mut s = scenario(
            vec![unit(UnitId(0), 200.)],
            vec![vec![unit(UnitId(1), 100.)]],
        );
        s.max_av = 140.;
        s.mechanics.toughness.insert(UnitId(1), 10.);
        s.mechanics.max_toughness.insert(UnitId(1), 10.);
        s.waves[0][0].stats.toughness_broken = false;
        let mut f = action("counter", vec![damage(100., Target::AllEnemies)]);
        f.kind = ActionKind::FollowUp;
        s.waves[0][0].actions = vec![action("reply", vec![damage(10., Target::AllEnemies)]), f];
        s.allies[0].actions = vec![action(
            "attack",
            vec![
                elemental_break(elem),
                Effect::Request {
                    kind: RequestKind::FollowUp,
                    action: Some("counter".into()),
                    target: Target::AllEnemies,
                },
            ],
        )];
        let r = simulate(&s, 5).unwrap();
        println!("freeze {elem:?} hp {}", state(&r, UnitId(0)).hp);
    }
}
fn compare_centers() {
    for single in [true, false] {
        let mut s = scenario(
            vec![unit(UnitId(0), 200.)],
            vec![vec![unit(UnitId(1), 10.), unit(UnitId(2), 10.)]],
        );
        s.max_actions = 1;
        let lock = crate::common::restrict_turn(
            &mut s,
            "lock",
            Permission::Target,
            Target::AbilityTarget,
            None,
        );
        let e = if single {
            damage(10., Target::AbilityTarget)
        } else {
            group(
                TargetSide::Opposing,
                TargetArea::Blast,
                damage(10., Target::ContextTarget),
            )
        };
        s.allies[0].actions = vec![action("hit", vec![lock, e])];
        let r = simulate(&s, 5).unwrap();
        println!(
            "single {single} hp {} {}",
            state(&r, UnitId(1)).hp,
            state(&r, UnitId(2)).hp
        );
    }
}
fn measure_queue() {
    for n in [16, 64, 256, 1024] {
        let mut s = scenario(
            vec![unit(UnitId(0), 200.)],
            vec![(1..=n).map(|i| unit(UnitId(i), 1.)).collect()],
        );
        s.allies[0].actions = vec![action("sweep", vec![damage(2000., Target::AllEnemies)])];
        s.mechanics.queue_capacity = Some(1);
        s.max_actions = 2000;
        s.max_av = 100000.;
        let r = simulate(&s, 5).unwrap();
        assert_eq!(usize::try_from(r.actions).unwrap(), n);
        bench(&format!("queue {n}"), &s, 1 + 3000 / n);
    }
}
fn measure_selection() {
    for n in [4, 8, 16, 64, 128] {
        for explicit in [false, true] {
            let mut s = scenario(
                (0..n).map(|i| unit(UnitId(i), 200.)).collect(),
                vec![vec![unit(UnitId(n), 1.)]],
            );
            if explicit {
                s.mechanics.ally_positions = (0..n)
                    .map(|slot| BattlePosition::Line {
                        row: BattleRow::Front,
                        slot,
                    })
                    .collect();
            }
            s.max_actions = 1;
            let query = |count| {
                action(
                    "group",
                    vec![
                        Effect::WithTargets {
                            selection: TargetSelection {
                                order: TargetOrder::LowestHp,
                                count: Some(count),
                                ..TargetSelection::new(TargetSide::Friendly)
                            },
                            effects: vec![Effect::Energy {
                                target: Target::ContextTarget,
                                amount: 0.
                            }]
                        };
                        100
                    ],
                )
            };
            s.allies[0].actions = vec![query(1)];
            bench(&format!("select {n} explicit {explicit}"), &s, 30);
            if !explicit {
                // 让血量顺序与格号交错，大队伍还包含同血量的候选。
                for (i, ally) in s.allies.iter_mut().enumerate() {
                    ally.initial_hp = 200. + ((i * 317 + 7) % 83) as f64;
                }
                s.allies[0].actions = vec![query(2)];
                bench(&format!("select-pair {n}"), &s, 30);
            }
        }
    }
}
// 相同的火弱点，改变是否查弱点。保持扣韧次数、目标和伤害结果一致。
fn measure_weakness() {
    for bypass in [false, true] {
        let mut s = scenario(
            vec![unit(UnitId(0), 200.)],
            vec![vec![unit(UnitId(1), 100.)]],
        );
        s.max_actions = 1;
        s.waves[0][0].stats.toughness_broken = false;
        s.mechanics.natural_weaknesses.insert(
            UnitId(1),
            vec![Element::Fire, Element::Ice, Element::Thunder],
        );
        s.mechanics.toughness.insert(UnitId(1), 2000.);
        s.mechanics.max_toughness.insert(UnitId(1), 2000.);
        let mut hit = elemental_break(Element::Fire);
        if let Effect::ElementalToughness {
            ref mut ignore_weakness,
            ..
        } = hit
        {
            *ignore_weakness = if bypass { 1. } else { 0. };
        }
        s.allies[0].actions = vec![action("reduce", vec![hit; 100])];
        let result = simulate(&s, 5).unwrap();
        close(state(&result, UnitId(1)).toughness, 1000.);
        bench(&format!("100 reductions, bypass={bypass}"), &s, 500);
    }
}
fn measure_dynamic_updates() {
    use battle_core::expression::Expression;
    let mut s = scenario(
        (0..4).map(|i| unit(UnitId(i), 200.)).collect(),
        vec![vec![unit(UnitId(4), 1.)]],
    );
    s.max_actions = 1;
    for writes in [1, 32] {
        let effects = (0..4)
            .map(|i| Effect::SetDynamicValue {
                key: format!("dynamic.value.key_{i}").into(),
                value: Expression::Constant { value: -(i as f64) },
                target: Target::AllAllies,
            })
            .collect();
        s.allies[0].actions = vec![action(
            "write",
            vec![Effect::Repeat {
                count: Expression::Constant {
                    value: f64::from(writes),
                },
                effects,
            }],
        )];
        let result = simulate(&s, 5).unwrap();
        for ally in result.units.iter().filter(|u| u.ally) {
            assert_eq!(ally.dynamic_values.len(), 4);
            assert!(ally.dynamic_values[&"dynamic.value.key_0".into()].is_sign_negative());
        }
        bench(&format!("variable writes {writes}"), &s, 100);
    }
}

fn bench(label: &str, s: &Scenario, n: usize) {
    let mut samples = [0.; 7];
    black_box(simulate(s, 0).unwrap());
    for t in &mut samples {
        let now = Instant::now();
        for _ in 0..n {
            black_box(simulate(s, 5).unwrap());
        }
        *t = now.elapsed().as_secs_f64() * 1e6 / n as f64;
    }
    samples.sort_by(f64::total_cmp);
    println!("{label} {:.2} us/battle", samples[3]);
}
