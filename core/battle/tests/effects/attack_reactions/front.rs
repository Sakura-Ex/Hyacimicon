//! 前台受敌方攻击后，后台角色在原动作结束时执行已登记的代反击。
//! 技能数值参考图鉴快照 encyclopedia-4.6.54-679438c4be1c 的 character_details，触发时序按模拟约定。
use super::*;
use crate::common::close;
use battle_core::elements::{DamageElement, Element, ElementProfile};
use BattleEvent::{AfterFrontCharacterAttacked, AfterFrontTargetAttacked};
use BattleRow::{Back, Front};
use CounterFallback::{Cancel, RandomEnemy};

fn line(row: BattleRow, slot: usize) -> BattlePosition {
    BattlePosition::Line { row, slot }
}

fn request(on_invalid: CounterFallback) -> Effect {
    Effect::RequestCounterOnAllyAttacked {
        action: "counter".into(),
        on_invalid,
        on_queued: vec![],
    }
}

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut low = unit(UnitId(2), 1.);
    low.initial_hp = 500.;
    let mut s = scenario(
        vec![unit(UnitId(0), 1.), defender(UnitId(1))],
        vec![vec![
            low,
            enemy_with_attack(UnitId(3), effects),
            unit(UnitId(4), 1.),
        ]],
    );
    s.mechanics.ally_positions = vec![line(Front, 0), line(Back, 0)];
    // 攻击者在 50 AV 行动，留足时间执行所有代反击。
    s.max_av = 60.;
    s
}

fn add_sprite(s: &mut Scenario, row: BattleRow) {
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(1),
        unit: unit(UnitId(5), 1.),
        position: line(row, 1),
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![Effect::SummonMemosprite { id: UnitId(5) }],
    ));
}

fn profiles(s: &mut Scenario, ids: &[UnitId], element: Element) {
    for &id in ids {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(element, 0.)].into(),
                resistance: [(element, 0.)].into(),
            },
        );
    }
}

fn slot_hit(row: BattleRow, slot: usize) -> Effect {
    Effect::AttackInstance {
        effects: vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot { row, slot },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![damage(1., Target::ContextTarget)],
        }],
    }
}

#[test]
fn yunli_counters_a_multi_hit_area_attack_once_at_the_actual_attacker() {
    // characters-038 后台闪铄·改 1221020401。只取 240% / 120% 扩散倍率，合成面板攻击力 10。
    let mut s = scene(vec![damage(5., Target::AllEnemies); 3]);
    s.allies.push(unit(UnitId(2), 1.));
    crate::common::number_enemies(&mut s);
    s.mechanics.ally_positions.push(line(Front, 1));
    profiles(
        &mut s,
        &[UnitId(1), UnitId(3), UnitId(4), UnitId(5)],
        Element::Physical,
    );
    let physical = |value, target| Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value },
        flat: Expression::Constant { value: 0. },
        element: DamageElement::Fixed {
            element: Element::Physical,
        },
        attack_type: AttackType::Pursued,
        can_crit: false,
        target,
    };
    s.allies[1].actions[1].effects = vec![
        physical(2.4, Target::AbilityTarget),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Splash,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![physical(1.2, Target::ContextTarget)],
        },
    ];
    s.mechanics.triggers.push(hook(
        UnitId(1),
        AfterFrontCharacterAttacked,
        vec![
            energy(2., Target::EventSource),
            energy(3., Target::EventTarget),
            request(RandomEnemy),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(4)).hp, 976.);
    close(state(&r, UnitId(3)).hp, 488.);
    close(state(&r, UnitId(5)).hp, 988.);
    close(state(&r, UnitId(4)).energy, 2.);
    close(state(&r, UnitId(0)).energy, 3.);
    close(state(&r, UnitId(2)).energy, 0.);
}

