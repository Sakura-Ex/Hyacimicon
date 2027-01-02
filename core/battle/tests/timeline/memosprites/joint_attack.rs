//! 连携如何计数由动作显式编排。技能数值取图鉴 encyclopedia-4.6.54-679438c4be1c，
//! 面板、结算顺序、费用和用于记录事件的能量变化为合成测试配置。
mod deferred;
mod interruptions;

use super::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    expression::TargetHealthField,
};

fn linked(effects: Vec<Effect>) -> Effect {
    linked_to(UnitId(2), effects)
}

fn linked_to(memosprite: UnitId, effects: Vec<Effect>) -> Effect {
    Effect::LinkedAttackInstance {
        memosprite,
        effects,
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

fn energy(amount: f64, target: Target) -> Effect {
    Effect::Energy { amount, target }
}

fn joint(effects: Vec<Effect>) -> Scenario {
    joint_with_sprite(UnitId(2), effects)
}

fn joint_with_sprite(id: UnitId, effects: Vec<Effect>) -> Scenario {
    let mut s = scene_with_sprite(id);
    s.max_av = 110.;
    s.allies[0].actions = vec![action("joint", effects)];
    s.mechanics.memosprites[0].unit.stats.speed = 1.;
    s.mechanics.memosprites[0].position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: 2,
    };
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::BattleStart,
        None,
        vec![Effect::SummonMemosprite { id }],
    ));
    s
}

#[test]
fn queued_friendly_ultimate_rechecks_the_selected_sprite_before_payment() {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
    };
    for merge in [true, false] {
        let mut s = joint(vec![Effect::RemoveModifier {
            id: "cw/status/hide".into(),
            from_any_source: true,
            target: Target::SelfUnit,
        }]);
        let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
        s.mechanics
            .triggers
            .push(hook(UnitId(0), BattleEvent::BattleStart, None, vec![hide]));
        s.allies[0].initial_energy = 20.;
        s.allies[0].actions.push(Action {
            kind: ActionKind::Ultimate,
            energy_cost: 20.,
            ..action(
                "aid",
                vec![area_energy(TargetPattern::Single, TargetSide::Friendly, 7.)],
            )
        });
        s.mechanics
            .ally_action_rules
            .entry(UnitId(0))
            .or_default()
            .entry("aid".into())
            .or_default()
            .merge_memosprite = merge;
        let mut b = BattleSession::new_player(&s, 42).unwrap();
        let mut turn = false;
        let mut queued = false;
        while let BattleStep::Decision(d) = b.advance().unwrap() {
            let (id, point, op) = (d.id, d.point, d.legal[0].clone());
            if point == DecisionPoint::NormalTurn {
                turn = true;
                b.submit(id, Some(op)).unwrap();
            } else if turn && !queued {
                assert_eq!(point, DecisionPoint::Insert);
                assert_eq!(b.legal_primary_targets(id, &op).unwrap(), [UnitId(2)]);
                b.submit_targeted(id, op, UnitId(2)).unwrap();
                queued = true;
            } else {
                b.submit(id, None).unwrap();
            }
        }
        assert!(queued);
        let result = b.into_result().unwrap();
        close(
            state(&result, UnitId(0)).energy,
            if merge { 20. } else { 0. },
        );
        close(
            state(&result, UnitId(2)).energy,
            if merge { 0. } else { 7. },
        );
    }
}

fn quantum(ratio: f64) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Multiply {
            left: Expression::TargetHealth {
                target: Target::ActionCaster,
                field: TargetHealthField::MaxHp,
            }
            .into(),
            right: Expression::Constant { value: ratio }.into(),
        },
        element: DamageElement::Fixed {
            element: Element::Quantum,
        },
        attack_type: AttackType::Direct,
        can_crit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn only_the_caster_receives_basic_skill_and_assist_bonuses() {
    use battle_core::modifiers::{
        HitFilter, HitStat, ModifierDefinition, Property, PropertyChange, StackMode,
    };
    let attacks = HitFilter::Attacks {
        basic: true,
        skill: true,
        ultimate: false,
        insert: false,
    };
    for (kind, filter, partner_damage) in [
        (ActionKind::Basic, HitFilter::Any, 300.),
        (ActionKind::Basic, attacks, 200.),
        (ActionKind::Skill, attacks, 200.),
        (ActionKind::Skill, HitFilter::Assist, 200.),
    ] {
        let buff = Effect::AddModifier {
            id: "cast_bonus".into(),
            target: Target::SelfUnit,
            stacks: Expression::Constant { value: 1. },
        };
        let mut s = joint(vec![
            buff.clone(),
            Effect::AttackInstance {
                effects: vec![damage(100., Target::AbilityTarget)],
            },
            linked(vec![damage(200., Target::AbilityTarget)]),
        ]);
        s.allies[0].actions[0].kind = kind;
        if filter == HitFilter::Assist {
            s.mechanics.assist_skills.insert(
                UnitId(0),
                AssistSkill {
                    action: "joint".into(),
                    charges: "charges".into(),
                    flag_turns: "flag".into(),
                    self_use: "self".into(),
                    partner_index: "partner".into(),
                    self_free: true,
                    ..Default::default()
                },
            );
        }
        s.mechanics.modifier_definitions.insert(
            "cast_bonus".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::HitBonus {
                        filter,
                        stat: HitStat::Damage,
                    },
                    value: Expression::Constant { value: 0.5 },
                }],
            },
        );
        s.mechanics.triggers.push(hook(
            UnitId(2),
            BattleEvent::MemospriteEnter,
            Some(UnitId(2)),
            vec![buff],
        ));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 1000. - 150. - partner_damage);
    }
}

