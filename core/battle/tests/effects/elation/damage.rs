//! 借用面板时，直接命中和收尾附伤沿用同一条运行时命中流程。
use super::*;
use battle_core::elements::{Element, ElementProfile};
use battle_core::expression::HitValue;
use battle_core::modifiers::{HitFilter, HitStat, Property, PropertyChange, StackMode};

fn borrowed(source: Target, additional: bool) -> Effect {
    Effect::ElationDamageBy {
        source,
        target: Target::AllEnemies,
        element: Element::Fire,
        ratio: 1.,
        additional,
    }
}

fn attack(additional: bool) -> Scenario {
    attack_with(borrowed(Target::ContextTarget, additional))
}

fn attack_with(hit: Effect) -> Scenario {
    let mut s = stage();
    s.waves[0][0].stats.speed = 1.;
    s.allies[1].stats.speed = 200.;
    s.allies[0].stats.crit_rate = 1.;
    s.mechanics
        .aha_moment
        .as_mut()
        .unwrap()
        .elation
        .insert(HOLDER, 0.3);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
    ];
    s.mechanics.element_profiles.insert(
        FOE,
        ElementProfile {
            damage_bonus: Default::default(),
            resistance: [(Element::Fire, 0.)].into(),
        },
    );
    // 普通属性表没有火增伤。攻击者使用借入的暴击率、欢愉度和 20 点好活。
    s.allies[1].actions[0] = action(
        "borrow",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 0,
                },
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![hit],
        }],
    );
    for owner in [HOLDER, ALLY] {
        s.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::SourceIsSelf,
                },
                then_effects: vec![Effect::Energy {
                    amount: 1.,
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        ));
    }
    s
}

#[test]
fn direct_hit_uses_the_lender_panel_but_credits_the_caster() {
    let s = attack(false);
    let r = simulate(&s, 41).unwrap();
    // 100 × (1 + 5 × 20 / 260) × 1.3 × 2 = 360。
    close(state(&r, FOE).hp, 640.);
    close(state(&r, ALLY).energy, 1.);
    close(state(&r, HOLDER).energy, 0.);
}

#[test]
fn lender_leaving_at_attack_start_cancels_the_borrowed_hit() {
    for explicit in [true, false] {
        let mut hit = borrowed(Target::ContextTarget, false);
        if explicit {
            hit = Effect::AttackInstance { effects: vec![hit] };
        }
        let mut s = attack_with(hit);
        s.mechanics.register_trigger(Trigger::new(
            HOLDER,
            BattleEvent::AttackStart,
            vec![Effect::ForceDefeatSelf],
        ));
        s.mechanics.register_trigger(Trigger::new(
            ALLY,
            BattleEvent::AttackCompleted,
            vec![record(
                "hits",
                Expression::Event {
                    field: EventValue::HitIndex,
                },
            )],
        ));
        let r = simulate(&s, 41).unwrap();
        assert!(!state(&r, HOLDER).alive);
        close(state(&r, FOE).hp, 1000.);
        close(state(&r, ALLY).dynamic_values[&"hits".into()], 0.);
        close(state(&r, ALLY).energy, 0.);
    }
}

#[test]
fn revival_during_preview_cancels_the_borrowed_hit() {
    let mut s = attack(false);
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    s.mechanics.register_trigger(Trigger::new(
        FOE,
        BattleEvent::BeforeDamage,
        vec![
            record(
                "preview",
                Expression::Event {
                    field: EventValue::HitIndex,
                },
            ),
            Effect::SetHpFraction {
                fraction: 0.,
                target: Target::SelfUnit,
            },
        ],
    ));
    let r = simulate(&s, 41).unwrap();
    close(state(&r, FOE).dynamic_values[&"preview".into()], 1.);
    close(state(&r, FOE).hp, 500.);
    close(state(&r, ALLY).energy, 0.);
}

fn two_enemies(additional: bool) -> Scenario {
    let mut s = attack(additional);
    let mut other = s.waves[0][0].clone();
    other.id = UnitId(3);
    s.waves[0].push(other);

    s.mechanics
        .element_profiles
        .insert(UnitId(3), s.mechanics.element_profiles[&FOE].clone());
    s.mechanics.element_profiles.insert(
        ALLY,
        ElementProfile {
            damage_bonus: [(Element::Fire, 0.)].into(),
            resistance: Default::default(),
        },
    );
    s
}

fn share_with_first(s: &mut Scenario) {
    let share = timed_status(s, "link", StatusKind::Buff, 1, &[], None, Target::AllAllies).unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/link".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(FOE, BattleEvent::BattleStart, vec![share]));
}