#[test]
fn only_distinct_queued_counters_consume_a_charge() {
    // characters-006 后台 1107020301 的四次充能。按成功入队扣层为模拟约定。
    for charges in [1, 4] {
        let mut s = scene(vec![slot_hit(Front, 0); 5]);
        s.mechanics
            .dynamic_values
            .insert(UnitId(1), [("charges".into(), charges as f64)].into());
        let balance = Expression::Variable {
            key: "charges".into(),
        };
        let counter = Effect::RequestCounterOnAllyAttacked {
            action: "counter".into(),
            on_invalid: Cancel,
            on_queued: vec![Effect::SetDynamicValue {
                key: "charges".into(),
                value: Expression::Subtract {
                    left: balance.clone().into(),
                    right: Expression::Constant { value: 1. }.into(),
                },
                target: Target::SelfUnit,
            }],
        };
        s.mechanics.triggers.push(hook(
            UnitId(1),
            AfterFrontTargetAttacked,
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: balance,
                    comparison: Comparison::Greater,
                    right: Expression::Constant { value: 0. },
                },
                // 同一独立攻击重复登记也只扣一层，后续独立攻击立即读取剩余量。
                then_effects: vec![counter.clone(), counter],
                else_effects: vec![],
            }],
        ));
        let r = simulate(&s, 7).unwrap();
        assert_eq!(r.actions, 1 + charges);
        close(state(&r, UnitId(3)).hp, 1000. - 100. * charges as f64);
        close(state(&r, UnitId(1)).dynamic_values[&"charges".into()], 0.);
    }
}

#[test]
fn front_character_and_target_watchers_ignore_back_hits_and_differ_on_sprites() {
    let mut s = scene(vec![
        slot_hit(Back, 0),
        slot_hit(Front, 1),
        slot_hit(Front, 0),
    ]);
    add_sprite(&mut s, Front);
    for (event, amount) in [
        (AfterFrontTargetAttacked, 4.),
        (AfterFrontCharacterAttacked, 7.),
    ] {
        s.mechanics.triggers.push(Trigger {
            uses: 1,
            ..hook(
                UnitId(1),
                event,
                vec![energy(amount, Target::EventTarget), request(Cancel)],
            )
        });
    }
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).energy, 0.);
    close(state(&r, UnitId(5)).energy, 4.);
    close(state(&r, UnitId(0)).energy, 7.);
    close(state(&r, UnitId(3)).hp, 800.);
}

#[test]
fn repeated_manual_finishes_keep_personal_notifications_and_one_team_response() {
    let mut s = scene(vec![
        damage(1., Target::AbilityTarget),
        Effect::AttackFinish,
        damage(1., Target::AbilityTarget),
        Effect::AttackFinish,
    ]);
    s.mechanics.triggers.extend([
        hook(
            UnitId(0),
            BattleEvent::AfterBeingAttacked,
            vec![energy(3., Target::SelfUnit)],
        ),
        hook(
            UnitId(1),
            AfterFrontCharacterAttacked,
            vec![energy(5., Target::SelfUnit), request(Cancel)],
        ),
        hook(
            UnitId(1),
            AfterFrontTargetAttacked,
            vec![request(RandomEnemy)],
        ),
    ]);
    // 同一攻击者再次行动时恢复两类前台通知，旧式本人受击仍按每个手动边界派发。
    s.max_av = 101.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).energy, 12.);
    close(state(&r, UnitId(1)).energy, 10.);
    close(state(&r, UnitId(3)).hp, 800.);
}

#[test]
fn personal_and_nested_reactions_never_impersonate_the_team_counter() {
    let mut s = scene(vec![damage(1., Target::AbilityTarget)]);
    add_sprite(&mut s, Back);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        owner: UnitId(1),
        id: "axis".into(),
        speed: 1.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("pulse", vec![])
        },
    });
    s.mechanics.triggers.extend([
        hook(
            UnitId(0),
            BattleEvent::AfterBeingAttacked,
            vec![request(Cancel)],
        ),
        hook(
            UnitId(1),
            AfterFrontCharacterAttacked,
            vec![Effect::AttackInstance {
                effects: vec![request(Cancel), damage(1., Target::SelfUnit)],
            }],
        ),
        hook(UnitId(1), BattleEvent::Hit, vec![request(Cancel)]),
    ]);
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Axis("axis".into()),
        ..hook(
            UnitId(1),
            AfterFrontCharacterAttacked,
            vec![request(Cancel)],
        )
    });
    for owner in [UnitId(0), UnitId(5), UnitId(3)] {
        s.mechanics.triggers.push(hook(
            owner,
            AfterFrontCharacterAttacked,
            vec![request(Cancel)],
        ));
    }
    let r = simulate(&s, 7).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, UnitId(1)).hp, 999.);
    close(state(&r, UnitId(3)).hp, 1000.);
}