#[test]
fn castorice_joint_skill_pays_once_and_uses_the_casters_max_hp_for_both_sources() {
    // characters-034，前台 1407020901「骸爪，冥龙之环拥」。按队员身份扣血，排除死龙。
    let mut effects: Vec<_> = (0..2)
        .map(|index| Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Ally(UnitId(index)),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::ConsumeHp {
                cost: HpCost::Current { ratio: 0.15 },
                minimum_hp: 1.,
                target: Target::ContextTarget,
            }],
        })
        .collect();
    effects.extend([
        Effect::AttackInstance {
            effects: vec![quantum(0.4)],
        },
        linked_to(UnitId(5), vec![quantum(0.6)]),
    ]);
    let mut s = joint_with_sprite(UnitId(5), effects);
    s.allies[0].initial_hp = 800.;
    s.allies[0].actions[0].kind = ActionKind::Skill;
    s.allies[0].actions[0].sp_cost = 1;
    s.ally_skill_points.initial = 2;
    let mut witness = unit(UnitId(1), 1.);
    witness.initial_hp = 500.;
    s.allies.push(witness);
    s.waves[0] = [UnitId(2), UnitId(3), UnitId(4)]
        .map(|id| unit(id, 1.))
        .to_vec();
    for (enemy, hp) in s.waves[0].iter_mut().zip([500., 1200., 2000.]) {
        enemy.initial_hp = hp;
        enemy.stats.max_hp = 2000.;
    }
    for (id, bonus) in [
        (UnitId(0), 0.25),
        (UnitId(5), 0.5),
        (UnitId(2), 0.),
        (UnitId(3), 0.),
        (UnitId(4), 0.),
    ] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Quantum, bonus)].into(),
                resistance: [(Element::Quantum, 0.)].into(),
            },
        );
    }
    for source in [UnitId(0), UnitId(5)] {
        let record = |key: &str, field| Effect::SetDynamicValue {
            key: key.into(),
            value: Expression::Event { field },
            target: Target::SelfUnit,
        };
        s.mechanics.triggers.extend([
            hook(
                source,
                BattleEvent::Hit,
                Some(source),
                vec![energy(1., Target::EventSource)],
            ),
            hook(
                source,
                BattleEvent::Kill,
                Some(source),
                vec![energy(10., Target::EventSource)],
            ),
            hook(
                source,
                BattleEvent::AfterAttack,
                Some(source),
                vec![
                    energy(2., Target::ActionCaster),
                    record("attack", EventValue::AttackId),
                    record("hits", EventValue::HitIndex),
                    record("targets", EventValue::TargetCount),
                ],
            ),
        ]);
    }
    for (event, amount) in [
        (BattleEvent::ActionStart, 10.),
        (BattleEvent::ActionEnd, 10.),
        (BattleEvent::SkillPointsSpent, 10.),
        (BattleEvent::AfterAttack, 1.),
    ] {
        s.mechanics.triggers.push(hook(
            UnitId(1),
            event,
            None,
            vec![energy(amount, Target::SelfUnit)],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    assert_eq!(r.ally_skill_points, 1);
    let owner = state(&r, UnitId(0));
    let sprite = state(&r, UnitId(5));
    close(owner.hp, 680.);
    close(state(&r, UnitId(1)).hp, 425.);
    close(sprite.hp, 100.);
    close(state(&r, UnitId(1)).energy, 32.);
    // 主人 1000 × 40% × 1.25 = 500，忆灵 1000 × 60% × 1.5 = 900，各击杀一人。
    close(state(&r, UnitId(2)).hp, 0.);
    close(state(&r, UnitId(3)).hp, 0.);
    close(state(&r, UnitId(4)).hp, 600.);
    close(owner.energy, 17.);
    close(sprite.energy, 12.);
    for (source, id, hits) in [(owner, 1., 3.), (sprite, 2., 2.)] {
        close(source.dynamic_values[&"attack".into()], id);
        close(source.dynamic_values[&"hits".into()], hits);
        close(source.dynamic_values[&"targets".into()], hits);
    }
}

#[test]
fn sprite_can_call_its_owner_and_resume_its_original_target_and_attack() {
    let mut s = joint(vec![]);
    s.max_av = 60.;
    s.allies[0].stats.speed = 1.;
    s.allies[0].stats.attack = 29.;
    let sprite = &mut s.mechanics.memosprites[0].unit;
    sprite.stats.speed = 200.;
    sprite.stats.attack = 13.;
    sprite.actions = vec![action(
        "reply",
        vec![Effect::AttackInstance {
            effects: vec![
                damage(1., Target::AbilityTarget),
                Effect::WithEnemyTargets {
                    selection: EnemyTargetSelection::All,
                    effects: vec![
                        linked(vec![
                            energy(2., Target::SelfUnit),
                            energy(3., Target::ActionCaster),
                            Effect::DynamicDamage {
                                scale: Scale::Attack,
                                ratio: Expression::Constant { value: 1. },
                                flat: Expression::TargetAttribute {
                                    target: Target::ActionCaster,
                                    stat: Attribute::Attack,
                                    read: Read::Total,
                                },
                                hits: 1,
                                can_crit: false,
                                target: Target::ContextTarget,
                            },
                        ]),
                        energy(1., Target::ContextTarget),
                    ],
                },
                damage(2., Target::AbilityTarget),
                energy(4., Target::SelfUnit),
            ],
        }],
    )];
    for source in [UnitId(0), UnitId(2)] {
        s.mechanics.triggers.push(hook(
            source,
            BattleEvent::AfterAttack,
            Some(source),
            vec![Effect::DynamicEnergy {
                amount: Expression::Event {
                    field: EventValue::HitIndex,
                },
                target: Target::SelfUnit,
            }],
        ));
    }
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, UnitId(1)).hp, 1000. - 1. - (29. + 13.) - 2.);
    close(state(&r, UnitId(1)).energy, 1.);
    close(state(&r, UnitId(0)).energy, 2. + 1.);
    close(state(&r, UnitId(2)).energy, 3. + 4. + 2.);
}

