//! 出手者、属性提供者与效果执行者分别绑定。
use super::*;
use battle_core::modifiers::Property;

const CASTER: UnitId = UnitId(0);
const PARTNER: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);
const WIND: DamageElement = DamageElement::Fixed {
    element: Element::Wind,
};

fn partner(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

fn pair(effects: Vec<Effect>) -> Scenario {
    let mut s = scene(effects);
    s.allies.push(unit(PARTNER, 80.));
    number_enemies(&mut s);
    install_profiles(&mut s);
    s.allies[1].stats.attack = 40.;
    s.allies[1].stats.damage_bonus = 0.25;
    s.allies[1].stats.crit_rate = 1.;
    s.mechanics
        .element_profiles
        .get_mut(&PARTNER)
        .unwrap()
        .damage_bonus
        .insert(Element::Wind, 0.25);
    s.mechanics.triggers.push(Trigger {
        subject: None,
        ..listen(
            BattleEvent::DamageResolved,
            vec![Effect::Energy {
                amount: 1.,
                target: Target::EventSource,
            }],
        )
    });
    s
}

fn addition(attacker: Target, panel: Target) -> Effect {
    Effect::AdditionalDamageBy {
        attacker,
        panel,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element: WIND,
        attack_type: AttackType::Pursued,
        can_crit: false,
        counts_as_hit: false,
        target: Target::AllEnemies,
    }
}

#[test]
fn direct_hit_borrows_scale_element_bonus_and_crit_but_keeps_caster_variables() {
    let mut s = pair(vec![
        Effect::SetDynamicValue {
            key: "factor".into(),
            value: Expression::Constant { value: 2. },
            target: Target::SelfUnit,
        },
        partner(vec![Effect::ElementalDamageBy {
            panel: Target::ContextTarget,
            scale: Scale::Attack,
            ratio: Expression::Variable {
                key: "factor".into(),
            },
            flat: Expression::Constant { value: 0. },
            element: WIND,
            attack_type: AttackType::Direct,
            can_crit: true,
            target: Target::AbilityTarget,
        }]),
    ]);
    s.mechanics
        .triggers
        .push(listen(BattleEvent::Hit, vec![reward(5.)]));
    let r = simulate(&s, 1).unwrap();
    // 40 × 2 × (1 + 0.25 + 0.25) × 2。
    close(state(&r, FOE).hp, 760.);
    close(state(&r, CASTER).energy, 6.);
    close(state(&r, PARTNER).energy, 0.);
}

/// 同一监听里显式选择事件来源来出手或治疗，均不得借用后来复活的生命。
#[test]
fn delegated_effects_bind_the_original_event_source() {
    for replace in [false, true] {
        let mut s = pair(vec![damage(10., Target::AllEnemies)]);
        s.mechanics
            .battle_profiles
            .insert(CASTER, BattleProfile::new(1, None, Element::Wind));
        s.allies[1].initial_hp = 400.;
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let mut effects = vec![
            Effect::HealBy {
                healer: Target::EventSource,
                amount: Expression::Constant { value: 30. },
                target: Target::SelfUnit,
            },
            Effect::DerivedDamage {
                source: Target::EventSource,
                amount: Expression::Constant { value: 4. },
                final_formula: FinalFormulaType::ByBaseDamage,
                target: Target::EventTarget,
            },
        ];
        if replace {
            effects.insert(
                0,
                Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: 1. },
                    minimum_hp: 0.,
                    target: Target::EventSource,
                },
            );
        }
        s.mechanics.triggers = vec![Trigger {
            owner: PARTNER.into(),
            ..listen(BattleEvent::Hit, effects)
        }];
        let r = simulate(&s, 7).unwrap();
        close(state(&r, CASTER).hp, if replace { 500. } else { 1000. });
        close(state(&r, PARTNER).hp, if replace { 400. } else { 430. });
        close(state(&r, FOE).hp, if replace { 990. } else { 986. });
    }
}