#[test]
fn shielded_and_revived_targets_qualify_but_permanent_deaths_do_not() {
    for status in ["shield", "revive", "dead"] {
        let mut s = scene(vec![damage(1., Target::AbilityTarget)]);
        s.allies[0].initial_hp = 1.;
        match status {
            "shield" => s.mechanics.triggers.push(hook(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::Shield {
                    scale: Scale::Attack,
                    ratio: 0.,
                    flat: 5.,
                    max_total: 5.,
                    duration_turns: 1,
                    target: Target::SelfUnit,
                }],
            )),
            "revive" => {
                s.allies[0].revival = Some(Revival {
                    charges: 1,
                    hp_fraction: 0.2,
                    av_penalty: 0.,
                })
            }
            _ => {}
        }
        s.mechanics.triggers.push(hook(
            UnitId(1),
            AfterFrontCharacterAttacked,
            vec![request(Cancel)],
        ));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(state(&r, UnitId(0)).alive, status != "dead");
        close(
            state(&r, UnitId(3)).hp,
            if status == "dead" { 1000. } else { 900. },
        );
    }
}

#[test]
fn dot_and_additional_hit_do_not_register_an_attacked_front_recipient() {
    let mut s = scene(vec![Effect::AttackInstance {
        effects: vec![
            Effect::InstantDot {
                element: Element::Thunder,
                ratio: 1.,
                target: Target::AbilityTarget,
            },
            Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 1. },
                flat: Expression::Constant { value: 0. },
                element: DamageElement::Fixed {
                    element: Element::Thunder,
                },
                attack_type: AttackType::Pursued,
                counts_as_hit: true,
                can_crit: false,
                target: Target::AbilityTarget,
            },
        ],
    }]);
    profiles(&mut s, &[UnitId(3), UnitId(0)], Element::Thunder);
    s.mechanics.triggers.push(hook(
        UnitId(1),
        AfterFrontTargetAttacked,
        vec![request(Cancel)],
    ));
    let r = simulate(&s, 7).unwrap();
    close(state(&r, UnitId(0)).hp, 980.);
    assert_eq!(r.actions, 1);
}

#[test]
fn counter_must_be_a_unique_enemy_targeted_follow_up() {
    for reason in ["duplicate", "skill", "unbound"] {
        let mut s = scene(vec![slot_hit(Front, 0)]);
        let actions = &mut s.allies[1].actions;
        match reason {
            "duplicate" => actions.push(actions[1].clone()),
            "skill" => actions[1].kind = ActionKind::Skill,
            _ => actions[1].effects = vec![damage(10., Target::AllEnemies)],
        }
        s.mechanics.triggers.push(hook(
            UnitId(1),
            AfterFrontCharacterAttacked,
            vec![request(Cancel)],
        ));
        assert!(simulate(&s, 7).unwrap_err().contains(
            "request_counter_on_ally_attacked requires a unique enemy-targeted follow-up"
        ));
    }
}

#[cfg(feature = "diagnostics")]
mod recorded {
    use super::*;
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    #[test]
    fn fallback_is_explicit_and_queued_effects_are_optional() {
        let mut spec = json!({"type":"request_counter_on_ally_attacked", "action":"counter"});
        assert!(serde_json::from_value::<Effect>(spec.clone())
            .unwrap_err()
            .to_string()
            .contains("on_invalid"));
        for (name, policy) in [("random_enemy", RandomEnemy), ("cancel", Cancel)] {
            spec["on_invalid"] = json!(name);
            let parsed: Effect = serde_json::from_value(spec.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(parsed).unwrap(),
                serde_json::to_value(request(policy)).unwrap()
            );
        }
    }