#[test]
fn each_counter_uses_its_own_attacker_and_the_original_queued_follow_up_still_waits() {
    let mut s = joint(vec![
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AbilityTarget)],
        },
        linked(vec![damage(20., Target::AbilityTarget)]),
        Effect::RequestLinkedFollowUp {
            memosprite: UnitId(2),
            action: "assist".into(),
        },
    ]);
    let follow = |id: &str, amount| Action {
        kind: ActionKind::FollowUp,
        ..action(id, vec![damage(amount, Target::AbilityTarget)])
    };
    s.mechanics.memosprites[0]
        .unit
        .actions
        .push(follow("assist", 30.));
    s.waves[0][0]
        .actions
        .extend([follow("first", 7.), follow("second", 8.)]);
    let counter = |id: &str| Effect::RequestCounter { action: id.into() };
    s.mechanics.triggers.push(Trigger {
        action: Some("joint".into()),
        ..hook(
            UnitId(1),
            BattleEvent::AfterBeingAttacked,
            Some(UnitId(1)),
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expression::Event {
                        field: EventValue::AttackId,
                    },
                    comparison: Comparison::Equal,
                    right: Expression::Constant { value: 1. },
                },
                then_effects: vec![counter("first")],
                else_effects: vec![counter("second")],
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 4);
    close(state(&r, UnitId(0)).hp, 993.);
    close(state(&r, UnitId(2)).hp, 92.);
    close(state(&r, UnitId(1)).hp, 940.);
}

fn two_enemy_joint(effects: Vec<Effect>) -> Scenario {
    let mut s = joint_with_sprite(UnitId(3), effects);
    s.max_actions = 1;
    s.allies[0].initial_hp = 800.;
    s.waves[0][0].initial_hp = 500.;
    s.waves[0].push(unit(UnitId(2), 1.));
    s
}

fn controlled_joint(effects: Vec<Effect>) -> Scenario {
    let mut s = two_enemy_joint(effects);
    let control = timed_status(
        &mut s,
        "control",
        StatusKind::Control,
        1,
        &[],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.mechanics
        .control_basics
        .insert("cw/status/control".into());
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::BattleStart,
        None,
        vec![control],
    ));
    s
}

