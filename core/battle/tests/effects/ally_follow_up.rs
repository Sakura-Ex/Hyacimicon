//! 队友直接攻击触发独立追击，目标与次数分别由队列和本人监听器维护。
mod forge;
mod tribbie;
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression as E, model::*};

fn request() -> Effect {
    Effect::RequestFollowUpOnAllyAttack {
        action: "chase".into(),
    }
}

fn hook(
    owner: UnitId,
    event: BattleEvent,
    subject: Option<UnitId>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(EventId::Unit),
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn scene(effects: Vec<Effect>) -> Scenario {
    let mut ally = unit(UnitId(0), 100.);
    ally.actions = vec![action("strike", effects)];
    let mut hunter = unit(UnitId(1), 1.);
    hunter.initial_energy = 50.;
    hunter.actions.push(Action {
        kind: ActionKind::FollowUp,
        sp_cost: 1,
        energy_cost: 20.,
        ..action("chase", vec![damage(100., Target::AbilityTarget)])
    });
    let mut s = scenario(
        vec![ally, hunter],
        vec![vec![
            unit(UnitId(2), 1.),
            unit(UnitId(3), 1.),
            unit(UnitId(4), 1.),
        ]],
    );
    s.ally_skill_points.initial = 3;
    s.max_actions = 2;
    s.max_av = 110.;
    s.mechanics.triggers.push(hook(
        UnitId(1),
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

fn limited_chase_scene() -> Scenario {
    let strike = Effect::AttackInstance {
        effects: vec![damage(10., Target::AbilityTarget)],
    };
    let mut s = scene(vec![strike.clone(), strike]);
    s.max_actions = 20;
    s.max_av = 155.;
    s.allies[0].stats.speed = 200.;
    s.allies[1].stats.speed = 125.;
    let mut other = unit(UnitId(2), 150.);
    other.actions = vec![action("second", vec![damage(10., Target::AbilityTarget)])];
    s.allies.push(other);
    crate::common::number_enemies(&mut s);
    s.mechanics.dynamic_values.insert(
        UnitId(1),
        [("ready".into(), 1.), ("turns".into(), 0.)].into(),
    );
    s.mechanics.triggers.clear();
    for ally in [UnitId(0), UnitId(2)] {
        s.mechanics.triggers.push(hook(
            UnitId(1),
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
        UnitId(1),
        BattleEvent::TurnStart,
        Some(UnitId(1)),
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
        UnitId(1),
        BattleEvent::AfterAttack,
        Some(UnitId(1)),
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
    s
}

#[test]
fn two_teammates_share_one_charge_reset_at_the_hunters_own_turn_start() {
    let s = limited_chase_scene();
    let r = simulate(&s, 42).unwrap();
    // 队友分别在 50、100、150 和 66.7、133.3 行动，本人仅在 80 开始回合。
    assert_eq!(r.actions, 8);
    close(state(&r, UnitId(3)).hp, 720.);
    let hunter = state(&r, UnitId(1));
    close(hunter.energy, 10.);
    assert_eq!(r.ally_skill_points, 1);
    close(hunter.dynamic_values[&"turns".into()], 1.);
    close(hunter.dynamic_values[&"ready".into()], 0.);
    // 队友的两个独立攻击结束后，追击各有自己的编号 3 和 7，重新计命中。
    close(hunter.dynamic_values[&"attack".into()], 7.);
    close(hunter.dynamic_values[&"hits".into()], 1.);
    close(hunter.dynamic_values[&"targets".into()], 1.);
}

fn install_wind_profiles(s: &mut Scenario) {
    use battle_core::elements::{Element, ElementProfile};
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            u.id,
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.)].into(),
                resistance: [(Element::Wind, 0.)].into(),
            },
        );
    }
}

#[test]
fn feixiao_chase_uses_wind_attack_and_refreshes_a_two_turn_damage_bonus() {
    use battle_core::{
        elements::{DamageElement, Element},
        modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
    };

    // S2 4.6.54 雷狩 1220020401。假设增伤覆盖当次追击，重复触发刷新，本人回合结束计时。
    let mut s = limited_chase_scene();
    install_wind_profiles(&mut s);
    // 三点战技点只让队友在 AV 50、66.7、100 攻击，此后等待，便于观察增伤失效。
    for i in [0, 2] {
        s.allies[i].actions[0].sp_cost = 1;
        s.allies[i].actions.push(idle());
    }
    s.mechanics.modifier_definitions.insert(
        "hunt".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: E::Constant { value: 0.6 },
            }],
        },
    );
    let hunter = &mut s.allies[1];
    hunter.stats.attack = 100.;
    hunter.actions[0] = action("slash", vec![damage(10., Target::AbilityTarget)]);
    hunter.actions[1] = Action {
        kind: ActionKind::FollowUp,
        ..action(
            "chase",
            vec![
                Effect::AddModifier {
                    id: "hunt".into(),
                    stacks: E::Constant { value: 1. },
                    target: Target::SelfUnit,
                },
                Effect::ElementalDamage {
                    scale: Scale::Attack,
                    ratio: E::Constant { value: 1.1 },
                    flat: E::Constant { value: 0. },
                    element: DamageElement::Fixed {
                        element: Element::Wind,
                    },
                    attack_type: AttackType::Pursued,
                    can_crit: false,
                    target: Target::AbilityTarget,
                },
            ],
        )
    };
    // 两次追击各 100 × 1.1 × 1.6，AV 80 本人回合开始才重置次数。普攻从 16 回落到 10。
    for (av, hp, ticks) in [
        (90., 778., Some(1)),
        (110., 582., Some(2)),
        (245., 550., None),
        (325., 540., None),
    ] {
        s.max_av = av;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(3)).hp, hp);
        assert_eq!(
            state(&r, UnitId(1))
                .modifiers
                .first()
                .and_then(|m| m.remaining_ticks),
            ticks
        );
    }
}

