use super::*;
use battle_core::modifiers::{Property, StackMode};

const HERO: UnitId = UnitId(0);
const FOE: UnitId = UnitId(1);
const MARK: ModifierKey = ModifierKey::new("cw/status/mark");

fn install(s: &mut Scenario, mode: StackMode, target: Target) -> Effect {
    let mark = timed_status(s, "mark", StatusKind::Debuff, 3, &[], None, target).unwrap();
    let def = s
        .mechanics
        .modifier_definitions
        .get_mut(MARK.as_ref())
        .unwrap();
    def.stack_mode = mode;
    def.max_stacks = 2;
    mark
}

fn observe(s: &mut Scenario, hooks: impl IntoIterator<Item = (TriggerPoint, f64)>) {
    for (point, digit) in hooks {
        s.mechanics
            .register_trigger(Trigger::new(HERO, point, vec![append(digit)]));
    }
}

fn expect_order(s: &mut Scenario, expected: f64) -> BattleResult {
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::ActionEnd,
        vec![Effect::Conditional {
            condition: Condition::Compare {
                left: number(),
                comparison: Comparison::Equal,
                right: Constant { value: expected },
            },
            then_effects: vec![energy(1.)],
            else_effects: vec![],
        }],
    ));
    let r = simulate(s, 19).unwrap();
    close(state(&r, HERO).energy, 1.);
    r
}

fn read_layers(field: EventValue) -> Effect {
    Effect::DynamicEnergy {
        target: Target::EventTarget,
        amount: Expression::Event { field },
    }
}

#[test]
fn action_end_and_extra_owner_clocks_refund_then_notify_in_instance_order() {
    let mut s = fight(vec![]);
    s.mechanics.turn_ticks_on_actor.extend([HERO]);
    let mut effects = vec![];
    // 安装顺序与事件枚举、实际时点和补扣时点的顺序都不同。
    for (name, event, digit) in [
        ("first", BattleEvent::TurnEnd, 1.),
        ("second", BattleEvent::TurnStart, 2.),
        ("third", BattleEvent::ActionEnd, 3.),
    ] {
        let buff = timed_status(
            &mut s,
            name,
            StatusKind::Buff,
            1,
            &[Property::LimitedHealingOnHit {
                hits: 1,
                full_hp_energy: 1,
            }],
            None,
            Target::SelfUnit,
        )
        .unwrap();
        let id = format!("cw/status/{name}");
        let rule = s.mechanics.modifier_definitions.get_mut(&id).unwrap();
        rule.lifetime.as_mut().unwrap().event = event;
        for (point, value) in [
            (BattleEvent::EnergyGained, digit),
            (BattleEvent::ModifierRemoved, digit + 3.),
        ] {
            s.mechanics.register_trigger(Trigger {
                action: Some(id.clone()),
                ..Trigger::new(HERO, point, vec![append(value)])
            });
        }
        if event == BattleEvent::ActionEnd {
            // 首笔回能重施的动作结束状态从下次动作计时。
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                ..Trigger::new(HERO, BattleEvent::EnergyGained, vec![buff.clone()])
            });
        }
        effects.push(buff);
    }
    s.allies[0].actions[0].effects = effects;
    let result = simulate(&s, 1).unwrap();
    let holder = state(&result, HERO);
    close(holder.energy, 3.);
    close(holder.dynamic_values[&"order".into()], 123456.);
    assert_eq!(holder.modifiers.len(), 1);
    assert_eq!(holder.modifiers[0].id, "cw/status/third");
    assert_eq!(holder.modifiers[0].remaining_ticks, Some(1));
}

#[test]
fn extra_owner_clocks_leave_source_and_listener_lifetimes_alone() {
    use battle_core::modifiers::TickUnit;
    let mut s = fight(vec![]);
    s.mechanics.turn_ticks_on_actor.extend([HERO]);
    let mark = install(&mut s, StackMode::ReplaceBySource, Target::SelfUnit);
    let rule = s
        .mechanics
        .modifier_definitions
        .get_mut(MARK.as_ref())
        .unwrap();
    let clock = rule.lifetime.as_mut().unwrap();
    clock.event = BattleEvent::TurnStart;
    clock.unit = TickUnit::Source;
    clock.ticks = 1;
    s.allies[0].actions[0].effects = vec![mark];
    // 监听在本回合开始时已扣一次，补扣时仍应保留最后一次寿命。
    s.mechanics.register_trigger(Trigger {
        expires_on: Some(BattleEvent::TurnStart),
        duration: 2,
        ..Trigger::new(HERO, BattleEvent::ActionEnd, vec![energy(1.)])
    });
    let r = simulate(&s, 1).unwrap();
    let holder = state(&r, HERO);
    close(holder.energy, 1.);
    assert_eq!(holder.modifiers[0].remaining_ticks, Some(1));
}

