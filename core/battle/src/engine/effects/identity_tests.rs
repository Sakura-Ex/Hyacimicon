//! 使用公开单挑场景扩展关系。每个断言的身份和数值均来自本用例的显式配置。
use super::*;
use crate::expression::Expression;
use crate::modifiers::{ModifierDefinition, PropertyChange, StackMode};
use std::sync::Arc;

const OWNER: UnitId = UnitId(0);
const FOE: UnitId = UnitId(1);
const ACTION: EffectOrigin<'_> = EffectOrigin::Action("basic");

fn duel() -> Scenario {
    crate::diagnostics::ScenarioFile::from_slice(include_bytes!("../../../examples/duel.json"))
        .unwrap()
        .battle
}

fn prepare(scene: &Scenario) -> State<'_, StandardDamage> {
    State::new(State::prepare(scene, StandardDamage).unwrap(), 7, false)
}

fn additional(attacker: Target, panel: Target) -> Effect {
    Effect::AdditionalDamageBy {
        attacker,
        panel,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element: DamageElement::Unit {
            target: Target::SelfUnit,
        },
        attack_type: AttackType::Pursued,
        can_crit: false,
        counts_as_hit: false,
        target: Target::AllEnemies,
    }
}

fn sprite_scene() -> Scenario {
    let mut scene = duel();
    let mut sprite = scene.allies[0].clone();
    sprite.id = UnitId(2);
    sprite.stats.attack = 5.;
    scene.mechanics.memosprites.push(Memosprite {
        owner: OWNER,
        unit: sprite,
        position: BattlePosition::Beyond,
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    for (id, element) in [
        (OWNER, Element::Wind),
        (FOE, Element::Ice),
        (UnitId(2), Element::Fire),
    ] {
        scene
            .mechanics
            .battle_profiles
            .insert(id, BattleProfile::new(1, None, element));
    }
    scene
}

#[test]
fn linked_actor_and_borrowed_panel_stay_bound_to_the_original_instances() {
    let scene = sprite_scene();
    let mut state = prepare(&scene);
    let template = UnitId(2);
    state.summon_memosprite(OWNER, template, None).unwrap();
    let actor = state.owned_memosprite(OWNER).unwrap();
    let partner = state
        .linked_partner(OWNER, template, "linked attack")
        .unwrap();
    assert_eq!(partner.active, Some(actor));
    assert_eq!(
        state
            .linked_partner(actor, template, "linked attack")
            .unwrap()
            .active,
        Some(OWNER)
    );

    // 用敌人的面板出手，施放者、出手者、面板持有者各不相同。
    state.fixture_primary(Some(FOE));
    let effect = additional(Target::OwnedMemosprite, Target::AbilityTarget);
    let source = state
        .damage_source(OWNER, ACTION, &effect)
        .unwrap()
        .unwrap();
    assert_eq!(
        (source.caster, source.actor(), source.panel()),
        (OWNER, actor, FOE)
    );
    assert_eq!(source.variables(), OWNER);
    for (target, expected) in [
        (Target::SelfUnit, Element::Fire),
        (Target::AbilityTarget, Element::Ice),
    ] {
        assert_eq!(
            state
                .resolve_hit_element(source, ACTION, DamageElement::Unit { target })
                .unwrap(),
            expected
        );
    }
    state.dismiss_memosprite(OWNER, template).unwrap();
    state.summon_memosprite(OWNER, template, None).unwrap();
    let replacement = state.owned_memosprite(OWNER).unwrap();
    assert_ne!(replacement, actor);
    assert!(!source.available(&state));
    assert_eq!(
        state
            .linked_partner(OWNER, template, "linked follow-up")
            .unwrap()
            .active,
        Some(replacement)
    );
    assert_eq!(state.declared_memosprite_owner(actor), Some(OWNER));
}

#[test]
fn context_and_explicit_sources_keep_different_variable_owners() {
    let scene = duel();
    let mut state = prepare(&scene);
    let context = Effect::AdditionalDamage {
        from_context: true,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Pursued,
        can_crit: false,
        counts_as_hit: false,
        target: Target::AllEnemies,
    };
    let explicit = additional(Target::ContextTarget, Target::ContextTarget);
    assert_eq!(
        state
            .damage_source(OWNER, ACTION, &context)
            .err()
            .as_deref(),
        Some("additional damage requires context target")
    );
    let frame = state.target_scope(None, 1);
    state
        .with_target_scope(FOE, frame, |state| {
            for (effect, variables) in [(&context, FOE), (&explicit, OWNER)] {
                let source = state.damage_source(OWNER, ACTION, effect)?.unwrap();
                assert_eq!((source.actor(), source.panel()), (FOE, FOE));
                assert_eq!(source.variables(), variables);
            }
            Ok(())
        })
        .unwrap();
    assert_eq!(state.target_context().target, None);
}

#[test]
fn unavailable_attacker_short_circuits_panel_binding_but_required_elation_reports_missing_source() {
    let scene = duel();
    let mut state = prepare(&scene);
    let effect = additional(Target::OwnedMemosprite, Target::ContextTarget);
    assert!(state
        .damage_source(OWNER, ACTION, &effect)
        .unwrap()
        .is_none());
    let elation = Effect::ElationDamageBy {
        source: Target::EventSource,
        element: Element::Wind,
        ratio: 1.,
        target: Target::AllEnemies,
        additional: true,
    };
    assert_eq!(
        state
            .damage_source(OWNER, ACTION, &elation)
            .err()
            .as_deref(),
        Some("missing event source unit")
    );
}

fn modifier(scene: &mut Scenario, name: &str, property: Property, value: f64) -> Effect {
    scene.mechanics.modifier_definitions.insert(
        name.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property,
                value: Expression::Constant { value },
            }],
        },
    );
    Effect::AddModifier {
        id: name.into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1. },
    }
}