/// 命中和面板都已经确定。回调可以更换面板提供者的生命，原伤害保留，延迟奖励失效。
#[test]
fn deferred_work_keeps_the_panel_selected_before_the_hit() {
    for (replace, register_first) in [(false, true), (true, true), (true, false)] {
        let mut s = pair(vec![partner(vec![Effect::ElementalDamageBy {
            panel: Target::ContextTarget,
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 1. },
            flat: Expression::Constant { value: 0. },
            element: WIND,
            attack_type: AttackType::Direct,
            can_crit: false,
            target: Target::AbilityTarget,
        }])]);
        s.allies[1].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let register = listen(
            BattleEvent::Hit,
            vec![Effect::AtHitEnd {
                root: false,
                effects: vec![reward(3.)],
            }],
        );
        let change = Trigger {
            owner: PARTNER.into(),
            ..listen(BattleEvent::Hit, vec![Effect::ForceDefeatSelf])
        };
        s.mechanics.triggers = match (replace, register_first) {
            (false, _) => vec![register],
            (true, true) => vec![register, change],
            (true, false) => vec![change, register],
        };
        let r = simulate(&s, 7).unwrap();
        close(state(&r, FOE).hp, 940.);
        close(state(&r, PARTNER).hp, if replace { 500. } else { 1000. });
        close(state(&r, CASTER).energy, if replace { 0. } else { 3. });
    }
}

/// 开始回调发生在元素、倍率和落点求值前。同一出手在这一时点换命，两种写法都应收空帧。
#[test]
fn both_elemental_paths_keep_the_actor_that_opened_the_attack() {
    let dynamic = Effect::DynamicElementalDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 40. },
        hits: 1,
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Insert,
        can_crit: false,
        target: Target::AllEnemies,
    };
    for hit in [ice_follow_up(), dynamic] {
        let mut s = scene(vec![hit]);
        ice_profiles(&mut s);
        s.allies[0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        s.mechanics.triggers = vec![
            listen(BattleEvent::AttackStart, vec![Effect::ForceDefeatSelf]),
            listen(
                BattleEvent::AttackCompleted,
                vec![record("hits", EventValue::HitIndex)],
            ),
        ];
        let r = simulate(&s, 6).unwrap();
        close(state(&r, CASTER).hp, 500.);
        close(state(&r, UnitId(1)).hp, 1000.);
        close(state(&r, CASTER).dynamic_values[&"hits".into()], 0.);
    }
}

#[test]
fn switching_the_attacker_preserves_parent_hits_and_borrows_the_casters_panel() {
    let mut s = pair(vec![
        damage(12., Target::AbilityTarget),
        partner(vec![addition(Target::ContextTarget, Target::SelfUnit)]),
    ]);
    s.mechanics.triggers.extend([
        Trigger {
            subject: Some(PARTNER.into()),
            ..listen(
                BattleEvent::DamageResolved,
                vec![record("parent", EventValue::AttackId)],
            )
        },
        listen(
            BattleEvent::AfterAttack,
            vec![
                record("id", EventValue::AttackId),
                record("hits", EventValue::HitIndex),
            ],
        ),
    ]);
    let r = simulate(&s, 2).unwrap();
    close(state(&r, FOE).hp, 978.);
    close(state(&r, CASTER).energy, 1.);
    close(state(&r, PARTNER).energy, 1.);
    let values = &state(&r, CASTER).dynamic_values;
    close(values[&"id".into()], values[&"parent".into()]);
    close(values[&"hits".into()], 1.);
}