#[test]
fn refresh_at_cap_and_both_dispel_orders_emit_the_actual_changes() {
    let target = Target::EnemyLowestHp;
    for dispel in [
        Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target,
        },
        Effect::DispelLatest {
            kind: StatusKind::Debuff,
            target,
        },
    ] {
        let mut s = fight(vec![]);
        s.waves[0][0].initial_hp = 500.;
        let other =
            timed_status(&mut s, "other", StatusKind::Debuff, 2, &[], None, target).unwrap();
        let mark = install(&mut s, StackMode::AddBySource, target);
        s.allies[0].actions[0].effects = vec![other, mark.clone(), mark.clone(), mark, dispel];
        observe(
            &mut s,
            [
                (MARK.on_add(), 1.),
                (MARK.on_success(), 2.),
                (MARK.on_refresh(), 3.),
                (MARK.on_stack(), 4.),
                (MARK.on_dispel(), 5.),
                (MARK.on_remove(), 6.),
            ],
        );
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            MARK.on_success(),
            vec![
                read_layers(EventValue::ModifierStacksBefore),
                read_layers(EventValue::ModifierStacksAfter),
            ],
        ));
        let r = expect_order(&mut s, 123423256.);
        close(state(&r, FOE).energy, 8.);
    }
}

#[test]
fn fixed_miss_resistance_and_immunity_run_only_their_own_reason_before_failure() {
    for (property, chance, expected) in [
        (
            Property::EffectRes,
            Chance::Fixed(Constant { value: 0. }),
            456.,
        ),
        (
            Property::EffectRes,
            Chance::Base(Constant { value: 1. }),
            23456.,
        ),
        (
            Property::Immunity(StatusKind::Debuff),
            Chance::Base(Constant { value: 1. }),
            1456.,
        ),
    ] {
        let mut s = fight(vec![]);
        let target = Target::SelfUnit;
        let guard = timed_status(
            &mut s,
            "guard",
            StatusKind::Buff,
            2,
            &[property],
            None,
            target,
        )
        .unwrap();
        install(&mut s, StackMode::ReplaceBySource, target);
        let mark = Effect::ApplyModifier {
            id: MARK.into(),
            target,
            stacks: Constant { value: 1. },
            options: Box::new(ModifierOptions {
                chance: Some(chance),
                on_resisted: vec![append(3.)],
                on_failure: vec![append(5.)],
                ..Default::default()
            }),
        };
        observe(
            &mut s,
            [
                (MARK.on_immune(), 1.),
                (MARK.on_resisted(), 2.),
                (MARK.on_failure(), 4.),
                (mark.on_end(), 6.),
                (MARK.on_add(), 9.),
                (MARK.on_success(), 9.),
            ],
        );
        s.allies[0].actions[0].effects = vec![guard, mark];
        expect_order(&mut s, expected);
    }
}

#[test]
fn global_source_replacement_removes_the_old_instance_and_reports_the_new_source() {
    let mut s = fight(vec![]);
    s.waves[0][0].initial_hp = 500.;
    let mark = install(&mut s, StackMode::ReplaceGlobal, Target::EnemyLowestHp);
    let first = Effect::AddModifier {
        id: MARK.into(),
        stacks: Constant { value: 1. },
        target: Target::SelfUnit,
    };
    s.mechanics
        .register_trigger(Trigger::new(FOE, BattleEvent::BattleStart, vec![first]));
    observe(
        &mut s,
        [
            (MARK.on_add(), 1.),
            (MARK.on_remove(), 2.),
            (MARK.on_refresh(), 9.),
        ],
    );
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        MARK.on_remove(),
        vec![Effect::Energy {
            amount: 5.,
            target: Target::EventSource,
        }],
    ));
    s.allies[0].actions[0].effects = vec![mark];
    let r = expect_order(&mut s, 121.);
    close(state(&r, FOE).energy, 5.);
    assert_eq!(state(&r, FOE).modifiers[0].source, EventId::Unit(HERO));
}