fn controlled_derived_hit(partner: bool, source: Target, target: Target) -> Scenario {
    let effects = vec![Effect::Conditional {
        condition: Condition::Any {
            conditions: vec![
                Condition::HasSelectableEnemy,
                Condition::IsNormalEnemy {
                    target: Target::AbilityTarget,
                },
            ],
        },
        then_effects: vec![Effect::DerivedDamage {
            source,
            amount: Expression::Constant { value: 7. },
            final_formula: FinalFormulaType::ByBaseDamage,
            target,
        }],
        else_effects: vec![],
    }];
    let opening = if partner {
        linked_to(UnitId(3), effects)
    } else {
        Effect::AttackInstance { effects }
    };
    let mut s = controlled_joint(vec![opening, damage(100., Target::EnemyRandomUniform)]);
    // 槽 0 费用不足，只有施放者的动作表具备槽 1。
    s.allies[0].actions.insert(
        0,
        Action {
            sp_cost: 1,
            ..action("locked", vec![damage(400., Target::AbilityTarget)])
        },
    );
    s.mechanics
        .battle_profiles
        .insert(UnitId(3), BattleProfile::new(3, None, Element::Fire));
    s
}

fn controlled_enemy_hp(s: &Scenario) -> [f64; 2] {
    // 种子 3 的首次均匀抽取命中 2 号，第二次命中 1 号。
    let r = simulate(s, 3).unwrap();
    [state(&r, UnitId(1)).hp, state(&r, UnitId(2)).hp]
}

fn recall_at_attack_start(s: &mut Scenario) {
    s.mechanics.triggers.push(Trigger {
        uses: 1,
        ..hook(
            UnitId(0),
            BattleEvent::AttackStart,
            Some(UnitId(0)),
            vec![Effect::DismissMemosprite { id: UnitId(3) }],
        )
    });
}

#[test]
fn controlled_missing_derived_source_preserves_the_first_draw() {
    let remaining = [false, true].map(|partner| {
        let mut s = controlled_derived_hit(partner, Target::OwnedMemosprite, Target::AbilityTarget);
        // 本人未召唤忆灵。搭档在场时，查的是搭档自己名下的忆灵。
        if !partner {
            s.mechanics
                .triggers
                .retain(|t| !matches!(t.effects.as_slice(), [Effect::SummonMemosprite { .. }]));
        }
        controlled_enemy_hp(&s)
    });
    assert_eq!(remaining, [[500., 900.]; 2]);
}

#[test]
fn controlled_derived_hit_checks_the_source_after_attack_start() {
    let mut s = controlled_derived_hit(false, Target::OwnedMemosprite, Target::AbilityTarget);
    assert_eq!(controlled_enemy_hp(&s), [400., 993.]);
    recall_at_attack_start(&mut s);
    assert_eq!(controlled_enemy_hp(&s), [500., 900.]);
}

#[test]
fn controlled_derived_source_can_read_the_primary_first() {
    let mut s = controlled_derived_hit(true, Target::AbilityTarget, Target::ActionCaster);
    s.mechanics
        .battle_profiles
        .insert(UnitId(2), BattleProfile::new(2, None, Element::Fire));
    let r = simulate(&s, 3).unwrap();
    close(state(&r, UnitId(0)).hp, 793.);
    close(state(&r, UnitId(1)).hp, 400.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

#[test]
fn controlled_recalled_elation_panel_leaves_the_first_draw_for_the_next_hit() {
    let mut s = controlled_joint(vec![
        Effect::ElationDamageBy {
            source: Target::OwnedMemosprite,
            element: Element::Fire,
            ratio: 1.,
            target: Target::AbilityTarget,
            additional: false,
        },
        damage(100., Target::EnemyRandomUniform),
    ]);
    s.allies[0].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("show", vec![])
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 1.,
        base_damage: 100.,
        performers: vec![AhaPerformer {
            owner: UnitId(0),
            action: "show".into(),
            promoted_action: None,
            number: 1,
        }],
        ..Default::default()
    });
    recall_at_attack_start(&mut s);
    assert_eq!(controlled_enemy_hp(&s), [500., 900.]);
}

#[test]
fn controlled_recalled_elemental_panel_preserves_the_first_target_draw() {
    let mut s = controlled_joint(vec![
        Effect::ElementalDamageBy {
            panel: Target::OwnedMemosprite,
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 1. },
            flat: Expression::Constant { value: 0. },
            element: DamageElement::RandomAll,
            attack_type: AttackType::Direct,
            can_crit: true,
            target: Target::AbilityTarget,
        },
        damage(100., Target::EnemyRandomUniform),
    ]);
    recall_at_attack_start(&mut s);
    assert_eq!(controlled_enemy_hp(&s), [500., 900.]);
}

#[test]
fn a_controlled_partner_reselects_before_the_casters_first_primary_read() {
    let s = controlled_joint(vec![
        linked_to(
            UnitId(3),
            vec![
                Effect::SelectNextEnemy {
                    target: Target::EnemyLowestHp,
                },
                damage(10., Target::AbilityTarget),
            ],
        ),
        damage(20., Target::AbilityTarget),
        damage(100., Target::EnemyRandomUniform),
    ]);
    // 搭档选中低血量的 1 号，两人沿用该目标。种子 3 的首次抽取留给最后的随机命中。
    assert_eq!(controlled_enemy_hp(&s), [470., 900.]);
}