#[test]
fn healing_uses_direct_target_for_relationship_and_permissions_on_both_units() {
    let part = UnitId(2);
    for (healer, blocked, expected, energy) in [
        (part, None, 80., [1., 10.]),
        (FOE, None, 75., [11., 0.]),
        (FOE, Some(FOE), 50., [0., 0.]),
        (FOE, Some(part), 50., [0., 0.]),
    ] {
        let mut scene = duel();
        scene.waves[0][0].initial_hp = 50.;
        let mut member = scene.waves[0][0].clone();
        member.id = part;
        member.stats.incoming_healing_bonus = 0.5;
        scene.waves[0][0].stats.healing_bonus = 0.25;
        scene.waves[0].push(member);
        // 分别给治疗来源和生命池主体记分。被禁止的治疗没有事件。
        scene.mechanics.triggers.push(Trigger::new(
            OWNER,
            BattleEvent::Heal,
            vec![
                Effect::Energy {
                    amount: 10.,
                    target: Target::EventSource,
                },
                Effect::Energy {
                    amount: 1.,
                    target: Target::EventTarget,
                },
            ],
        ));
        let reduced = modifier(
            &mut scene,
            "others",
            Property::IncomingHealingFromOthers,
            -0.5,
        );
        let block = modifier(
            &mut scene,
            "block",
            Property::Restrict(Permission::ReceiveHealing),
            1.,
        );
        let mut state = prepare(&scene);
        state.share_hp(FOE, &[part]).unwrap();
        state.apply_effects(part, ACTION, &[reduced]).unwrap();
        if let Some(id) = blocked {
            state.apply_effects(id, ACTION, &[block]).unwrap();
        }
        // 部位对自身施放，指定的治疗者决定治疗加成和来源，实际生命写入主体。
        state.fixture_primary(Some(healer));
        state
            .apply_effects(
                part,
                ACTION,
                &[Effect::HealBy {
                    healer: Target::AbilityTarget,
                    amount: Expression::Constant { value: 20. },
                    target: Target::SelfUnit,
                }],
            )
            .unwrap();
        assert_eq!(
            [FOE, part].map(|id| state.units[id].hp),
            [expected, expected]
        );
        assert_eq!([FOE, part].map(|id| state.units[id].energy), energy);
    }
}