    fn play(
        s: &Scenario,
        replacement: Option<UnitId>,
        skips: usize,
    ) -> Result<BattleResult, String> {
        let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
        let skip = json!({"point":"insert","choice":{"kind":"skip"}});
        let mut steps = vec![
            skip.clone(),
            json!({"point":"normal_turn","choice":{
                "kind":"action","actor":3,"action":"attack","target":0
            }}),
        ];
        steps.extend(vec![skip; skips]);
        let draws: Vec<_> = replacement
            .into_iter()
            .map(|target| {
                json!({
                    "step":2, "actor":1, "action":"counter",
                    "result":{"kind":"uniform_enemy","target":target}
                })
            })
            .collect();
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1,"steps":steps,"random_outcomes":draws
        }))
        .unwrap();
        Ok(replay(&file, 7, &script)?.battle_result().clone())
    }

    fn paid(on_invalid: CounterFallback) -> Scenario {
        let mut s = scene(vec![
            damage(1., Target::AbilityTarget),
            Effect::AttackFinish,
        ]);
        s.max_actions = 2;
        s.allies[1].initial_energy = 30.;
        s.allies[1].actions[1].energy_cost = 10.;
        s.allies[1].actions[1].sp_cost = 1;
        s.ally_skill_points.initial = 2;
        s.mechanics.triggers.push(hook(
            UnitId(1),
            AfterFrontCharacterAttacked,
            vec![request(on_invalid)],
        ));
        s
    }

    #[test]
    fn retains_the_original_source_or_reselects_on_execution_after_death_or_target_lock() {
        let original = play(&paid(RandomEnemy), None, 1).unwrap();
        close(state(&original, UnitId(3)).hp, 900.);
        for lethal in [true, false] {
            let mut s = paid(RandomEnemy);
            let invalidate = if lethal {
                damage(1001., Target::SelfUnit)
            } else {
                crate::common::restrict_turn(
                    &mut s,
                    "hidden",
                    Permission::Target,
                    Target::SelfUnit,
                    None,
                )
            };
            s.waves[0][1].actions[0].effects.push(invalidate);
            let error = play(&s, Some(UnitId(3)), 1).unwrap_err();
            assert!(error.contains("illegal uniform_enemy target"), "{error}");
            let r = play(&s, Some(UnitId(4)), 1).unwrap();
            close(state(&r, UnitId(4)).hp, 900.);
            close(state(&r, UnitId(2)).hp, 500.);
            close(state(&r, UnitId(1)).energy, 20.);
            assert_eq!(r.ally_skill_points, 1);
        }
    }

    #[test]
    fn invalid_counters_do_not_pay_or_draw_a_target() {
        for reason in ["cancel", "empty", "locked", "energy", "points", "dead"] {
            let mut s = paid(if reason == "cancel" {
                Cancel
            } else {
                RandomEnemy
            });
            // 先令原攻击者不可选，检验执行者失效时连重选也跳过。
            let target = if reason == "empty" {
                Target::AllAllies
            } else {
                Target::SelfUnit
            };
            let hide =
                crate::common::restrict_turn(&mut s, "hidden", Permission::Target, target, None);
            s.waves[0][1].actions[0].effects.push(hide);
            match reason {
                "locked" => {
                    let lock = crate::common::restrict_turn(
                        &mut s,
                        "lock",
                        Permission::FollowUp,
                        Target::AllEnemies,
                        None,
                    );
                    s.waves[0][1].actions[0].effects.push(lock);
                }
                "energy" => s.allies[1].initial_energy = 9.,
                "points" => s.ally_skill_points.initial = 0,
                "dead" => {
                    let kill = slot_hit(Back, 0);
                    s.allies[1].initial_hp = 1.;
                    s.waves[0][1].actions[0].effects.push(kill);
                }
                _ => {}
            }
            // 作废的反击不会使已放弃的插入窗口重新开放。
            let r = play(&s, None, 2).unwrap();
            assert_eq!(
                r.events
                    .iter()
                    .filter(|e| e.kind == "request_queued" && e.actor == EventId::Unit(UnitId(1)))
                    .count(),
                1,
                "{reason}"
            );
            assert_eq!(r.actions, 1, "{reason}");
            assert_eq!(r.ally_skill_points, s.ally_skill_points.initial);
            close(state(&r, UnitId(1)).energy, s.allies[1].initial_energy);
        }
    }
}