fn taunt_caster(s: &mut Scenario) {
    let taunt = timed_status(
        s,
        "taunt",
        StatusKind::Debuff,
        2,
        &[Property::ForcedTaunt],
        None,
        Target::EnemyLowestHp,
    )
    .unwrap();
    s.mechanics
        .triggers
        .push(hook(UnitId(2), BattleEvent::BattleStart, None, vec![taunt]));
}

#[test]
fn linked_reselection_uses_the_casters_primary_permissions_and_taunt() {
    for controlled in [false, true] {
        for taunt in [false, true] {
            let effects = vec![
                linked_to(
                    UnitId(3),
                    vec![
                        Effect::SelectNextEnemy {
                            target: Target::EnemyLowestHp,
                        },
                        damage(10., Target::AbilityTarget),
                    ],
                ),
                damage(20., Target::AbilityTarget),
            ];
            let mut s = if controlled {
                controlled_joint(effects)
            } else {
                two_enemy_joint(effects)
            };
            if taunt {
                taunt_caster(&mut s);
            } else {
                let hide = crate::common::restrict_turn(
                    &mut s,
                    "hide",
                    Permission::PrimaryTarget,
                    Target::SelfUnit,
                    None,
                );
                s.mechanics.register_trigger(Trigger::new(
                    UnitId(1),
                    BattleEvent::BattleStart,
                    vec![hide],
                ));
            }
            assert_eq!(
                controlled_enemy_hp(&s),
                [500., 970.],
                "controlled={controlled}, taunt={taunt}"
            );
        }
    }
}

#[test]
fn linked_scoring_only_inherits_the_casters_taunt_for_a_primary_choice() {
    let score = |manual, amount| Effect::WithScoredEnemy {
        key: "score".into(),
        manual,
        effects: vec![damage(amount, Target::ContextTarget)],
    };
    let mut s = controlled_joint(vec![linked_to(
        UnitId(3),
        vec![score(true, 10.), score(false, 20.)],
    )]);
    s.mechanics
        .dynamic_values
        .insert(UnitId(1), [("score".into(), 1.)].into());
    taunt_caster(&mut s);
    assert_eq!(controlled_enemy_hp(&s), [480., 990.]);
}

#[test]
fn controlled_partner_opens_before_the_random_hit() {
    let s = controlled_joint(vec![
        linked_to(UnitId(3), vec![damage(10., Target::AbilityTarget)]),
        damage(100., Target::EnemyRandomUniform),
    ]);
    let r = simulate(&s, 3).unwrap();
    assert_eq!(
        [state(&r, UnitId(1)).hp, state(&r, UnitId(2)).hp],
        [400., 990.]
    );
}

#[test]
fn controlled_partner_only_attack_uses_the_casters_taunt() {
    let mut s = controlled_joint(vec![linked_to(
        UnitId(3),
        vec![damage(10., Target::AbilityTarget)],
    )]);
    // 前一槽费用不足，搭档自己的动作表也没有施放者选中的槽。
    s.allies[0].actions.insert(
        0,
        Action {
            energy_cost: 1.,
            ..idle()
        },
    );
    taunt_caster(&mut s);
    // 攻击开始应已绑定 2 号。嘲讽保留种子 3 的第一次抽取，监听器也选到 2 号。
    s.mechanics.triggers.push(hook(
        UnitId(3),
        BattleEvent::AttackStart,
        Some(UnitId(3)),
        vec![
            energy(1., Target::EventTarget),
            energy(2., Target::EnemyRandomUniform),
        ],
    ));
    let r = simulate(&s, 3).unwrap();
    close(state(&r, UnitId(1)).hp, 500.);
    close(state(&r, UnitId(2)).hp, 990.);
    close(state(&r, UnitId(2)).energy, 3.);
}

fn redirect_basic_to_reserve(s: &mut Scenario) {
    s.mechanics.queue_capacity = Some(1);
    s.mechanics.enemy_reserves.insert(UnitId(2), UnitId(1));
    damage_mark(s, "duel", 0.);
    s.mechanics.detached_formations.insert(
        UnitId(1),
        DetachedFormation {
            members: [UnitId(2)].into(),
            participant_status: "duel".into(),
            redirect: vec![ActionKind::Basic],
        },
    );
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::BattleStart,
        None,
        vec![Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::Last,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    ));
}