#[test]
fn revocation_listeners_share_the_original_primary_but_not_their_reselections() {
    let mut s = fight(vec![]);
    s.waves[0][0].initial_hp = 500.;
    let mark = install(&mut s, StackMode::Independent, Target::AbilityTarget);
    s.allies[0].actions[0].effects = vec![
        mark,
        Effect::RevokeModifier { id: MARK.into() },
        damage(25., Target::AbilityTarget),
    ];
    let gain = |amount| Effect::Energy {
        target: Target::AbilityTarget,
        amount,
    };
    // 第一个监听器先读动作原目标，再选自己的对手。下一个监听器应看到原绑定。
    for effects in [
        vec![
            gain(1.),
            Effect::SelectNextEnemy {
                target: Target::EnemyLowestHp,
            },
            gain(2.),
        ],
        vec![gain(4.)],
    ] {
        s.mechanics
            .register_trigger(Trigger::new(FOE, MARK.on_remove(), effects));
    }
    let result = simulate(&s, 42).unwrap();
    close(state(&result, HERO).energy, 2.);
    close(state(&result, FOE).energy, 5.);
    close(state(&result, FOE).hp, 475.);
}

#[test]
fn direct_stack_gains_retain_per_instance_snapshots_across_removal() {
    let mut s = fight(vec![]);
    let target = Target::EnemyLowestHp;
    s.waves[0][0].initial_hp = 500.;
    let mark = install(&mut s, StackMode::Independent, target);
    let grow = Effect::AddModifierStacks {
        id: MARK.into(),
        amount: 10,
        target,
        from_any_source: true,
    };
    s.allies[0].actions[0].effects = vec![mark.clone(), mark, grow];
    observe(
        &mut s,
        [
            (MARK.on_add(), 1.),
            (MARK.on_stack(), 2.),
            (MARK.on_refresh(), 9.),
        ],
    );
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        MARK.on_stack(),
        vec![
            Effect::RemoveModifier {
                id: MARK.into(),
                target: Target::EventTarget,
                from_any_source: true,
            },
            read_layers(EventValue::ModifierStacksAfter),
        ],
    ));
    let r = expect_order(&mut s, 1122.);
    close(state(&r, FOE).energy, 4.);
    assert!(state(&r, FOE).modifiers.is_empty());
}

#[test]
fn extension_keeps_the_written_result_when_refresh_removes_the_mark() {
    use battle_core::elements::Element;

    let mut s = fight(vec![]);
    s.waves[0][0].initial_hp = 500.;
    let target = Target::EnemyLowestHp;
    let mark = install(&mut s, StackMode::ExtendBySource, target);
    s.mechanics
        .modifier_weaknesses
        .insert(MARK.into(), vec![Element::Ice, Element::Wind]);
    let extend = Effect::ApplyModifier {
        id: MARK.into(),
        target,
        stacks: Constant { value: 2. },
        options: Box::new(ModifierOptions {
            chance: Some(Chance::Fixed(Constant { value: 0. })),
            lifetime_step: Some(LifetimeStep::ClockOnly),
            on_success: vec![append(7.)],
            on_failure: vec![append(9.)],
            ..Default::default()
        }),
    };
    s.allies[0].actions[0].effects = vec![mark, extend];
    observe(
        &mut s,
        [
            (MARK.on_add(), 1.),
            (BattleEvent::WeaknessApplied.into(), 2.),
            (BattleEvent::DebuffApplied.into(), 3.),
            (MARK.on_success(), 4.),
            (MARK.on_remove(), 6.),
            (MARK.on_stack(), 9.),
        ],
    );
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        MARK.on_refresh(),
        vec![
            append(5.),
            read_layers(EventValue::ModifierStacksBefore),
            read_layers(EventValue::ModifierStacksAfter),
            Effect::RemoveModifier {
                id: MARK.into(),
                target: Target::EventTarget,
                from_any_source: true,
            },
        ],
    ));
    // 首次新增、弱点、负面、成功。续期刷新先嵌套移除，再继续原写入的两项分类和成功分支。
    let r = expect_order(&mut s, 1_234_562_347.);
    assert!(state(&r, FOE).modifiers.is_empty());
    close(state(&r, FOE).energy, 2.);
}