#[test]
fn borrowed_critical_hit_uses_each_recipients_vulnerability() {
    let mut s = two_enemies(false);
    share_with_first(&mut s);
    s.waves[0][1].stats.vulnerability = 0.5;
    let r = simulate(&s, 41).unwrap();
    // 护卫承受自己受到的 360 和另一人的 180。另一人只在自己的份额上结算 50% 易伤。
    close(state(&r, FOE).hp, 460.);
    close(state(&r, UnitId(3)).hp, 730.);
}

fn borrowed_crit(s: &mut Scenario, value: Expression) {
    s.allies[0].stats.crit_rate = 0.;
    let bonus = war_buff(s, "bonus", &[]);
    let definition = s.mechanics.modifier_definitions.get_mut("bonus").unwrap();
    definition.properties.push(PropertyChange {
        property: Property::HitBonus {
            filter: HitFilter::Elation,
            stat: HitStat::CritRate,
        },
        value,
    });
    s.mechanics
        .register_trigger(Trigger::new(HOLDER, BattleEvent::BattleStart, vec![bonus]));
}

#[test]
fn borrowed_hit_bonus_checks_the_actual_attackers_mark_and_weakness() {
    for additional in [false, true] {
        for field in [HitValue::MarkedByAttacker(17), HitValue::WeaknessByAttacker] {
            let mut s = two_enemies(additional);
            share_with_first(&mut s);
            borrowed_crit(&mut s, Expression::Hit { field });
            let mark = timed_status(
                &mut s,
                "mark",
                StatusKind::Debuff,
                1,
                &[],
                None,
                Target::AllEnemies,
            )
            .unwrap();
            if let HitValue::MarkedByAttacker(group) = field {
                s.mechanics
                    .modifier_definitions
                    .get_mut("cw/status/mark")
                    .unwrap()
                    .stack_mode = StackMode::ReplaceGroup(group);
            } else {
                s.mechanics
                    .modifier_weaknesses
                    .insert("cw/status/mark".into(), vec![Element::Fire]);
            }
            // 只有施放者的标记或弱点使 180 点伤害暴击。首人再分摊第二人的一半。
            for (source, first, second) in [(ALLY, 460., 820.), (HOLDER, 730., 910.)] {
                let mut trial = s.clone();
                trial.mechanics.register_trigger(Trigger::new(
                    source,
                    BattleEvent::BattleStart,
                    vec![mark.clone()],
                ));
                let r = simulate(&trial, 41).unwrap();
                close(state(&r, FOE).hp, first);
                close(state(&r, UnitId(3)).hp, second);
                close(state(&r, ALLY).energy, 3.);
                close(state(&r, HOLDER).energy, 0.);
            }
        }
    }
}

fn add_follow_up(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY.into()),
        ..Trigger::new(
            HOLDER,
            BattleEvent::AfterAttack,
            vec![borrowed(Target::EventSource, true)],
        )
    });
}

#[test]
fn the_frozen_addition_shares_one_damage_batch() {
    let mut s = two_enemies(false);
    share_with_first(&mut s);
    s.waves[0][0].initial_hp = 50.;
    s.allies[1].actions[0] = action("sweep", vec![damage(5., Target::AllEnemies)]);
    add_follow_up(&mut s);
    let r = simulate(&s, 41).unwrap();
    // 护卫在收尾附伤的首个落点受到致命伤，同段第二人的份额已在退场前固定。
    close(state(&r, FOE).hp, 0.);
    close(state(&r, UnitId(3)).hp, 947.5);
}

#[test]
fn an_event_source_addition_uses_the_frozen_hit_list_only_once() {
    let mut s = two_enemies(false);
    s.waves[0][0].initial_hp = 900.;
    s.allies[1].actions[0] = action("two", vec![damage(5., Target::EnemyLowestHp); 2]);
    add_follow_up(&mut s);
    let r = simulate(&s, 41).unwrap();
    // 两次直接伤害合计 10。追加一次攻击者的 100 点欢愉伤害，旁观者不参与。
    close(state(&r, FOE).hp, 790.);
    close(state(&r, UnitId(3)).hp, 1000.);
    close(state(&r, ALLY).energy, 3.);
    close(state(&r, HOLDER).energy, 0.);
}