#[test]
fn linked_attack_checks_the_hitters_formation_after_the_caster_selects() {
    for (manual, picked, hp) in [
        (true, UnitId(2), [500., 980.]),
        (false, UnitId(1), [490., 980.]),
    ] {
        let mut s = controlled_joint(vec![
            linked_to(
                UnitId(3),
                vec![Effect::WithScoredEnemy {
                    key: "score".into(),
                    manual,
                    effects: vec![
                        Effect::SetDynamicValue {
                            key: "selected_health".into(),
                            value: Expression::TargetHealth {
                                target: Target::ContextTarget,
                                field: TargetHealthField::MaxHp,
                            },
                            target: Target::SelfUnit,
                        },
                        energy(7., Target::ContextTarget),
                        damage(10., Target::ContextTarget),
                    ],
                }],
            ),
            damage(20., Target::AbilityTarget),
        ]);
        redirect_basic_to_reserve(&mut s);
        let result = simulate(&s, 3).unwrap();
        // 原落点仍供表达式和普通效果读取。搭档只能击中自己所在阵列的敌人。
        close(
            state(&result, UnitId(3)).dynamic_values[&"selected_health".into()],
            1000.,
        );
        close(state(&result, picked).energy, 7.);
        assert_eq!(
            [state(&result, UnitId(1)).hp, state(&result, UnitId(2)).hp],
            hp
        );
    }
}

#[test]
fn selected_enemy_rechecks_target_permission_but_explicit_inclusive_area_can_hit() {
    let mut s = joint(vec![]);
    let lock = restrict_turn(
        &mut s,
        "hide",
        Permission::Target,
        Target::ContextTarget,
        None,
    );
    let mut area = TargetSelection::new(TargetSide::Opposing);
    area.area = TargetArea::AllIncludingUnselectable;
    s.allies[0].actions[0].effects = vec![
        Effect::WithScoredEnemy {
            key: "score".into(),
            manual: true,
            effects: vec![lock, damage(50., Target::ContextTarget)],
        },
        Effect::WithTargets {
            selection: area,
            effects: vec![damage(7., Target::ContextTarget)],
        },
    ];
    let result = simulate(&s, 3).unwrap();
    close(state(&result, UnitId(1)).hp, 993.);
}

#[test]
fn controlled_partner_cannot_reach_the_casters_redirected_target() {
    for reselect in [false, true] {
        check_redirected_partner(reselect);
    }
}

fn check_redirected_partner(reselect: bool) {
    let mut effects = Vec::new();
    if reselect {
        effects.push(Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        });
    }
    effects.push(damage(10., Target::AbilityTarget));
    let mut s = controlled_joint(vec![
        linked_to(UnitId(3), effects),
        damage(20., Target::AbilityTarget),
    ]);
    redirect_basic_to_reserve(&mut s);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::AttackStart,
        Some(UnitId(3)),
        vec![energy(1., Target::SelfUnit)],
    ));
    let r = simulate(&s, 3).unwrap();
    // 已绑定时搭档不出手。搭档先重选时进入攻击，只有施放者能命中副阵列。
    close(state(&r, UnitId(0)).energy, if reselect { 1. } else { 0. });
    close(state(&r, UnitId(1)).hp, 500.);
    close(state(&r, UnitId(2)).hp, 980.);
}

#[test]
fn controlled_partner_cannot_consume_a_draw_while_blocked() {
    let mut s = controlled_joint(vec![
        linked_to(UnitId(3), vec![damage(10., Target::AbilityTarget)]),
        damage(100., Target::EnemyRandomUniform),
    ]);
    let lock = restrict_turn(&mut s, "lock", Permission::Action, Target::SelfUnit, None);
    s.mechanics.triggers.push(hook(
        UnitId(3),
        BattleEvent::MemospriteEnter,
        Some(UnitId(3)),
        vec![lock],
    ));
    let r = simulate(&s, 3).unwrap();
    close(state(&r, UnitId(1)).hp, 500.);
    close(state(&r, UnitId(2)).hp, 900.);
}

#[test]
fn controlled_partner_draws_only_inside_the_triggered_branch() {
    for (chance, expected) in [(0., [500., 900.]), (1., [400., 990.])] {
        let s = controlled_joint(vec![
            linked_to(
                UnitId(3),
                vec![Effect::Chance {
                    chance: Chance::Fixed(chance),
                    target: Target::SelfUnit,
                    effects: vec![damage(10., Target::AbilityTarget)],
                }],
            ),
            damage(100., Target::EnemyRandomUniform),
        ]);
        let r = simulate(&s, 3).unwrap();
        assert_eq!([state(&r, UnitId(1)).hp, state(&r, UnitId(2)).hp], expected);
    }
}

