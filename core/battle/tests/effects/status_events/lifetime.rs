//! 单次施加的显式寿命步进。各实例的自然时钟和周期结算互相独立。
use super::*;
use battle_core::{elements::Element, expression::Expression};
use LifetimeStep::{ClockOnly, ResolvePeriodic};

const ID: &str = "cw/status/pulse";
const SOURCE: UnitId = UnitId(0);
const HOLDER: UnitId = UnitId(1);

fn setup(mode: StackMode, properties: &[Property]) -> (Scenario, Effect) {
    let mut s = scene();
    let first = timed_status(
        &mut s,
        "pulse",
        StatusKind::Buff,
        3,
        properties,
        None,
        Target::AllEnemies,
    )
    .unwrap();
    let def = s.mechanics.modifier_definitions.get_mut(ID).unwrap();
    def.stack_mode = mode;
    def.max_stacks = 4;
    def.lifetime.as_mut().unwrap().event = BattleEvent::NormalTurnStartEnd;
    (s, first)
}

fn number(value: f64) -> Expression {
    Expression::Constant { value }
}

fn apply(options: ModifierOptions) -> Effect {
    Effect::ApplyModifier {
        id: ID.into(),
        target: Target::AllEnemies,
        stacks: number(2.),
        options: Box::new(options),
    }
}

#[test]
fn capped_refresh_steps_the_new_duration_and_a_miss_preserves_it() {
    let (mut s, first) = setup(StackMode::AddBySource, &[]);
    let refresh = |rate, ticks| {
        apply(ModifierOptions {
            max_stacks: Some(number(2.)),
            stack_increment: Some(number(4.)),
            duration_ticks: Some(ticks),
            lifetime_step: Some(ClockOnly),
            chance: Some(Chance::Fixed(number(rate))),
            on_success: vec![count(1.)],
            on_failure: vec![count(10.)],
            ..Default::default()
        })
    };
    s.allies[0].actions[0].effects = vec![
        first.clone(),
        first,
        Effect::SetDynamicValue {
            key: "ticks".into(),
            value: number(5.),
            target: Target::SelfUnit,
        },
        refresh(
            1.,
            Expression::Variable {
                key: "ticks".into(),
            },
        ),
        refresh(0., number(1.)),
    ];
    let result = simulate(&s, 1).unwrap();
    let marks = &state(&result, HOLDER).modifiers;
    assert_eq!(marks.len(), 1);
    assert_eq!((marks[0].stacks, marks[0].remaining_ticks), (2, Some(4)));
    close(state(&result, SOURCE).energy, 11.);
}

#[test]
fn extension_steps_after_adding_one_and_permanent_definitions_reject_steps() {
    let (mut s, first) = setup(StackMode::ExtendBySource, &[]);
    let step = apply(ModifierOptions {
        duration_ticks: Some(number(9.)),
        lifetime_step: Some(ClockOnly),
        ..Default::default()
    });
    s.allies[0].actions[0].effects = vec![first, step];
    let result = simulate(&s, 1).unwrap();
    let mark = &state(&result, HOLDER).modifiers[0];
    assert_eq!((mark.stacks, mark.remaining_ticks), (1, Some(3)));

    s.mechanics
        .modifier_definitions
        .get_mut(ID)
        .unwrap()
        .lifetime = None;
    s.allies[0].actions[0].effects = vec![apply(ModifierOptions {
        lifetime_step: Some(ClockOnly),
        ..Default::default()
    })];
    assert!(simulate(&s, 1)
        .unwrap_err()
        .contains("lifetime step requires a lifetime event"));
}