fn wind_bonus(counts_as_hit: bool) -> Effect {
    use battle_core::elements::{DamageElement, Element};
    Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: E::Constant { value: 0. },
        flat: E::Constant { value: 1. },
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Pursued,
        counts_as_hit,
        can_crit: false,
        target: Target::AbilityTarget,
    }
}

fn add_wind_damage_after_strike(s: &mut Scenario) {
    install_wind_profiles(s);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::AfterAttack,
        Some(UnitId(0)),
        vec![wind_bonus(false)],
    ));
}

#[test]
fn standalone_dot_and_additional_damage_do_not_request_a_chase() {
    let dot = Effect::InstantDot {
        element: battle_core::elements::Element::Wind,
        ratio: 1.,
        target: Target::AbilityTarget,
    };
    for (effect, hp) in [
        (dot, 990.),
        (wind_bonus(false), 999.),
        (wind_bonus(true), 999.),
    ] {
        let mut s = scene(vec![effect]);
        install_wind_profiles(&mut s);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1);
        close(state(&r, UnitId(2)).hp, hp);
        close(state(&r, UnitId(1)).energy, 50.);
    }
}

#[test]
fn feixiao_counts_attacks_by_row_and_excludes_her_ultimate() {
    use BattleEvent::AfterAttack;
    use BattlePosition::Line;
    use BattleRow::{Back, Front};

    // S2 4.6.54 雷狩 1220020401。半点合并与追击回计均为对照假设。
    for (count_chase, before, after, actions, hp) in
        [(false, 5.5, 5.5, 4, 879.), (true, 6., 0., 5, 829.)]
    {
        let mut s = scene(vec![
            damage(10., Target::AbilityTarget),
            damage(5., Target::AllEnemies),
        ]);
        s.max_actions = 4;
        s.allies[0].stats.speed = 125.;
        s.mechanics.triggers[0].subject = Some(UnitId(0).into());
        let hunter = &mut s.allies[1];
        hunter.stats.speed = 100.;
        hunter.actions[0] = Action {
            energy_gain: 10.,
            ..action("slash", vec![damage(2., Target::AbilityTarget)])
        };
        hunter.actions.push(Action {
            kind: ActionKind::Ultimate,
            ..action("ultimate", vec![damage(50., Target::AbilityTarget)])
        });
        s.mechanics
            .resources
            .insert(UnitId(1), ResourceDefinition::paid(3.5, 12., 6.));
        let mut back = unit(UnitId(2), 95.);
        back.actions = vec![action("wave", vec![damage(3., Target::AllEnemies)])];
        s.allies.push(back);
        crate::common::number_enemies(&mut s);
        add_wind_damage_after_strike(&mut s);

        for (subject, row, slot) in [
            (UnitId(0), Front, 0),
            (UnitId(1), Front, 1),
            (UnitId(2), Back, 0),
        ] {
            s.mechanics.ally_positions.push(Line { row, slot });
            let gain = Effect::UltimateResource {
                amount: E::Constant {
                    value: if row == Front { 0.5 } else { 1. },
                },
                target: Target::SelfUnit,
            };
            let mut count = hook(UnitId(1), AfterAttack, Some(subject), vec![gain]);
            if subject == UnitId(1) {
                if count_chase {
                    s.mechanics.triggers.push(Trigger {
                        action: Some("chase".into()),
                        ..count.clone()
                    });
                }
                count.action = Some("slash".into());
            }
            s.mechanics.triggers.push(count);
        }
        // 前台队友两段命中三人并附伤，本人普攻，后台群攻，共加 2。追击回计才达到 6。
        let ready = simulate(&s, 42).unwrap();
        assert_eq!(state(&ready, UnitId(1)).ultimate_resource, Some(before));
        s.max_actions = 8;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, actions);
        let hunter = state(&r, UnitId(1));
        assert_eq!(hunter.ultimate_resource, Some(after));
        // 普通能量初始 50，追击消耗 20，普攻恢复 10，与飞黄收支分开。
        close(hunter.energy, 40.);
        close(state(&r, UnitId(3)).hp, hp);
        close(state(&r, UnitId(4)).hp, 992.);
        close(state(&r, UnitId(5)).hp, 992.);
    }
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
    s.max_actions = 10;
    s.waves[0][0].stats.speed = 150.;
    s.waves[0][0].actions = vec![action("enemy", vec![damage(5., Target::AbilityTarget)])];
    s.mechanics.triggers.extend([
        hook(
            UnitId(1),
            BattleEvent::AttackSegmentEnd,
            None,
            vec![request()],
        ),
        hook(
            UnitId(1),
            BattleEvent::DamageResolved,
            None,
            vec![request()],
        ),
    ]);
    add_wind_damage_after_strike(&mut s);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 3);
    close(state(&r, UnitId(1)).energy, 30.);
}