#[test]
fn controlled_partner_reuses_the_primary_or_cancels_if_it_died() {
    for (initial, remaining, gain) in [(1000., 970., 5.), (10., 0., 0.)] {
        let mut s = controlled_joint(vec![
            Effect::AttackInstance {
                effects: vec![damage(10., Target::AbilityTarget)],
            },
            linked_to(
                UnitId(3),
                vec![
                    energy(5., Target::ActionCaster),
                    damage(20., Target::AbilityTarget),
                ],
            ),
            damage(100., Target::EnemyRandomUniform),
        ]);
        s.waves[0][1].initial_hp = initial;
        let r = simulate(&s, 3).unwrap();
        close(state(&r, UnitId(0)).energy, gain);
        close(state(&r, UnitId(1)).hp, 400.);
        close(state(&r, UnitId(2)).hp, remaining);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn a_partner_only_skill_binds_the_manual_target_but_a_listener_attack_has_no_primary() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let mut s = joint_with_sprite(
        UnitId(5),
        vec![linked_to(
            UnitId(5),
            vec![damage(10., Target::AbilityTarget)],
        )],
    );
    s.waves[0][0].initial_hp = 100.;
    s.waves[0].extend([unit(UnitId(3), 1.), unit(UnitId(4), 1.)]);
    s.max_actions = 3;
    let mut hunter = unit(UnitId(1), 1.);
    hunter.actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("chase", vec![damage(100., Target::AbilityTarget)])
    });
    s.allies.push(hunter);
    crate::common::number_enemies(&mut s);
    s.mechanics.triggers.extend([
        Trigger {
            uses: 1,
            ..hook(
                UnitId(5),
                BattleEvent::AttackStart,
                Some(UnitId(5)),
                vec![Effect::AttackInstance {
                    effects: vec![damage(5., Target::AllEnemies)],
                }],
            )
        },
        hook(
            UnitId(1),
            BattleEvent::AfterAttack,
            Some(UnitId(5)),
            vec![Effect::RequestFollowUpOnAllyAttack {
                action: "chase".into(),
            }],
        ),
    ]);
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version":1,
        "steps":[
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"normal_turn","choice":{"kind":"action","actor":0,"action":"joint","target":3}},
            {"point":"insert","choice":{"kind":"skip"}},
            {"point":"insert","choice":{"kind":"skip"}}
        ],
        "random_outcomes":[
            {"step":2,"actor":1,"action":"chase","result":{"kind":"uniform_enemy","target":4}}
        ]
    })).unwrap();
    let replay = replay(&file, 42, &script).unwrap();
    let r = replay.battle_result();
    close(state(r, UnitId(2)).hp, 95.);
    close(state(r, UnitId(3)).hp, 885.);
    close(state(r, UnitId(4)).hp, 895.);
}

#[test]
fn interrupted_partner_does_not_report_a_completed_effect() {
    let owner = UnitId(0);
    let sprite = UnitId(2);
    let hit = damage(9., Target::AllEnemies);
    let mut s = joint(vec![linked(vec![hit.clone()])]);
    s.mechanics.register_trigger(Trigger::new(
        owner,
        hit.on_start(),
        vec![Effect::DismissMemosprite { id: sprite }],
    ));
    s.mechanics.register_trigger(Trigger::new(
        owner,
        hit.on_end(),
        vec![energy(10., Target::SelfUnit)],
    ));
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).hp, 1000.);
    close(state(&r, owner).energy, 0.);
}

#[test]
fn inactive_and_controlled_partners_do_not_steal_a_live_partners_attack() {
    for mode in ["absent", "dismissed", "dead", "blocked", "follow_up"] {
        let mut s = joint(vec![linked(vec![damage(9., Target::AbilityTarget)])]);
        let effect = match mode {
            "absent" => {
                s.mechanics.triggers.clear();
                None
            }
            "dismissed" => Some(Effect::DismissMemosprite { id: UnitId(2) }),
            "dead" => Some(damage(200., Target::SelfUnit)),
            _ => {
                let lock = if mode == "blocked" {
                    Permission::Action
                } else {
                    Permission::FollowUp
                };
                Some(crate::common::restrict_turn(
                    &mut s,
                    "lock",
                    lock,
                    Target::SelfUnit,
                    None,
                ))
            }
        };
        if let Some(effect) = effect {
            s.mechanics.triggers.push(hook(
                UnitId(2),
                BattleEvent::MemospriteEnter,
                Some(UnitId(2)),
                vec![effect],
            ));
        }
        s.mechanics.triggers.push(Trigger {
            action: Some("joint".into()),
            ..hook(
                UnitId(0),
                BattleEvent::AttackStart,
                Some(UnitId(2)),
                vec![energy(1., Target::SelfUnit)],
            )
        });
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, 1, "{mode}");
        // 连携是原动作中的攻击。仅禁用追加攻击时仍可参与。
        let expected = if mode == "follow_up" { 1. } else { 0. };
        close(state(&r, UnitId(0)).energy, expected);
        close(state(&r, UnitId(1)).hp, 1000. - 9. * expected);
    }
}