fn designate_attacker(s: &mut Scenario) {
    promotion(s);
    let skill = "designate";
    s.allies[1].actions.push(Action {
        kind: ActionKind::Skill,
        sp_cost: 1,
        ..action(skill, vec![])
    });
    s.mechanics
        .ally_target_actions
        .insert(ALLY, [skill.into()].into());
    let mark = war_buff(s, "designated", &[]);
    s.mechanics
        .register_trigger(Trigger::new(ALLY, BattleEvent::BattleStart, vec![mark]));
    s.mechanics.finale.as_mut().unwrap().designation = Some(DesignationRules {
        action: skill.into(),
        status: "designated".into(),
        refresh_sp: 0,
        weights: Default::default(),
        elements: [(ALLY, Element::Fire)].into(),
        attack_alias: AttackType::Direct,
        elation: 0.,
        crit_damage: 0.,
    });
}

fn front_designation(legacy: bool) -> Scenario {
    let mut s = stage();
    s.waves[0][0].stats.speed = 1.;
    s.allies[1].stats.speed = 200.;
    s.allies.push(unit(UnitId(2), 1.));
    number_enemies(&mut s);
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
    ];
    s.ally_skill_points.initial = 1;
    s.allies[1].actions.clear();
    designate_attacker(&mut s);
    let grant = if legacy {
        Effect::Energy {
            amount: 7.,
            target: Target::AbilityTarget,
        }
    } else {
        s.mechanics.ally_target_actions.clear();
        area_energy(TargetPattern::Single, TargetSide::Friendly, 7.)
    };
    s.allies[1].actions.last_mut().unwrap().effects = vec![grant];
    s.mechanics
        .ally_action_rules
        .entry(ALLY)
        .or_default()
        .entry("designate".into())
        .or_default()
        .front_only = true;

    s.mechanics
        .finale
        .as_mut()
        .unwrap()
        .designation
        .as_mut()
        .unwrap()
        .weights
        .insert(HOLDER, 99.);
    s
}

#[test]
fn designation_ranks_only_legal_teammates_for_both_target_protocols() {
    use battle_core::engine::BattleStep;
    for legacy in [false, true] {
        let s = front_designation(legacy);
        for manual in [false, true] {
            let mut session = BattleSession::new_player(&s, 42).unwrap();
            let BattleStep::Decision(d) = session.advance().unwrap() else {
                panic!()
            };
            let (id, op) = (d.id, d.legal[0].clone());
            assert_eq!(session.legal_primary_targets(id, &op).unwrap(), [UnitId(2)]);
            assert!(session.submit_targeted(id, op.clone(), HOLDER).is_err());
            if manual {
                session.submit_targeted(id, op, UnitId(2)).unwrap();
            } else {
                session.submit(id, Some(op)).unwrap();
            }
            let BattleStep::Finished(r) = session.advance().unwrap() else {
                panic!()
            };
            assert_eq!(
                [state(r, HOLDER).energy, state(r, UnitId(2)).energy],
                [0., 7.]
            );
        }
        let auto = simulate(&s, 42).unwrap();
        assert_eq!(
            [state(&auto, HOLDER).energy, state(&auto, UnitId(2)).energy],
            [0., 7.]
        );
    }
}

#[test]
fn independent_elation_sources_ignore_the_status_casters_snapshot() {
    let dynamic = Effect::DynamicElationDamage {
        source: Some(Target::EventSource),
        element: battle_core::elements::DamageElement::Fixed {
            element: Element::Fire,
        },
        ratio: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
        additional: true,
    };
    for hit in [
        borrowed(Target::EventSource, true),
        dynamic,
        Effect::EmanatorDamage { ratio: 1. },
    ] {
        let mut s = two_enemies(false);
        let addition = if matches!(hit, Effect::EmanatorDamage { .. }) {
            // 指定的令使也参加压轴，开场获得 20 点好活当赏。
            designate_attacker(&mut s);
            100. * (1. + 5. * 20. / 260.)
        } else {
            100.
        };
        s.allies[1].actions[0] = action("sweep", vec![damage(5., Target::AllEnemies)]);
        s.allies[0].stats.resistance_penetration = 0.5;
        s.mechanics
            .element_profiles
            .insert(HOLDER, s.mechanics.element_profiles[&ALLY].clone());
        // 显式借用的欢愉面板允许缺省该元素的普通增伤。
        if matches!(hit, Effect::DynamicElationDamage { .. }) {
            s.mechanics
                .element_profiles
                .get_mut(&ALLY)
                .unwrap()
                .damage_bonus
                .clear();
        }
        let mark = timed_status(
            &mut s,
            "add",
            StatusKind::Buff,
            1,
            &[],
            None,
            Target::AllAllies,
        )
        .unwrap();
        s.mechanics
            .register_trigger(Trigger::new(HOLDER, BattleEvent::BattleStart, vec![mark]));
        let id = "cw/status/add";
        s.mechanics
            .modifier_damage_snapshots
            .insert(id.into(), Element::Fire);
        s.mechanics.modifier_triggers.insert(
            id.into(),
            vec![ModifierTrigger {
                event: BattleEvent::AfterAttack,
                effects: vec![hit],
            }],
        );
        let r = simulate(&s, 41).unwrap();
        // 两个落点均取出手者的面板，状态施加者的穿透和暴击留在外层。
        for target in [FOE, UnitId(3)] {
            close(state(&r, target).hp, 1000. - 5. - addition);
        }
        close(state(&r, ALLY).energy, 4.);
        close(state(&r, HOLDER).energy, 0.);
    }
}

