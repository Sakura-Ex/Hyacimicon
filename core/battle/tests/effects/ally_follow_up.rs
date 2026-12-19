//! 队友直接攻击触发独立追击，目标与次数分别由队列和本人监听器维护。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression as E, model::*};

fn request() -> Effect {
    Effect::RequestFollowUpOnAllyAttack {
        action: "chase".into(),
    }
}

fn hook(owner: &str, event: BattleEvent, subject: Option<&str>, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut ally = unit("ally", 100.);
    ally.actions = vec![action("strike", effects)];
    let mut hunter = unit("hunter", 1.);
    hunter.initial_energy = 50.;
    hunter.actions.push(Action {
        kind: ActionKind::FollowUp,
        sp_cost: 1,
        energy_cost: 20.,
        ..action("chase", vec![damage(100., Target::AbilityTarget)])
    });
    let mut s = scenario(
        vec![ally, hunter],
        vec![vec![unit("a", 1.), unit("b", 1.), unit("c", 1.)]],
    );
    s.ally_skill_points.initial = 3;
    s.max_actions = 2;
    s.max_av = 110.;
    s.mechanics.triggers.push(hook(
        "hunter",
        BattleEvent::AfterAttack,
        None,
        vec![request()],
    ));
    s
}

fn write(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}

#[test]
fn two_teammates_share_one_charge_reset_at_the_hunters_own_turn_start() {
    let strike = Effect::AttackInstance {
        effects: vec![damage(10., Target::AbilityTarget)],
    };
    let mut s = scene(vec![strike.clone(), strike]);
    s.max_actions = 20;
    s.max_av = 155.;
    s.allies[0].stats.speed = 200.;
    s.allies[1].stats.speed = 125.;
    let mut other = unit("other", 150.);
    other.actions = vec![action("second", vec![damage(10., Target::AbilityTarget)])];
    s.allies.push(other);
    s.mechanics.dynamic_values.insert(
        "hunter".into(),
        [("ready".into(), 1.), ("turns".into(), 0.)].into(),
    );
    s.mechanics.triggers.clear();
    for ally in ["ally", "other"] {
        s.mechanics.triggers.push(hook(
            "hunter",
            BattleEvent::AfterAttack,
            Some(ally),
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: E::Variable {
                        key: "ready".into(),
                    },
                    comparison: Comparison::Greater,
                    right: E::Constant { value: 0. },
                },
                then_effects: vec![request(), write("ready", E::Constant { value: 0. })],
                else_effects: vec![],
            }],
        ));
    }
    s.mechanics.triggers.push(hook(
        "hunter",
        BattleEvent::TurnStart,
        Some("hunter"),
        vec![
            write("ready", E::Constant { value: 1. }),
            write(
                "turns",
                E::Add {
                    left: E::Variable {
                        key: "turns".into(),
                    }
                    .into(),
                    right: E::Constant { value: 1. }.into(),
                },
            ),
        ],
    ));
    s.mechanics.triggers.push(hook(
        "hunter",
        BattleEvent::AfterAttack,
        Some("hunter"),
        vec![
            write(
                "attack",
                E::Event {
                    field: EventValue::AttackId,
                },
            ),
            write(
                "hits",
                E::Event {
                    field: EventValue::HitIndex,
                },
            ),
            write(
                "targets",
                E::Event {
                    field: EventValue::TargetCount,
                },
            ),
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    // 队友分别在 50、100、150 和 66.7、133.3 行动，本人仅在 80 开始回合。
    assert_eq!(r.actions, 8);
    close(state(&r, "a").hp, 720.);
    let hunter = state(&r, "hunter");
    close(hunter.energy, 10.);
    assert_eq!(r.ally_skill_points, 1);
    close(hunter.dynamic_values["turns"], 1.);
    close(hunter.dynamic_values["ready"], 0.);
    // 队友的两个独立攻击结束后，追击各有自己的编号 3 和 7，重新计命中。
    close(hunter.dynamic_values["attack"], 7.);
    close(hunter.dynamic_values["hits"], 1.);
    close(hunter.dynamic_values["targets"], 1.);
}

#[test]
fn a_global_listener_ignores_self_opponents_empty_attacks_and_nested_callbacks() {
    let mut s = scene(vec![
        Effect::AttackInstance { effects: vec![] },
        Effect::AttackInstance {
            effects: vec![damage(10., Target::SelfUnit)],
        },
        damage(10., Target::AbilityTarget),
    ]);
    use battle_core::elements::{DamageElement, Element, ElementProfile};
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            u.id.clone(),
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.)].into(),
                resistance: [(Element::Wind, 0.)].into(),
            },
        );
    }
    s.max_actions = 10;
    s.waves[0][0].stats.speed = 150.;
    s.waves[0][0].actions = vec![action("enemy", vec![damage(5., Target::AbilityTarget)])];
    s.mechanics.triggers.extend([
        hook(
            "hunter",
            BattleEvent::AttackSegmentEnd,
            None,
            vec![request()],
        ),
        hook("hunter", BattleEvent::DamageResolved, None, vec![request()]),
        hook(
            "ally",
            BattleEvent::AfterAttack,
            Some("ally"),
            vec![Effect::AdditionalDamage {
                scale: Scale::Attack,
                ratio: E::Constant { value: 0. },
                flat: E::Constant { value: 1. },
                element: DamageElement::Fixed {
                    element: Element::Wind,
                },
                attack_type: AttackType::Pursued,
                counts_as_hit: false,
                can_crit: false,
                target: Target::AbilityTarget,
            }],
        ),
    ]);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 3);
    close(state(&r, "hunter").energy, 30.);
}