#[test]
fn enemy_reserve_keeps_summoner_pool_and_healing_relations_separate() {
    let mut scene = duel();
    let template = UnitId(2);
    let mut reserve = scene.waves[0][0].clone();
    reserve.id = template;
    scene.waves[0].push(reserve);
    scene.mechanics.enemy_reserves.insert(template, FOE);
    let mut state = prepare(&scene);
    let child = state
        .summon_enemy(
            FOE,
            None,
            crate::model::EnemyPlacement::Last,
            EnemyInheritance::default(),
            1.,
        )
        .unwrap()
        .unwrap();
    assert_eq!(state.rule_id(child), template);
    assert_eq!(state.enemy_summoner(child), Some(FOE));
    assert_eq!(state.hp_recipient(child), child);
    state.fixture_primary(Some(child));
    let borrowed = [
        additional(Target::AbilityTarget, Target::SelfUnit),
        additional(Target::SelfUnit, Target::AbilityTarget),
    ]
    .map(|effect| {
        state
            .damage_source(OWNER, ACTION, &effect)
            .unwrap()
            .unwrap()
    });
    assert!(borrowed.iter().all(|roles| roles.available(&state)));
    state.share_hp(FOE, &[child]).unwrap();
    assert!(borrowed.iter().all(|roles| !roles.retains_roles(&state)));
    assert_eq!(state.hp_recipient(child), FOE);
    assert_eq!(state.enemy_summoner(child), Some(FOE));
    assert!(state.health_target(FOE).healed_by_other(&state, child));
}

fn summon_scene() -> Scenario {
    let mut scene = duel();
    let mut template = scene.allies[0].actions[0].clone();
    template.kind = ActionKind::FollowUp;
    template.sp_gain = 0;
    template.energy_gain = 0.;
    for id in ["controlled", "ordinary", "single", "controlled_single"] {
        let mut action = template.clone();
        action.id = id.into();
        if matches!(id, "single" | "controlled_single") {
            action.effects.push(Effect::DismissSummon);
        }
        if matches!(id, "controlled" | "controlled_single") {
            scene.mechanics.controlled_summons.insert(id.into(), true);
        }
        scene.mechanics.traditional_summons.push(TraditionalSummon {
            id: id.into(),
            owner: OWNER,
            speed: 80.,
            action,
        });
    }
    scene
}