#[test]
fn a_borrowed_addition_leaves_the_modifier_snapshot_for_the_next_hit() {
    let mut s = pair(vec![]);
    s.max_actions = 2;
    s.mechanics.base_attack.insert(CASTER, 10.);
    let buff = timed_status(
        &mut s,
        "boost",
        StatusKind::Buff,
        2,
        &[Property::AttackAddedRatio],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let mut mark = war_buff(&mut s, "mark", &[]);
    if let Effect::AddModifier { target, .. } = &mut mark {
        *target = Target::ContextTarget;
    }
    let id = String::from("mark");
    s.mechanics
        .modifier_damage_snapshots
        .insert(id.clone(), Element::Wind);
    let mut original = additional(0., false);
    if let Effect::AdditionalDamage { ratio, .. } = &mut original {
        *ratio = Expression::Constant { value: 1. };
    }
    s.mechanics.modifier_triggers.insert(
        id.clone(),
        vec![ModifierTrigger {
            event: BattleEvent::TurnStart,
            effects: vec![addition(Target::SelfUnit, Target::EventSource), original],
        }],
    );
    s.allies[0].actions[0].effects = vec![partner(vec![mark]), buff];
    let r = simulate(&s, 3).unwrap();
    // 借用队友当前面板造成 60 点，下一击沿用原攻击力 10 点的快照。
    close(state(&r, FOE).hp, 930.);
    close(state(&r, CASTER).energy, 2.);
    close(state(&r, PARTNER).energy, 0.);
}

#[test]
fn extra_break_uses_the_lenders_bonus_and_keeps_toughness_separate() {
    let mut s = pair(vec![]);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(FOE, 20.);
    s.mechanics.max_toughness.insert(FOE, 20.);
    s.mechanics
        .natural_weaknesses
        .insert(FOE, vec![Element::Ice]);
    let bonus = timed_status(
        &mut s,
        "break",
        StatusKind::Buff,
        2,
        &[Property::BreakDamageBonus],
        None,
        Target::ContextTarget,
    )
    .unwrap();
    let break_damage = BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    };
    s.allies[0].actions[0].effects = vec![partner(vec![
        bonus,
        Effect::AdditionalBreakDamageBy {
            attacker: Target::SelfUnit,
            panel: Target::ContextTarget,
            element: Element::Fire,
            ratio: Expression::Constant { value: 1. },
            break_damage,
            target: Target::AllEnemies,
        },
        Effect::DynamicElementalToughness {
            amount: Expression::Constant { value: 6. },
            hits: 1,
            element: Element::Ice,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: Target::AllEnemies,
        },
    ])];
    let r = simulate(&s, 4).unwrap();
    // 火属性额外击破为 100 × 2 × 2 × 0.9，冰属性削韧另扣 6 点。
    close(state(&r, FOE).hp, 640.);
    close(state(&r, FOE).toughness, 14.);
    close(state(&r, CASTER).energy, 1.);
    close(state(&r, PARTNER).energy, 0.);
}

#[test]
fn assigned_breaks_isolate_and_restore_the_summons_defense_ignore() {
    let mut s = pair(vec![]);
    s.allies[0].stats.level = 80;
    s.waves[0][0].stats.defense = 1000.;
    s.mechanics.max_toughness.insert(FOE, 10.);
    s.mechanics.toughness.insert(FOE, 10.);
    let bonus = timed_status(
        &mut s,
        "summon",
        StatusKind::Buff,
        2,
        &[Property::SummonDefenseIgnore],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(CASTER, BattleEvent::BattleStart, vec![bonus]));
    let break_damage = BreakDamage {
        level_multiplier: 40.,
        stance_unit: 10.,
        break_effect: 0.,
    };
    let assigned = Effect::AdditionalBreakDamageBy {
        attacker: Target::ContextTarget,
        panel: Target::SelfUnit,
        element: Element::Fire,
        ratio: Expression::Constant { value: 1. },
        break_damage,
        target: Target::AllEnemies,
    };
    let inherited = Effect::AdditionalBreakDamage {
        element: Element::Fire,
        ratio: Expression::Constant { value: 1. },
        break_damage,
        target: Target::AllEnemies,
    };
    let delegated = partner(vec![
        addition(Target::ContextTarget, Target::SelfUnit),
        assigned,
    ]);
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: CASTER,
        speed: 200.,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("strike_together", vec![delegated, inherited])
        },
    });
    let r = simulate(&s, 4).unwrap();
    // 队友借主人面板，普通附伤与击破各按一半结算。召唤物接续的击破无视全部防御。
    close(state(&r, FOE).hp, 1000. - (10. + 60.) * 0.5 - 60.);
    close(state(&r, PARTNER).energy, 2.);
    close(state(&r, CASTER).energy, 1.);
}