#[test]
fn last_tick_refunds_and_notifies_before_success_and_keeps_reapplication() {
    let (mut s, first) = setup(
        StackMode::Independent,
        &[Property::LimitedHealingOnHit {
            hits: 1,
            full_hp_energy: 7,
        }],
    );
    s.mechanics.register_trigger(Trigger::new(
        SOURCE,
        BattleEvent::ModifierRemoved,
        vec![
            Effect::Energy {
                target: Target::EventSource,
                amount: 3.,
            },
            first,
        ],
    ));
    s.allies[0].actions[0].effects = vec![apply(ModifierOptions {
        lifetime_step: Some(ResolvePeriodic),
        duration_ticks: Some(number(1.)),
        on_success: vec![Effect::DynamicEnergy {
            target: Target::SelfUnit,
            amount: Expression::TargetEnergy {
                target: Target::ContextTarget,
            },
        }],
        ..Default::default()
    })];
    let result = simulate(&s, 1).unwrap();
    let holder = state(&result, HOLDER);
    assert_eq!(holder.modifiers.len(), 1);
    assert_eq!(
        (
            holder.modifiers[0].stacks,
            holder.modifiers[0].remaining_ticks
        ),
        (1, Some(3))
    );
    close(holder.energy, 7.);
    close(state(&result, SOURCE).energy, 10.);
}

#[test]
fn immediate_periodic_damage_targets_one_instance_and_preserves_the_next_turn() {
    let (mut s, first) = setup(
        StackMode::Independent,
        &[Property::BaseDamageDot(Element::Fire)],
    );
    s.waves[0][0].stats.speed = 90.;
    for (event, amount) in [
        (BattleEvent::BeforeDotDamage, 1.),
        (BattleEvent::BeforeBurnDamage, 10.),
    ] {
        s.mechanics
            .register_trigger(Trigger::new(SOURCE, event, vec![count(amount)]));
    }
    let step = |mode| {
        apply(ModifierOptions {
            lifetime_step: Some(mode),
            ..Default::default()
        })
    };
    s.allies[0].actions[0].effects = vec![first, step(ClockOnly), step(ResolvePeriodic)];
    for (actions, hp, energy, ticks) in [(1, 998., 11., [3, 2, 2]), (2, 993., 44., [2, 1, 1])] {
        s.max_actions = actions;
        let result = simulate(&s, 1).unwrap();
        let holder = state(&result, HOLDER);
        close(holder.hp, hp);
        close(state(&result, SOURCE).energy, energy);
        assert_eq!(
            holder
                .modifiers
                .iter()
                .map(|m| m.remaining_ticks)
                .collect::<Vec<_>>(),
            ticks.map(Some)
        );
    }
}

#[test]
fn replacing_the_original_in_a_callback_preserves_the_new_damage_and_clock() {
    for event in [
        BattleEvent::BuffApplied,
        BattleEvent::BeforeDotDamage,
        BattleEvent::BeforeDamage,
        BattleEvent::BeforeDotHit,
        BattleEvent::DamageResolved,
    ] {
        let (mut s, first) = setup(
            StackMode::ReplaceBySource,
            &[Property::BaseDamageDot(Element::Fire)],
        );
        // 纯替换沿用同源 DOT 序号，移除再挂则连 DOT 序号也改变。
        let mut effects = vec![];
        if matches!(
            event,
            BattleEvent::BuffApplied | BattleEvent::DamageResolved
        ) {
            effects.push(Effect::RemoveModifier {
                id: ID.into(),
                target: Target::EventTarget,
                from_any_source: false,
            });
        }
        effects.push(first);
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(SOURCE, event, effects)
        });
        s.allies[0].actions[0].effects = vec![apply(ModifierOptions {
            lifetime_step: Some(ResolvePeriodic),
            on_success: vec![count(1.)],
            ..Default::default()
        })];
        let result = simulate(&s, 1).unwrap();
        close(state(&result, SOURCE).energy, 1.);
        let holder = state(&result, HOLDER);
        close(
            holder.hp,
            if event == BattleEvent::DamageResolved {
                998.
            } else {
                1000.
            },
        );
        assert_eq!(holder.modifiers.len(), 1);
        assert_eq!(
            (
                holder.modifiers[0].stacks,
                holder.modifiers[0].remaining_ticks
            ),
            (1, Some(3))
        );
    }
}