#[test]
fn split_in_targets_distinguishes_total_and_per_target_elation() {
    use battle_core::elements::DamageElement;
    let element = Element::Fire;
    let target = Target::AllEnemies;
    let ratio = Expression::Variable {
        key: "ratio".into(),
    };
    let dynamic = Effect::DynamicElationDamage {
        source: None,
        element: DamageElement::Fixed { element },
        ratio: ratio.clone(),
        target,
        additional: false,
    };
    for (effect, per_target) in [
        (
            Effect::ElationDamage {
                element,
                ratio: 2.,
                target,
            },
            200.,
        ),
        (dynamic, 200.),
        (Effect::SplitElationDamage { element, ratio: 2. }, 100.),
        (Effect::DynamicSplitElationDamage { element, ratio }, 100.),
    ] {
        let mut s = two_enemies(false);
        s.allies[1].actions[0] = action("sweep", vec![effect]);
        for (event, value) in [
            (BattleEvent::AttackStart, 2.),
            (BattleEvent::DamageResolved, 9.),
        ] {
            s.mechanics.register_trigger(Trigger::new(
                ALLY,
                event,
                vec![record("ratio", Expression::Constant { value })],
            ));
        }
        s.waves[0][1].stats.vulnerability = 0.5;
        let r = simulate(&s, 41).unwrap();
        // 首击回调已改写输入，第二击仍沿用同一段倍率，单独结算易伤。
        close(state(&r, ALLY).dynamic_values[&"ratio".into()], 9.);
        close(state(&r, FOE).hp, 1000. - per_target);
        close(state(&r, UnitId(3)).hp, 1000. - per_target * 1.5);
    }
}

#[test]
fn split_in_targets_skips_empty_elation_and_rejects_negative_totals() {
    let split = |ratio| Effect::DynamicSplitElationDamage {
        element: Element::Fire,
        ratio,
    };
    let mut s = two_enemies(false);
    s.allies[1].actions[0] = action(
        "sweep",
        vec![
            damage(1000., Target::AllEnemies),
            split(Expression::Variable {
                key: "unset".into(),
            }),
            record("done", Expression::Constant { value: 1. }),
        ],
    );
    let r = simulate(&s, 41).unwrap();
    close(state(&r, ALLY).dynamic_values[&"done".into()], 1.);

    s.allies[1].actions[0] = action("sweep", vec![split(Expression::Constant { value: -1. })]);
    let error = simulate(&s, 41).unwrap_err();
    assert!(error.contains("negative elation ratio"), "{error}");
}

#[test]
fn split_in_targets_uses_the_listeners_ratio_and_event_sources_panel() {
    let mut s = two_enemies(false);
    s.allies[1].actions[0] = action("sweep", vec![damage(5., Target::AllEnemies)]);
    let share = Effect::DynamicElationDamage {
        source: Some(Target::EventSource),
        element: battle_core::elements::DamageElement::Fixed {
            element: Element::Fire,
        },
        ratio: Expression::Variable {
            key: "total".into(),
        }
        .split_in_targets(),
        target: Target::ContextTarget,
        additional: true,
    };
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY.into()),
        ..Trigger::new(
            HOLDER,
            BattleEvent::AfterAttack,
            vec![
                record("total", Expression::Constant { value: 3. }),
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::AttackTargets,
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![share],
                },
            ],
        )
    });
    let r = simulate(&s, 41).unwrap();
    // 监听者提供总倍率 3，事件来源提供 100 点基础量，两个落点各追加 150。
    for id in [FOE, UnitId(3)] {
        close(state(&r, id).hp, 845.);
    }
    close(state(&r, ALLY).energy, 4.);
    close(state(&r, HOLDER).energy, 0.);
}