#[test]
fn a_teammates_traditional_summon_leaves_the_listener_in_control_of_its_own_follow_up() {
    let mut s = scene(vec![]);
    s.allies[0].stats.speed = 1.;
    s.waves[0][2].initial_hp = 500.;
    s.mechanics.traditional_summons.push(TraditionalSummon {
        owner: UnitId(0),
        id: "summon".into(),
        speed: 120.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("pulse", vec![damage(10., Target::AbilityTarget)])
        },
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, UnitId(3)).hp, 1000.);
    close(state(&r, UnitId(4)).hp, 390.);
    close(state(&r, UnitId(1)).energy, 30.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn targeted_follow_up_binds_the_only_matching_follow_up() {
    let mut s = scene(vec![damage(10., Target::AbilityTarget)]);
    s.allies[1].actions[0].id = "chase".into();
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).energy, 30.);
    close(state(&r, UnitId(2)).hp, 890.);
}

#[test]
fn requires_a_unique_follow_up_with_an_opposing_primary_target() {
    let base = scene(vec![damage(10., Target::AbilityTarget)]);
    let mut friendly = base.clone();
    friendly
        .mechanics
        .ally_target_actions
        .insert(UnitId(1), ["chase".into()].into());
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
        primary: Option<UnitId>,
        bounce: Option<UnitId>,
        replacement: Option<UnitId>,
        skips: usize,
    ) -> Result<BattleResult, String> {
        let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap())?;
        let skip = json!({"point":"insert","choice":{"kind":"skip"}});
        let mut steps = vec![
            skip.clone(),
            json!({"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike","target":primary}}),
        ];
        steps.extend(vec![skip; skips]);
        let mut draws = vec![];
        for (step, actor, action, target) in [
            (1, UnitId(0), "strike", bounce),
            (2, UnitId(1), "chase", replacement),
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
        let mut s = scene(vec![Effect::DynamicBounce {
            selection: battle_core::model::BounceSelection::BoundFirst,
            hits: battle_core::expression::Expression::Constant { value: 2. },
            repeat_factor: 1.,
            effects: vec![damage(10., Target::ContextTarget)],
        }]);
        s.waves[0][0].initial_hp = 100.;
        let r = play(&s, Some(UnitId(3)), Some(UnitId(4)), None, 1).unwrap();
        close(state(&r, UnitId(2)).hp, 100.);
        close(state(&r, UnitId(3)).hp, 890.);
        close(state(&r, UnitId(4)).hp, 990.);
        close(state(&r, UnitId(1)).energy, 30.);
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
                UnitId(0),
                BattleEvent::BeforeSkillUse,
                Some(UnitId(0)),
                vec![Effect::AttackInstance {
                    effects: vec![damage(5., Target::AllEnemies)],
                }],
            ),
            hook(
                UnitId(1),
                BattleEvent::ActionEnd,
                Some(UnitId(0)),
                vec![Effect::Request {
                    kind: RequestKind::FollowUp,
                    action: Some("chase".into()),
                    target: Target::SelfUnit,
                }],
            ),
        ]);
        // 监听器里的独立群攻重选 C，外层攻击指定 B，普通追击自行选择最低血量的 A。
        let r = play(&s, Some(UnitId(3)), None, Some(UnitId(4)), 3).unwrap();
        close(state(&r, UnitId(2)).hp, 395.);
        close(state(&r, UnitId(3)).hp, 885.);
        close(state(&r, UnitId(4)).hp, 895.);
        close(state(&r, UnitId(1)).energy, 10.);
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
                let hide = crate::common::restrict_turn(
                    &mut s,
                    "hide",
                    Permission::Target,
                    Target::AbilityTarget,
                    None,
                );
                s.mechanics.triggers.push(hook(
                    UnitId(0),
                    BattleEvent::ActionEnd,
                    Some(UnitId(0)),
                    vec![hide],
                ));
            }
            let err = play(&s, Some(UnitId(3)), None, Some(UnitId(3)), 1).unwrap_err();
            assert!(err.contains("illegal uniform_enemy target"), "{err}");
            let r = play(&s, Some(UnitId(3)), None, Some(UnitId(4)), 1).unwrap();
            close(state(&r, UnitId(2)).hp, 1000.);
            close(state(&r, UnitId(3)).hp, if lethal { 0. } else { 990. });
            close(state(&r, UnitId(4)).hp, 900.);
        }
    }

    #[test]
    fn a_refilled_slot_can_receive_a_queued_chase() {
        let mut s = scene(vec![damage(1000., Target::AbilityTarget)]);
        s.max_actions = 4;
        s.mechanics.queue_capacity = Some(2);
        let r = play(&s, Some(UnitId(2)), None, Some(UnitId(4)), 3).unwrap();
        assert_eq!((r.actions, r.waves_cleared), (2, 0));
        close(state(&r, UnitId(2)).hp, 0.);
        close(state(&r, UnitId(3)).hp, 1000.);
        close(state(&r, UnitId(4)).hp, 900.);
        close(state(&r, UnitId(1)).energy, 30.);
    }

    #[test]
    fn wave_change_cancels_the_chase_before_retargeting_or_payment() {
        let mut s = scene(vec![damage(1000., Target::AbilityTarget)]);
        s.max_actions = 4;
        let next = s.waves[0].split_off(1);
        s.waves.push(next);
        let err = play(&s, Some(UnitId(2)), None, Some(UnitId(4)), 3).unwrap_err();
        assert!(err.contains("unused random outcome"), "{err}");
        let r = play(&s, Some(UnitId(2)), None, None, 2).unwrap();
        assert_eq!((r.actions, r.waves_cleared), (1, 1));
        close(state(&r, UnitId(2)).hp, 0.);
        close(state(&r, UnitId(3)).hp, 1000.);
        close(state(&r, UnitId(4)).hp, 1000.);
        close(state(&r, UnitId(1)).energy, 50.);
    }

    #[test]
    fn group_attack_does_not_supply_an_implicit_lowest_hp_primary() {
        let mut s = scene(vec![damage(10., Target::AllEnemies)]);
        s.waves[0][0].initial_hp = 100.;
        let r = play(&s, None, None, Some(UnitId(4)), 1).unwrap();
        close(state(&r, UnitId(2)).hp, 90.);
        close(state(&r, UnitId(3)).hp, 990.);
        close(state(&r, UnitId(4)).hp, 890.);
    }

    fn enemy_segment() -> Effect {
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        }
    }

    fn assist_scene(effects: Vec<Effect>) -> Scenario {
        let mut s = scene(effects);
        s.allies[0].actions[0].kind = ActionKind::Skill;
        s.mechanics
            .ally_target_actions
            .insert(UnitId(0), ["strike".into()].into());
        s.mechanics.assist_skills.insert(
            UnitId(0),
            AssistSkill {
                action: "strike".into(),
                charges: "charges".into(),
                flag_turns: "flag".into(),
                self_use: "self".into(),
                partner_index: "partner".into(),
                self_free: true,
                ..Default::default()
            },
        );

        s
    }

    fn replay_assist(
        s: &Scenario,
        primary: Option<UnitId>,
        segments: &[UnitId],
        random_target: Option<UnitId>,
    ) -> BattleResult {
        let file = ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap()).unwrap();
        let skip = json!({"point":"insert","choice":{"kind":"skip"}});
        let mut steps = vec![
            skip.clone(),
            json!({"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike","target":primary}}),
        ];
        for target in segments {
            steps.push(json!({"point":"segment_target","choice":{"kind":"action","actor":0,"action":"strike","target":target}}));
        }
        let draws: Vec<_> = random_target
            .into_iter()
            .map(|target| {
                json!({
                    "step":steps.len(), "actor":1, "action":"chase",
                    "result":{"kind":"uniform_enemy","target":target}
                })
            })
            .collect();
        steps.push(skip);
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":steps, "random_outcomes":draws
        }))
        .unwrap();
        replay(&file, 42, &script).unwrap().battle_result().clone()
    }

    #[test]
    fn a_friendly_assist_cannot_lend_a_resource_target_to_an_area_attack() {
        let mut s = assist_scene(vec![
            damage(10., Target::AllEnemies),
            enemy_segment(),
            Effect::Energy {
                target: Target::AbilityTarget,
                amount: 5.,
            },
        ]);
        s.waves[0][0].initial_hp = 100.;
        for extra in [None, Some("ally_buff"), Some("enemy_mark")] {
            if let Some(id) = extra {
                let mut bonus = damage_mark(&mut s, id, 0.);
                if let Effect::AddModifier { target, .. } = &mut bonus {
                    *target = Target::AbilityTarget;
                }
                let effects = &mut s.allies[0].actions[0].effects;
                if id == "ally_buff" {
                    effects.insert(0, bonus);
                } else {
                    effects.push(bonus);
                }
            }
            for primary in [None, Some(UnitId(1))] {
                let r = replay_assist(&s, primary, &[UnitId(2)], Some(UnitId(4)));
                close(state(&r, UnitId(2)).energy, 5.);
                close(state(&r, UnitId(2)).hp, 90.);
                close(state(&r, UnitId(4)).hp, 890.);
            }
        }
    }

    #[test]
    fn a_friendly_assist_can_supply_the_enemy_hit_in_a_later_segment() {
        let s = assist_scene(vec![
            damage(10., Target::AllEnemies),
            enemy_segment(),
            damage(1., Target::AbilityTarget),
        ]);
        for primary in [None, Some(UnitId(1))] {
            let r = replay_assist(&s, primary, &[UnitId(2)], None);
            close(state(&r, UnitId(2)).hp, 889.);
            close(state(&r, UnitId(4)).hp, 990.);
        }
    }

    #[test]
    fn a_complete_attack_keeps_its_primary_through_a_resource_only_tail() {
        let energy = || Effect::Energy {
            target: Target::AbilityTarget,
            amount: 5.,
        };
        let mut s = assist_scene(vec![
            energy(),
            enemy_segment(),
            damage(10., Target::AbilityTarget),
            enemy_segment(),
            energy(),
        ]);
        s.mechanics.triggers[0].event = BattleEvent::AttackCompleted;
        let r = replay_assist(&s, Some(UnitId(1)), &[UnitId(2), UnitId(3)], None);
        close(state(&r, UnitId(2)).hp, 890.);
        close(state(&r, UnitId(3)).energy, 5.);
    }

    #[test]
    fn a_chance_hit_inherits_the_selected_enemy_as_its_context() {
        for (target, draw, expected) in [
            (Target::AbilityTarget, None, 890.),
            (Target::AllEnemies, Some(UnitId(4)), 990.),
        ] {
            let s = assist_scene(vec![
                enemy_segment(),
                Effect::Chance {
                    chance: Chance::Fixed(1.),
                    target,
                    effects: vec![damage(10., Target::ContextTarget)],
                },
            ]);
            let r = replay_assist(&s, Some(UnitId(1)), &[UnitId(2)], draw);
            close(state(&r, UnitId(2)).hp, expected);
        }
    }

    #[test]
    fn after_attack_keeps_the_enemy_hit_before_an_energy_only_choice() {
        let s = scene(vec![
            damage(10., Target::AbilityTarget),
            enemy_segment(),
            Effect::Energy {
                target: Target::AbilityTarget,
                amount: 5.,
            },
        ]);
        let r = replay_assist(&s, Some(UnitId(2)), &[UnitId(3)], None);
        close(state(&r, UnitId(2)).hp, 890.);
        close(state(&r, UnitId(3)).hp, 1000.);
        close(state(&r, UnitId(3)).energy, 5.);
    }

    #[test]
    fn attack_group_and_full_attack_keep_different_hits_across_tail_choices() {
        let mut s = scene(vec![
            damage(10., Target::AbilityTarget),
            enemy_segment(),
            damage(5., Target::AbilityTarget),
            enemy_segment(),
            Effect::Energy {
                target: Target::AbilityTarget,
                amount: 5.,
            },
        ]);
        for (event, first, second) in [
            (BattleEvent::AfterAttack, 990., 895.),
            (BattleEvent::AttackCompleted, 890., 995.),
        ] {
            s.mechanics.triggers[0].event = event;
            let r = replay_assist(&s, Some(UnitId(2)), &[UnitId(3), UnitId(4)], None);
            close(state(&r, UnitId(2)).hp, first);
            close(state(&r, UnitId(3)).hp, second);
            close(state(&r, UnitId(4)).hp, 1000.);
            close(state(&r, UnitId(4)).energy, 5.);
        }
    }

    #[test]
    fn a_segmented_action_requires_a_primary_hit_in_its_first_group() {
        let mut s = scene(vec![
            damage(10., Target::EnemyLowestHp),
            Effect::AttackFinish,
            enemy_segment(),
            damage(5., Target::AbilityTarget),
            Effect::AttackFinish,
        ]);
        s.waves[0][1].initial_hp = 500.;
        // 首组打到最低生命的 B，未命中指定的 A。追击独立抽取 B，第二组打 C。
        let r = replay_assist(&s, Some(UnitId(2)), &[UnitId(4)], Some(UnitId(3)));
        close(state(&r, UnitId(2)).hp, 1000.);
        close(state(&r, UnitId(3)).hp, 390.);
        close(state(&r, UnitId(4)).hp, 995.);
    }

    #[test]
    fn an_extra_skill_also_tracks_the_first_group_before_retargeting() {
        let mut s = scene(vec![
            damage(1., Target::AbilityTarget),
            Effect::Request {
                kind: RequestKind::ExtraSkill,
                target: Target::SelfUnit,
                action: Some("extra".into()),
            },
        ]);
        s.max_actions = 4;
        s.waves[0][1].initial_hp = 500.;
        s.mechanics.triggers[0].action = Some("extra".into());
        s.allies[0].actions.push(Action {
            kind: ActionKind::Skill,
            ..action(
                "extra",
                vec![
                    damage(10., Target::EnemyLowestHp),
                    Effect::AttackFinish,
                    enemy_segment(),
                    damage(5., Target::AbilityTarget),
                    Effect::AttackFinish,
                ],
            )
        });
        let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let skip = json!({"point":"insert","choice":{"kind":"skip"}});
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":[
                skip,
                {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"strike","target":2}},
                skip, skip, skip
            ],
            "random_outcomes":[{"step":3,"actor":1,"action":"chase",
                "result":{"kind":"uniform_enemy","target":4}}]
        })).unwrap();
        let replayed = replay(&file, 42, &script).unwrap();
        let r = replayed.battle_result();
        close(state(r, UnitId(2)).hp, 999.);
        close(state(r, UnitId(3)).hp, 385.);
        close(state(r, UnitId(4)).hp, 900.);
    }

    #[test]
    fn the_first_group_cannot_inherit_a_hit_from_the_second_group() {
        let mut s = scene(vec![
            damage(10., Target::EnemyLowestHp),
            Effect::AttackFinish,
            damage(5., Target::AbilityTarget),
            Effect::AttackFinish,
        ]);
        s.max_actions = 3;
        s.waves[0][1].initial_hp = 500.;
        // 首组没有命中主目标，独立抽取 C。第二组实际命中 A，追击沿用 A。
        let r = play(&s, Some(UnitId(2)), None, Some(UnitId(4)), 2).unwrap();
        close(state(&r, UnitId(2)).hp, 895.);
        close(state(&r, UnitId(3)).hp, 490.);
        close(state(&r, UnitId(4)).hp, 900.);
    }

    #[test]
    fn a_bounce_keeps_its_frozen_landing_when_a_child_reselects_an_enemy() {
        for (selector, event, draw, hp) in [
            (
                Target::ContextTarget,
                BattleEvent::AfterAttack,
                None,
                [890., 500., 1000.],
            ),
            (
                Target::ContextTarget,
                BattleEvent::AttackCompleted,
                None,
                [890., 500., 1000.],
            ),
            (
                Target::AbilityTarget,
                BattleEvent::AfterAttack,
                None,
                [1000., 390., 1000.],
            ),
            (
                Target::AbilityTarget,
                BattleEvent::AttackCompleted,
                Some(UnitId(4)),
                [1000., 490., 900.],
            ),
        ] {
            let mut s = scene(vec![Effect::DynamicBounce {
                selection: battle_core::model::BounceSelection::BoundFirst,
                hits: battle_core::expression::Expression::Constant { value: 1. },
                repeat_factor: 1.,
                effects: vec![enemy_segment(), damage(10., selector)],
            }]);
            s.waves[0][1].initial_hp = 500.;
            s.mechanics.triggers[0].event = event;
            // 弹射落在 A，子效果把后续动作目标改为 B。两者只按实际命中继承。
            let r = play(&s, Some(UnitId(2)), None, draw, 1).unwrap();
            for (id, expected) in [UnitId(2), UnitId(3), UnitId(4)].into_iter().zip(hp) {
                close(state(&r, id).hp, expected);
            }
        }
    }

    #[test]
    fn a_dynamic_hit_keeps_the_enemy_selected_before_its_callback() {
        let mut s = scene(vec![
            enemy_segment(),
            Effect::DynamicDamage {
                scale: Scale::Attack,
                ratio: E::Constant { value: 0. },
                flat: E::Constant { value: 10. },
                hits: 1,
                can_crit: false,
                target: Target::AbilityTarget,
            },
            Effect::Energy {
                target: Target::AbilityTarget,
                amount: 5.,
            },
        ]);
        s.waves[0][1].initial_hp = 500.;
        s.mechanics.triggers.push(hook(
            UnitId(0),
            BattleEvent::BeforeAttackHit,
            Some(UnitId(0)),
            vec![
                enemy_segment(),
                Effect::Energy {
                    target: Target::AbilityTarget,
                    amount: 3.,
                },
            ],
        ));
        for event in [BattleEvent::AfterAttack, BattleEvent::AttackCompleted] {
            s.mechanics.triggers[0].event = event;
            // 监听内的 3 点给 B。返回后，本击、追击和动作后续的 5 点都给 A。
            let r = replay_assist(&s, None, &[UnitId(2)], None);
            close(state(&r, UnitId(2)).hp, 890.);
            close(state(&r, UnitId(3)).hp, 500.);
            close(state(&r, UnitId(2)).energy, 5.);
            close(state(&r, UnitId(3)).energy, 3.);
        }
    }

    #[test]
    fn invalidated_requests_neither_draw_nor_pay() {
        for reason in ["empty", "locked", "energy", "points"] {
            let mut s = scene(vec![damage(10., Target::AllEnemies)]);
            match reason {
                "empty" | "locked" => {
                    let (permission, target) = if reason == "empty" {
                        (Permission::Target, Target::AllEnemies)
                    } else {
                        (Permission::FollowUp, Target::AllAllies)
                    };
                    let restrict =
                        crate::common::restrict_turn(&mut s, "lock", permission, target, None);
                    s.mechanics.triggers.push(hook(
                        UnitId(0),
                        BattleEvent::ActionEnd,
                        Some(UnitId(0)),
                        vec![restrict],
                    ));
                }
                "energy" => s.allies[1].initial_energy = 19.,
                _ => s.ally_skill_points.initial = 0,
            }
            // 追击作废沿用已放弃的窗口，无需再提交一次跳过。
            let r = play(&s, None, None, None, 2).unwrap();
            assert_eq!(r.actions, 1, "{reason}");
            close(state(&r, UnitId(1)).energy, s.allies[1].initial_energy);
            assert_eq!(r.ally_skill_points, s.ally_skill_points.initial);
        }
    }
}