#[test]
fn a_reserve_borrows_its_summoners_stats_only_while_the_owner_lives() {
    for keep_owner in [true, false] {
        let mut hero = unit(CASTER, 100.);
        if !keep_owner {
            hero.actions = vec![action(
                "interrupt",
                vec![damage(10., Target::EnemyLowestHp)],
            )];
        }
        let mut owner = unit(PARTNER, 150.);
        owner.initial_hp = 5.;
        owner.stats.attack = 37.;
        owner.actions = vec![action(
            "call",
            vec![Effect::SummonEnemy {
                nearest_end: false,
                inherit_hp: false,
                delay_ratio: 0.5,
            }],
        )];
        let mut child = unit(FOE, 100.);
        child.actions = vec![action(
            "echo",
            vec![
                Effect::ElementalDamageBy {
                    panel: Target::EnemySummoner,
                    scale: Scale::Attack,
                    ratio: Expression::Constant { value: 1. },
                    flat: Expression::Constant { value: 0. },
                    element: WIND,
                    attack_type: AttackType::Direct,
                    can_crit: false,
                    target: Target::AllEnemies,
                },
                Effect::Energy {
                    target: Target::EnemySummoner,
                    amount: 3.,
                },
            ],
        )];
        let mut s = scenario(vec![hero], vec![vec![owner, child]]);
        s.max_actions = 3;
        s.mechanics.enemy_reserves.insert(FOE, PARTNER);
        install_profiles(&mut s);
        let on_echo = |effect| Effect::Conditional {
            condition: Condition::ActionName {
                name: "echo".into(),
            },
            then_effects: vec![effect],
            else_effects: vec![],
        };
        s.mechanics.triggers.push(Trigger::new(
            CASTER,
            BattleEvent::DamageResolved,
            vec![on_echo(Effect::Energy {
                amount: 1.,
                target: Target::EventSource,
            })],
        ));
        for event in [BattleEvent::BattleStart, BattleEvent::ActionEnd] {
            s.mechanics
                .triggers
                .push(Trigger::new(CASTER, event, vec![on_echo(reward(2.))]));
        }
        let result = simulate(&s, 7).unwrap();
        close(
            state(&result, CASTER).hp,
            if keep_owner { 963. } else { 1000. },
        );
        close(state(&result, CASTER).energy, 2.);
        close(
            state(&result, PARTNER).energy,
            if keep_owner { 3. } else { 0. },
        );
        close(state(&result, FOE).energy, if keep_owner { 1. } else { 0. });
    }
}

#[test]
fn a_live_binding_lost_during_damage_preview_cancels_the_hit() {
    let direct = Effect::ElementalDamageBy {
        panel: Target::ContextTarget,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 1. },
        flat: Expression::Constant { value: 0. },
        element: WIND,
        attack_type: AttackType::Direct,
        can_crit: true,
        target: Target::AbilityTarget,
    };
    let extra = Effect::AdditionalBreakDamageBy {
        attacker: Target::SelfUnit,
        panel: Target::ContextTarget,
        element: Element::Fire,
        ratio: Expression::Constant { value: 1. },
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::AllEnemies,
    };
    for (source, hit) in [
        (CASTER, direct),
        (CASTER, addition(Target::SelfUnit, Target::ContextTarget)),
        (PARTNER, addition(Target::ContextTarget, Target::SelfUnit)),
        (CASTER, extra),
    ] {
        let mut s = pair(vec![partner(vec![hit])]);
        s.waves[0][0].stats.toughness_broken = false;
        s.mechanics.toughness.insert(FOE, 20.);
        s.mechanics.max_toughness.insert(FOE, 20.);
        s.mechanics.triggers.push(Trigger {
            subject: Some(source.into()),
            uses: 1,
            ..Trigger::new(
                PARTNER,
                BattleEvent::BeforeDamage,
                vec![damage(1001., Target::SelfUnit)],
            )
        });
        let r = simulate(&s, 1).unwrap();
        close(state(&r, PARTNER).hp, 0.);
        close(state(&r, FOE).hp, 1000.);
        close(state(&r, CASTER).energy, 0.);
    }
}