#[test]
fn lost_primary_cancels_the_bound_partner_attack_without_selecting_a_survivor() {
    let mut s = joint_with_sprite(
        UnitId(3),
        vec![
            Effect::AttackInstance {
                effects: vec![damage(30., Target::AbilityTarget)],
            },
            linked_to(
                UnitId(3),
                vec![
                    energy(5., Target::ActionCaster),
                    damage(20., Target::AbilityTarget),
                ],
            ),
        ],
    );
    s.waves[0][0].initial_hp = 20.;
    s.waves[0].push(unit(UnitId(2), 1.));
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, UnitId(1)).alive);
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, UnitId(0)).energy, 0.);
}

#[test]
fn caster_reference_expires_with_the_action() {
    let mut s = joint(vec![energy(3., Target::ActionCaster)]);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TurnEnd,
        Some(UnitId(0)),
        vec![energy(7., Target::ActionCaster)],
    ));
    close(state(&simulate(&s, 42).unwrap(), UnitId(0)).energy, 3.);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::TurnEnd,
        Some(UnitId(0)),
        vec![Effect::DynamicEnergy {
            amount: Expression::TargetHealth {
                target: Target::ActionCaster,
                field: TargetHealthField::MaxHp,
            },
            target: Target::SelfUnit,
        }],
    ));
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("missing action caster"));
}

#[test]
fn foreign_actions_listeners_and_recursive_linked_sources_cannot_impersonate_the_caster() {
    let assist = linked(vec![damage(10., Target::AbilityTarget)]);
    let mut foreign = joint_with_sprite(UnitId(3), vec![]);
    let mut outsider = unit(UnitId(1), 150.);
    outsider.actions = vec![action(
        "other",
        vec![linked_to(
            UnitId(3),
            vec![damage(10., Target::AbilityTarget)],
        )],
    )];
    foreign.allies.push(outsider);
    crate::common::number_enemies(&mut foreign);
    assert!(simulate(&foreign, 42)
        .unwrap_err()
        .contains("invalid linked attack requester"));

    let mut listener = joint(vec![damage(10., Target::AbilityTarget)]);
    listener.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::AfterAttack,
        Some(UnitId(0)),
        vec![assist.clone()],
    ));
    let recursive = joint(vec![linked(vec![assist.clone()])]);
    let mut summon = joint(vec![]);
    summon
        .mechanics
        .traditional_summons
        .push(TraditionalSummon {
            owner: UnitId(0),
            id: "traditional".into(),
            speed: 150.,
            action: Action {
                kind: ActionKind::FollowUp,
                ..action("borrow", vec![assist.clone()])
            },
        });
    let mut counter = joint_with_sprite(UnitId(3), vec![]);
    let line = |row| BattlePosition::Line { row, slot: 0 };
    counter.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        ..action("counter", vec![damage(20., Target::AbilityTarget)])
    });
    counter.allies.push(unit(UnitId(1), 1.));
    crate::common::number_enemies(&mut counter);
    counter.mechanics.ally_positions = vec![line(BattleRow::Back), line(BattleRow::Front)];
    counter.waves[0][0].stats.speed = 150.;
    counter.waves[0][0].actions = vec![action("enemy_hit", vec![damage(1., Target::AllEnemies)])];
    counter.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::AfterFrontCharacterAttacked,
        None,
        vec![Effect::RequestCounterOnAllyAttacked {
            action: "counter".into(),
            on_invalid: CounterFallback::Cancel,
            on_queued: vec![linked_to(
                UnitId(3),
                vec![damage(10., Target::AbilityTarget)],
            )],
        }],
    ));
    for s in [listener, recursive, counter, summon] {
        let err = simulate(&s, 42).unwrap_err();
        assert!(err.contains("requires the caster's own action"), "{err}");
    }
}

#[test]
fn lethal_linked_hit_sees_both_attackers_damage_for_this_target() {
    let mut s = joint(vec![
        Effect::AttackInstance {
            effects: vec![damage(10., Target::AbilityTarget)],
        },
        linked(vec![damage(20., Target::AbilityTarget)]),
    ]);
    s.waves[0][0].initial_hp = 25.;
    s.mechanics.register_trigger(hook(
        UnitId(1),
        BattleEvent::DeathRattle,
        None,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::JointAttack,
            },
            then_effects: vec![Effect::SetDynamicValue {
                key: "joint".into(),
                target: Target::EventTarget,
                value: Expression::Event {
                    field: EventValue::TargetAttackDamage,
                },
            }],
            else_effects: vec![],
        }],
    ));
    close(
        state(&simulate(&s, 1).unwrap(), UnitId(1)).dynamic_values[&"joint".into()],
        30.,
    );
}