#[test]
fn summoned_attack_distinguishes_execution_listener_and_unit_sources() {
    let scene = summon_scene();
    let mut state = prepare(&scene);
    state.spawn_opening_summons().unwrap();
    let unit = Source::Unit(OWNER);
    let controlled = Source::Axis(state.summons[0].axis);
    let single = Source::Axis(state.summons[2].axis);
    let controlled_single = Source::Axis(state.summons[3].axis);
    for (index, subject, source, dormant) in [
        (0, controlled, unit, false),
        (1, unit, unit, false),
        (2, single, single, true),
        (3, controlled_single, unit, true),
    ] {
        assert_eq!(state.axes[state.summons[index].axis].dormant(), dormant);
        state
            .with_source_scope(
                SourceScope::InheritPanel(Some(state.summon_listener(SummonId(index)))),
                |state| {
                    let identity = state.attack_identity(OWNER);
                    assert_eq!(identity.subject, subject);
                    assert_eq!(identity.source, source);
                    assert_eq!(source.combatant(state), Some(OWNER));
                    assert_eq!(state.current_summon_owner(), Some(OWNER));
                    assert_eq!(
                        state.execution_source(
                            OWNER,
                            state.current_summon.map(timeline::SummonCast::id)
                        ),
                        Source::Axis(state.summons[index].axis)
                    );
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(state.current_summon_owner(), None);
    }
    assert_eq!(single.unit(), None);
    assert_eq!(Source::Axis(COUNTDOWN).combatant(&state), None);
}

#[test]
fn timer_has_a_scheduling_owner_but_no_combatant() {
    let scene = duel();
    let mut state = prepare(&scene);
    state
        .set_timer(OWNER, &"wait".into(), 100., 20., None)
        .unwrap();
    let timer = state
        .axes
        .iter()
        .position(|axis| matches!(axis.kind(), AxisKind::Timer { .. }))
        .unwrap();
    assert_eq!(state.axes[timer].owner(), Some(OWNER));
    assert_eq!(Source::Axis(timer).combatant(&state), None);
    assert_eq!(
        Source::Axis(state.primary(OWNER)).combatant(&state),
        Some(OWNER)
    );
}

fn fire_profiles(scene: &mut Scenario, bonus: f64) {
    for id in [OWNER, FOE] {
        scene.mechanics.element_profiles.insert(
            id,
            crate::elements::ElementProfile {
                damage_bonus: [(Element::Fire, bonus)].into(),
                resistance: [(Element::Fire, 0.)].into(),
            },
        );
    }
}

#[test]
fn explicit_same_unit_restores_summon_and_panel_after_success_and_error() {
    let mut scene = summon_scene();
    fire_profiles(&mut scene, 0.);
    scene
        .mechanics
        .battle_profiles
        .insert(OWNER, BattleProfile::new(1, None, Element::Fire));
    let bonus = modifier(
        &mut scene,
        "summon_bonus",
        Property::SummonDamageBonus,
        0.25,
    );
    let mut state = prepare(&scene);
    state.spawn_opening_summons().unwrap();
    state.apply_effects(OWNER, ACTION, &[bonus]).unwrap();
    let mut stats = scene.allies[0].stats.clone();
    stats.attack = 7.;
    let panel = Arc::new((Element::Fire, stats));
    state
        .with_source_scope(SourceScope::Unit(Some(panel.clone())), |state| {
            let origin = SourceScope::InheritPanel(Some(state.summon_listener(SummonId(0))));
            state.with_source_scope(origin, |state| {
                // 出手者和面板都显式指定为本人，应使用实时攻击力 100，并隔离召唤增伤。
                let mut explicit = additional(Target::SelfUnit, Target::SelfUnit);
                state.apply_effects(OWNER, ACTION, std::slice::from_ref(&explicit))?;
                assert_eq!(state.units[FOE].hp, 50.);
                assert_eq!(state.current_summon_owner(), Some(OWNER));
                assert!(Arc::ptr_eq(
                    state.modifier_snapshot.as_ref().unwrap(),
                    &panel
                ));

                // 元素在切换后解析。缺少动作施放者时，错误必须向外返回并恢复现场。
                if let Effect::AdditionalDamageBy { element, .. } = &mut explicit {
                    *element = DamageElement::Unit {
                        target: Target::ActionCaster,
                    };
                }
                let result = state.apply_effects(OWNER, ACTION, &[explicit]);
                assert_eq!(result.unwrap_err(), "missing action caster");
                assert_eq!(state.current_summon_owner(), Some(OWNER));
                assert!(Arc::ptr_eq(
                    state.modifier_snapshot.as_ref().unwrap(),
                    &panel
                ));
                Ok(())
            })?;
            assert!(state.current_summon.is_none());
            assert!(Arc::ptr_eq(
                state.modifier_snapshot.as_ref().unwrap(),
                &panel
            ));
            Ok(())
        })
        .unwrap();
    assert!(state.current_summon.is_none());
    assert!(state.modifier_snapshot.is_none());
}

#[test]
fn linked_hit_uses_actor_element_caster_panel_and_separate_attack_credits() {
    let mut scene = sprite_scene();
    let sprite = UnitId(2);
    scene.allies[0].stats.attack = 20.;
    scene.allies[0].actions[0].energy_gain = 0.;
    scene.allies[0].actions[0].effects = vec![
        Effect::SummonMemosprite { id: sprite },
        Effect::AttackInstance {
            effects: vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 1.,
                hits: 1,
                can_crit: false,
                target: Target::AbilityTarget,
            }],
        },
        Effect::LinkedAttackInstance {
            memosprite: sprite,
            effects: vec![Effect::ElementalDamageBy {
                panel: Target::ActionCaster,
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 1. },
                flat: Expression::Constant { value: 0. },
                element: DamageElement::Unit {
                    target: Target::SelfUnit,
                },
                attack_type: AttackType::Direct,
                can_crit: false,
                target: Target::AbilityTarget,
            }],
        },
    ];
    fire_profiles(&mut scene, 0.5);
    scene.mechanics.triggers.push(Trigger::new(
        OWNER,
        BattleEvent::DamageResolved,
        vec![Effect::Energy {
            amount: 1.,
            target: Target::EventSource,
        }],
    ));
    let mut state = prepare(&scene);
    state
        .act(OWNER, ActionId(0), CastMode::Normal, Some(FOE))
        .unwrap();
    let partner = state.owned_memosprite(OWNER).unwrap();
    // 首击 1，忆灵以原施放者的攻击力和火属性增伤造成 20 × 1.5。
    assert_eq!(state.units[FOE].hp, 119.);
    assert_eq!(state.units[OWNER].energy, 1.);
    assert_eq!(state.units[partner].energy, 1.);
}