#[test]
fn periodic_healing_uses_only_the_new_stacks_and_leaves_hit_healing_idle() {
    for (property, expected) in [
        (Property::PeriodicHealing, 502.),
        (Property::HealingOnHit, 500.),
    ] {
        let (mut s, first) = setup(StackMode::Independent, &[property]);
        s.waves[0][0].initial_hp = 500.;
        s.allies[0].actions[0].effects = vec![
            first,
            apply(ModifierOptions {
                lifetime_step: Some(ResolvePeriodic),
                duration_ticks: Some(number(1.)),
                ..Default::default()
            }),
        ];
        let result = simulate(&s, 1).unwrap();
        let holder = state(&result, HOLDER);
        close(holder.hp, expected);
        assert_eq!(holder.modifiers.len(), 1);
        assert_eq!(holder.modifiers[0].remaining_ticks, Some(3));
    }
}

#[test]
fn interrupted_turn_heals_charge_only_the_executed_instance() {
    for revive in [false, true] {
        let (mut s, _) = setup(StackMode::Independent, &[Property::PeriodicHealing]);
        s.allies[0].initial_hp = 500.;
        s.allies[0].revival = revive.then_some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        let regen = |stacks| Effect::AddModifier {
            id: ID.into(),
            target: Target::SelfUnit,
            stacks: number(stacks),
        };
        s.mechanics.register_trigger(Trigger::new(
            SOURCE,
            BattleEvent::BattleStart,
            vec![regen(1.), regen(2.)],
        ));
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            ..Trigger::new(SOURCE, BattleEvent::Heal, vec![Effect::ForceDefeatSelf])
        });
        let result = simulate(&s, 1).unwrap();
        let holder = state(&result, SOURCE);
        // 首跳的回调中断了旧生命的队列。立即复活也要等下个自然回合才轮到第二项。
        close(holder.hp, if revive { 500. } else { 0. });
        let ticks: Vec<_> = holder.modifiers.iter().map(|m| m.remaining_ticks).collect();
        assert_eq!(ticks, [Some(2), Some(3)]);
    }
}

#[test]
fn refreshing_a_pending_heal_on_the_same_installation_waits_for_next_turn() {
    let (mut s, regen) = setup(StackMode::AddBySource, &[Property::PeriodicHealing]);
    s.waves[0][0].stats.speed = 90.;
    s.waves[0][0].initial_hp = 500.;
    s.max_actions = 2;
    let first = timed_status(
        &mut s,
        "first",
        StatusKind::Buff,
        3,
        &[Property::PeriodicHealing],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/first")
        .unwrap()
        .lifetime
        .as_mut()
        .unwrap()
        .event = BattleEvent::NormalTurnStartEnd;
    s.allies[0].actions[0].effects = vec![first, regen.clone()];
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(SOURCE, BattleEvent::Heal, vec![regen])
    });
    let result = simulate(&s, 1).unwrap();
    let holder = state(&result, HOLDER);
    close(holder.hp, 501.);
    assert_eq!(holder.modifiers[0].remaining_ticks, Some(2));
    assert_eq!(holder.modifiers[1].stacks, 2);
    assert_eq!(holder.modifiers[1].remaining_ticks, Some(3));
}

#[test]
fn a_step_inside_another_dot_does_not_arm_a_second_tick_at_phase_end() {
    let (mut s, first) = setup(
        StackMode::Independent,
        &[Property::BaseDamageDot(Element::Fire)],
    );
    s.waves[0][0].stats.speed = 90.;
    s.max_actions = 2;
    s.allies[0].actions[0].effects = vec![first];
    let nested = apply(ModifierOptions {
        lifetime_step: Some(ResolvePeriodic),
        ..Default::default()
    });
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(SOURCE, BattleEvent::BeforeDotDamage, vec![nested])
    });
    let result = simulate(&s, 1).unwrap();
    let holder = state(&result, HOLDER);
    // 一层原件自然跳伤，两层新件立即跳伤。各自只消耗一次寿命。
    close(holder.hp, 997.);
    assert_eq!(holder.modifiers.len(), 2);
    assert_eq!(holder.modifiers[0].remaining_ticks, Some(2));
    assert_eq!(holder.modifiers[1].remaining_ticks, Some(2));
}