#[test]
fn a_teammates_traditional_summon_leaves_the_listener_in_control_of_its_own_follow_up() {
    let mut s = scene(vec![]);
    s.allies[0].stats.speed = 1.;
    s.waves[0][2].initial_hp = 500.;
    s.mechanics.traditional_summons.push(TraditionalSummon {
        owner: "ally".into(),
        id: "summon".into(),
        stats: unit("summon", 120.).stats,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("pulse", vec![damage(10., Target::AbilityTarget)])
        },
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, "a").hp, 1000.);
    close(state(&r, "b").hp, 1000.);
    close(state(&r, "c").hp, 390.);
    close(state(&r, "hunter").energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn requires_a_unique_follow_up_with_an_opposing_primary_target() {
    let base = scene(vec![damage(10., Target::AbilityTarget)]);
    let mut friendly = base.clone();
    friendly
        .mechanics
        .ally_target_actions
        .insert("hunter".into(), ["chase".into()].into());
    let mut duplicate = base.clone();
    duplicate.allies[1]
        .actions
        .push(base.allies[1].actions[1].clone());
    let mut unbound = base.clone();
    unbound.allies[1].actions[1].effects = vec![damage(10., Target::AllEnemies)];
    let mut skill = base;
    skill.allies[1].actions[1].kind = ActionKind::Skill;
    assert!(simulate(&friendly, 42)
        .unwrap_err()
        .contains("unique selectable ally target action"));
    for s in [duplicate, unbound, skill] {
        let err = simulate(&s, 42).unwrap_err();
        assert!(err.contains("unique enemy-targeted follow-up"), "{err}");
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

    fn play(
        s: &Scenario,
        primary: Option<&str>,
        bounce: Option<&str>,
        replacement: Option<&str>,
        skips: usize,
    ) -> Result<BattleResult, String> {
        let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
        let skip = json!({"point":"insert","choice":{"kind":"skip"}});
        let mut steps = vec![
            skip.clone(),
            json!({"point":"normal_turn","choice":{"kind":"action","actor":"ally","action":"strike","target":primary}}),
        ];
        steps.extend(vec![skip; skips]);
        let mut draws = vec![];
        for (step, actor, action, target) in [
            (1, "ally", "strike", bounce),
            (2, "hunter", "chase", replacement),
        ] {
            if let Some(target) = target {
                draws.push(json!({"step":step,"actor":actor,"action":action,
                    "result":{"kind":"uniform_enemy", "target":target}}));
            }
        }
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":steps,"random_outcomes":draws
        }))
        .unwrap();
        Ok(replay(&file, 42, &script)?.battle_result().clone())
    }

    #[test]
    fn follows_the_manual_primary_after_a_bounce_changes_center() {
        let mut s = scene(vec![Effect::Bounce {
            hits: 2,
            repeat_factor: 1.,
            effects: vec![damage(10., Target::ContextTarget)],
        }]);
        s.waves[0][0].initial_hp = 100.;
        let r = play(&s, Some("b"), Some("c"), None, 1).unwrap();
        close(state(&r, "a").hp, 100.);
        close(state(&r, "b").hp, 890.);
        close(state(&r, "c").hp, 990.);
        close(state(&r, "hunter").energy, 30.);
        assert_eq!(r.ally_skill_points, 2);
        let order: Vec<_> = r
            .events
            .iter()
            .filter(|e| {
                e.kind.ends_with("turn_start") || matches!(e.kind.as_str(), "action" | "action_end")
            })
            .map(|e| (e.kind.as_str(), e.action.as_deref()))
            .collect();
        assert_eq!(
            order,
            [
                ("normal_turn_start", None),
                ("action", Some("strike")),
                ("action_end", Some("strike")),
                ("action", Some("chase")),
                ("action_end", Some("chase")),
            ]
        );
    }

    #[test]
    fn nested_attack_outer_attack_and_ordinary_request_keep_separate_targets() {
        let mut s = scene(vec![damage(10., Target::AbilityTarget)]);
        s.max_actions = 4;
        s.allies[1].initial_energy = 70.;
        s.waves[0][0].initial_hp = 500.;
        s.mechanics.triggers.extend([
            hook(
                "ally",
                BattleEvent::BeforeSkillUse,
                Some("ally"),
                vec![Effect::AttackInstance {
                    effects: vec![damage(5., Target::AllEnemies)],
                }],
            ),
            hook(
                "hunter",
                BattleEvent::ActionEnd,
                Some("ally"),
                vec![Effect::Request {
                    kind: RequestKind::FollowUp,
                    action: Some("chase".into()),
                    target: Target::SelfUnit,
                }],
            ),
        ]);
        // 监听器里的独立群攻重选 C，外层攻击指定 B，普通追击自行选择最低血量的 A。
        let r = play(&s, Some("b"), None, Some("c"), 3).unwrap();
        close(state(&r, "a").hp, 395.);
        close(state(&r, "b").hp, 885.);
        close(state(&r, "c").hp, 895.);
        close(state(&r, "hunter").energy, 10.);
        assert_eq!(r.ally_skill_points, 0);
    }

    #[test]
    fn reselects_only_on_execution_for_a_dead_or_newly_hidden_primary() {
        for lethal in [true, false] {
            let mut s = scene(vec![damage(
                if lethal { 1000. } else { 10. },
                Target::AbilityTarget,
            )]);
            if !lethal {
                let hide = s
                    .register_status(
                        "status 1 hide 4.7\ncontrol turns=1 target",
                        Target::AbilityTarget,
                    )
                    .unwrap();
                s.mechanics.triggers.push(hook(
                    "ally",
                    BattleEvent::ActionEnd,
                    Some("ally"),
                    vec![hide],
                ));
            }
            let err = play(&s, Some("b"), None, Some("b"), 1).unwrap_err();
            assert!(err.contains("illegal uniform_enemy target"), "{err}");
            let r = play(&s, Some("b"), None, Some("c"), 1).unwrap();
            close(state(&r, "a").hp, 1000.);
            close(state(&r, "b").hp, if lethal { 0. } else { 990. });
            close(state(&r, "c").hp, 900.);
        }
    }

    #[test]
    fn group_attack_does_not_supply_an_implicit_lowest_hp_primary() {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.waves[0][0].initial_hp = 100.;
        let r = play(&s, None, None, Some("c"), 1).unwrap();
        close(state(&r, "a").hp, 90.);
        close(state(&r, "b").hp, 990.);
        close(state(&r, "c").hp, 890.);
    }

    #[test]
    fn invalidated_requests_neither_draw_nor_pay() {
        for reason in ["empty", "locked", "energy", "points"] {
            let mut s = scene(vec![damage(10., Target::AllEnemies)]);
            match reason {
                "empty" | "locked" => {
                    let (permission, target) = if reason == "empty" {
                        ("target", Target::AllEnemies)
                    } else {
                        ("follow_up", Target::AllAllies)
                    };
                    let restrict = s
                        .register_status(
                            &format!("status 1 lock 4.7\ncontrol turns=1 {permission}"),
                            target,
                        )
                        .unwrap();
                    s.mechanics.triggers.push(hook(
                        "ally",
                        BattleEvent::ActionEnd,
                        Some("ally"),
                        vec![restrict],
                    ));
                }
                "energy" => s.allies[1].initial_energy = 19.,
                _ => s.ally_skill_points.initial = 0,
            }
            let r = play(&s, None, None, None, 3).unwrap();
            assert_eq!(r.actions, 1, "{reason}");
            close(state(&r, "hunter").energy, s.allies[1].initial_energy);
            assert_eq!(r.ally_skill_points, s.ally_skill_points.initial);
        }
    }
}