#[test]
fn controlled_axis_follows_the_temporary_form_and_returns_with_its_owner() {
    let mut scene = summon_scene();
    let basic = scene.allies[0].actions[0].clone();
    let exit = Action {
        id: "exit".into(),
        kind: ActionKind::FollowUp,
        sp_gain: 0,
        energy_gain: 0.,
        effects: vec![],
        ..basic.clone()
    };
    scene.allies[0].initial_energy = 100.;
    scene.allies[0].actions.push(Action {
        id: "enter".into(),
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..exit.clone()
    });
    scene.mechanics.transformations.insert(
        OWNER,
        Transformation {
            entity_id: UnitId(2),
            entity_actions: vec![basic, exit],
            enter_effects: vec![],
            returned_values: vec![],
            turns: 1,
            speed: 100.,
            speed_increment: 0.,
            speed_cap: 100.,
            speed_bonus_ratio: 0.,
            weakness: Element::Wind,
            actions: vec![("basic".into(), vec![])],
            required: Default::default(),
            finisher: "exit".into(),
            end_effects: vec![],
            renew_after_finisher: None,
            remaining_resource: "remaining".into(),
        },
    );
    let mut state = prepare(&scene);
    state.spawn_opening_summons().unwrap();
    let controlled = Source::Axis(state.summons[0].axis);
    let ordinary = Source::Axis(state.summons[1].axis);
    let original = state.summon_listener(SummonId(0));
    assert_eq!(controlled.combatant(&state), Some(OWNER));
    state
        .act(OWNER, ActionId(1), CastMode::Normal, None)
        .unwrap();
    let entity = state.form.as_ref().unwrap().entity;
    assert_ne!(entity, OWNER);
    assert_eq!(controlled.combatant(&state), Some(entity));
    assert_eq!(ordinary.combatant(&state), Some(OWNER));
    assert_eq!(state.owner_id(entity), OWNER);
    assert!(!state.health_target(OWNER).healed_by_other(&state, entity));
    assert!(state.health_target(entity).healed_by_other(&state, OWNER));
    assert_eq!(original.owner(&state), Some(entity));
    let name = &scene.mechanics.traditional_summons[0].id;
    let mut branch = state.clone();
    assert_eq!(
        branch
            .control_summon(OWNER, name, false, false)
            .unwrap_err(),
        "unknown controlled summon controlled"
    );
    branch.control_summon(entity, name, false, false).unwrap();
    branch.control_summon(entity, name, true, false).unwrap();
    let replacement = branch.summon_listener(SummonId(0));
    branch.finish_form().unwrap();
    assert_eq!(original.owner(&branch), None);
    assert_eq!(replacement.owner(&branch), Some(OWNER));
    state.finish_form().unwrap();
    assert_eq!(original.owner(&state), Some(OWNER));
    assert_eq!(controlled.combatant(&state), Some(OWNER));
}

/// 子攻击已退出后，根任务报错也要还原正在结算的命中，撤销它派生的剩余任务。
#[test]
fn failed_deferred_response_restores_the_parent_frame_and_inputs() {
    let scene = duel();
    let mut state = prepare(&scene);
    state.attack.begin_cast(OWNER);
    state.start_unit_attack(Some(FOE)).unwrap();
    state.fixture_primary(Some(FOE));
    state.damage_context.tag = Some(3);
    let energy = state.units[OWNER].energy;
    let result = state.with_hit_boundary(|state| {
        state.with_instance_attack(OWNER, ACTION, false, |state| {
            state.start_unit_attack(Some(OWNER))?;
            let event = state.attack_event_context(OWNER.into(), Some(FOE));
            let event = events::Notification::from(event).bind(state);
            state.with_event_context(event, 1, None, |state| {
                state.with_bound_target(Some(OWNER), |state| {
                    state.at_hit_end(
                        OWNER,
                        ACTION,
                        true,
                        &[
                            Effect::AtHitEnd {
                                root: true,
                                effects: vec![],
                            },
                            Effect::Energy {
                                amount: 2.,
                                target: Target::SelfUnit,
                            },
                            Effect::SetDynamicValue {
                                key: "missing".into(),
                                value: Expression::Event {
                                    field: EventValue::TargetAttackDamage,
                                },
                                target: Target::SelfUnit,
                            },
                        ],
                    )
                })
            })
        })
    });
    assert_eq!(
        result.unwrap_err(),
        "target attack damage requires damage or unit_attacked"
    );
    assert_eq!(state.attack.snapshot().unwrap().id, 1);
    assert_eq!(state.event_depth, 0);
    assert!(state.event.attack_snapshot().is_none());
    assert!(state.event_bindings().source.is_none());
    assert!(state.event_bindings().target.is_none());
    assert_eq!(state.units[OWNER].energy, energy + 2.);
    assert_eq!(state.bound_target(), Some(FOE));
    assert!(!state.in_target_response());
    assert_eq!(state.damage_context.tag, Some(3));
    assert!(state.hit_tasks.is_empty());
}

/// 行动条仍是同一槽位。只有继续沿用登记时部署的召唤物可以执行命中末尾的效果。
#[test]
fn deferred_summon_response_requires_the_registered_deployment() {
    let scene = summon_scene();
    for replaced in [false, true] {
        let mut state = prepare(&scene);
        state.spawn_opening_summons().unwrap();
        let cast = state.summon_listener(SummonId(0));
        let hp = state.units[FOE].hp;
        state
            .with_hit_boundary(|state| {
                state.with_source_scope(SourceScope::InheritPanel(Some(cast)), |state| {
                    state.at_hit_end(
                        OWNER,
                        ACTION,
                        true,
                        &[Effect::TrueDamage {
                            target: Target::AllEnemies,
                            amount: Expression::Constant { value: 1. },
                        }],
                    )
                })?;
                if replaced {
                    let id = &scene.mechanics.traditional_summons[0].id;
                    state.control_summon(OWNER, id, false, false)?;
                    state.control_summon(OWNER, id, true, false)?;
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(state.units[FOE].hp, if replaced { hp } else { hp - 1. });
        assert!(state.current_summon.is_none());
    }
}

/// 付款和响应可以暂时借走施放上下文。已开启的攻击仍按原来的轴发送命中和收尾。
#[test]
fn a_started_summon_attack_keeps_its_subject_and_source_outside_the_cast_scope() {
    use BattleEvent::{AfterBeingAttacked, AttackCompleted, Hit};
    for (index, axis, event_unit) in [(0, "controlled", true), (2, "single", false)] {
        let mut scene = summon_scene();
        for (event, subject, amount) in [
            (
                Hit,
                if event_unit {
                    OWNER.into()
                } else {
                    EventId::Axis(axis.into())
                },
                1.,
            ),
            (AfterBeingAttacked, FOE.into(), 2.),
            (AttackCompleted, EventId::Axis(axis.into()), 4.),
        ] {
            scene.mechanics.register_trigger(Trigger {
                subject: Some(subject),
                ..Trigger::new(
                    FOE,
                    event,
                    vec![
                        Effect::Energy {
                            amount,
                            target: Target::SelfUnit,
                        },
                        Effect::Energy {
                            amount,
                            target: Target::EventSource,
                        },
                    ],
                )
            });
        }
        if !event_unit {
            scene.mechanics.register_trigger(Trigger {
                subject: Some(OWNER.into()),
                ..Trigger::new(
                    FOE,
                    Hit,
                    vec![Effect::Energy {
                        amount: 8.,
                        target: Target::SelfUnit,
                    }],
                )
            });
        }
        let mut state = prepare(&scene);
        state.spawn_opening_summons().unwrap();
        let cast = state.summon_listener(SummonId(index));
        state.attack.begin_cast(OWNER);
        let cast_roles = state
            .with_source_scope(SourceScope::InheritPanel(Some(cast)), |state| {
                state.begin_effect_attack(OWNER, ACTION)?;
                Ok(state.unit_participants(OWNER))
            })
            .unwrap();
        assert!(state.current_summon.is_none());
        let actor_energy = state.units[OWNER].energy;
        let target_energy = state.units[FOE].energy;
        // 首击沿用原召唤物。第二击按付款者身份在同一帧出手，收尾仍按原轴通知。
        for roles in [cast_roles, state.unit_participants(OWNER)] {
            let pending = state
                .reserve_attack_hit(
                    roles,
                    FOE,
                    ACTION,
                    None,
                    &mut combat::DamageBatch::default(),
                )
                .unwrap()
                .unwrap();
            state
                .resolve_direct_hit(pending, Target::AllEnemies, ACTION, 1.)
                .unwrap();
        }
        state.finish_action_attack(OWNER, ACTION).unwrap();
        assert_eq!(
            state.units[FOE].energy - target_energy,
            if event_unit { 8. } else { 15. }
        );
        assert_eq!(
            state.units[OWNER].energy - actor_energy,
            if event_unit { 8. } else { 0. }
        );
    }
}
