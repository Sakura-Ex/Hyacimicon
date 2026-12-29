//! 用合成任务检查显式挂载的时点、运行实例和参数隔离。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    dynamic_scope::DynamicScope::Ability,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression,
    model::{Target::*, *},
    modifiers::{ModifierDefinition, StackMode},
    variables::VariableId,
};

const HERO: UnitId = UnitId(0);
const BOSS: UnitId = UnitId(1);
const SLOT: VariableId = VariableId::new(0);

fn scene(rule: AbilityLifecycle, effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(vec![unit(HERO, 100.)], vec![vec![unit(BOSS, 1.)]]);
    s.mechanics.ability_lifecycles.insert("relay".into(), rule);
    s.allies[0].actions = vec![action("test", effects)];
    s.max_actions = 1;
    s
}

fn add(target: Target) -> Effect {
    Effect::AddAbility {
        id: "relay".into(),
        target,
        variables: vec![],
    }
}

fn remove(target: Target) -> Effect {
    Effect::RemoveAbility {
        id: "relay".into(),
        target,
    }
}

fn energy(amount: f64) -> Effect {
    Effect::Energy {
        target: SelfUnit,
        amount,
    }
}

fn attached(effects: Vec<Effect>) -> Effect {
    Effect::WithAttachedAbility {
        id: "relay".into(),
        effects,
    }
}

#[test]
fn only_explicit_removal_cleans_the_opposing_team_after_a_phase_change() {
    let mark = |id: &str| Effect::AddModifier {
        id: id.into(),
        target: AllEnemies,
        stacks: Expression::Constant { value: 1. },
    };
    let clear = |id: &str| Effect::RemoveModifier {
        id: id.into(),
        target: AllEnemies,
        from_any_source: false,
    };
    let mut s = scene(
        AbilityLifecycle {
            on_add: vec![mark("first"), mark("second")],
            on_remove: vec![clear("first"), clear("second"), energy(4.)],
        },
        vec![
            remove(AbilityTarget),
            add(SelfUnit),
            add(AbilityTarget),
            add(AbilityTarget),
            damage(1500., AbilityTarget),
        ],
    );
    for id in ["first", "second"] {
        s.mechanics.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: 3,
                lifetime: None,
                properties: vec![],
            },
        );
    }
    s.mechanics.enemy_phases.insert(
        BOSS,
        vec![EnemyPhase {
            max_hp: 500.,
            clear_modifiers: true,
            ..Default::default()
        }],
    );
    let check = Effect::Conditional {
        condition: Condition::HasAbility {
            id: "relay".into(),
            target: EventTarget,
        },
        then_effects: vec![energy(1.)],
        else_effects: vec![],
    };
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::EnemyPhaseChanged,
        vec![check, attached(vec![energy(2.)])],
    ));
    let r = simulate(&s, 1).unwrap();
    assert_eq!(state(&r, BOSS).phase, 2);
    assert!(state(&r, BOSS).modifiers.is_empty());
    close(state(&r, HERO).energy, 3.);
    let marks = &state(&r, HERO).modifiers;
    assert_eq!(marks.len(), 2);
    assert!(marks
        .iter()
        .all(|m| m.source == BOSS.into() && m.stacks == 1));

    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::EnemyPhaseChanged,
        vec![
            remove(EventTarget),
            remove(EventTarget),
            attached(vec![energy(8.)]),
        ],
    ));
    let r = simulate(&s, 1).unwrap();
    assert!(state(&r, HERO).modifiers.is_empty());
    close(state(&r, HERO).energy, 11.);
    close(state(&r, BOSS).energy, 4.);
}

#[test]
fn initialization_and_removal_select_for_the_holder_then_return_to_the_caster() {
    let task = vec![
        Effect::Energy {
            target: AbilityTarget,
            amount: 1.,
        },
        Effect::SelectNextEnemy {
            target: EnemyLowestHp,
        },
        Effect::Energy {
            target: AbilityTarget,
            amount: 2.,
        },
    ];
    let s = scene(
        AbilityLifecycle {
            on_add: task.clone(),
            on_remove: task,
        },
        vec![
            add(AbilityTarget),
            damage(5., AbilityTarget),
            remove(AbilityTarget),
            damage(10., AbilityTarget),
        ],
    );
    let result = simulate(&s, 42).unwrap();
    close(state(&result, HERO).energy, 4.);
    close(state(&result, HERO).hp, 1000.);
    close(state(&result, BOSS).energy, 2.);
    close(state(&result, BOSS).hp, 985.);
}

#[test]
fn initialization_can_remove_itself_and_the_next_add_runs_again() {
    let s = scene(
        AbilityLifecycle {
            on_add: vec![add(SelfUnit), attached(vec![energy(1.)]), remove(SelfUnit)],
            on_remove: vec![remove(SelfUnit), attached(vec![energy(50.)]), energy(2.)],
        },
        vec![add(SelfUnit), add(SelfUnit), attached(vec![energy(30.)])],
    );
    close(state(&simulate(&s, 2).unwrap(), HERO).energy, 6.);
}

#[test]
fn nested_calls_release_their_budget_and_both_callback_cycles_stop() {
    let nested = (0..16).fold(energy(1.), |body, _| attached(vec![body]));
    let s = scene(
        AbilityLifecycle::default(),
        vec![add(SelfUnit), nested.clone(), nested],
    );
    close(state(&simulate(&s, 2).unwrap(), HERO).energy, 2.);

    for rule in [
        AbilityLifecycle {
            on_add: vec![remove(SelfUnit)],
            on_remove: vec![add(SelfUnit)],
        },
        AbilityLifecycle {
            on_add: vec![],
            on_remove: vec![add(SelfUnit), remove(SelfUnit)],
        },
    ] {
        let s = scene(rule, vec![add(SelfUnit), remove(SelfUnit)]);
        assert_eq!(
            simulate(&s, 2).unwrap_err(),
            "ability task nesting exceeds 16 for relay on 0"
        );
    }
}

fn slot() -> Expression {
    Expression::ScopedVariable {
        scope: Ability,
        id: SLOT,
    }
}

fn set_slot(value: f64) -> Effect {
    Effect::SetScopedDynamicValue {
        scope: Ability,
        id: SLOT,
        value: Expression::Constant { value },
    }
}

fn pass(value: Expression) -> Effect {
    Effect::AddAbility {
        id: "relay".into(),
        target: SelfUnit,
        variables: vec![(SLOT, value)],
    }
}

fn read_slot() -> Effect {
    Effect::DynamicEnergy {
        target: SelfUnit,
        amount: slot(),
    }
}

#[test]
fn reattachment_keeps_old_cleanup_new_parameters_and_caller_frames_separate() {
    // 第一次初始化立刻解除自身，清理任务用新参数重挂。第二次初始化保留挂载。
    let reset = Effect::Conditional {
        condition: Condition::Compare {
            left: slot(),
            comparison: Comparison::Equal,
            right: Expression::Constant { value: 3. },
        },
        then_effects: vec![remove(SelfUnit)],
        else_effects: vec![],
    };
    let s = scene(
        AbilityLifecycle {
            on_add: vec![read_slot(), reset, set_slot(20.)],
            on_remove: vec![pass(Expression::Constant { value: 7. }), read_slot()],
        },
        vec![Effect::WithDynamicScope {
            scope: Ability,
            effects: vec![
                set_slot(3.),
                pass(slot()),
                pass(Expression::Variable {
                    key: "unset".into(),
                }),
                attached(vec![set_slot(5.), read_slot()]),
                attached(vec![read_slot()]),
                read_slot(),
            ],
        }],
    );
    // 两次初始化、旧参数清理、本次参数覆盖、重新读挂载参数、外层调用。
    close(
        state(&simulate(&s, 3).unwrap(), HERO).energy,
        3. + 7. + 3. + 5. + 7. + 3.,
    );
}

#[test]
fn resummoning_into_the_same_reserve_gives_the_new_unit_its_own_ability() {
    let mut s = scene(
        AbilityLifecycle {
            on_add: vec![
                read_slot(),
                Effect::Energy {
                    target: EnemySummoner,
                    amount: 1.,
                },
            ],
            on_remove: vec![Effect::Energy {
                target: AllEnemies,
                amount: 20.,
            }],
        },
        vec![damage(20., EnemyLowestHp)],
    );
    let boss = &mut s.waves[0][0];
    boss.stats.speed = 150.;
    boss.actions = vec![action(
        "summon",
        vec![Effect::SummonEnemyWith {
            reserve: Some(0),
            position: EnemyPlacement::Last,
            inherit: Default::default(),
            delay_ratio: 1.,
            on_created: vec![Effect::AddAbility {
                id: "relay".into(),
                target: ContextTarget,
                variables: vec![(SLOT, Expression::Variable { key: "seed".into() })],
            }],
        }],
    )];
    let mut child = unit(UnitId(2), 10.);
    child.initial_hp = 10.;
    s.waves[0].push(child);
    s.mechanics.enemy_reserves.insert(UnitId(2), BOSS);
    s.mechanics
        .dynamic_values
        .insert(BOSS, [("seed".into(), 5.)].into());
    s.max_actions = 3;
    let r = simulate(&s, 4).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(3)).energy, 5.);
    close(state(&r, BOSS).energy, 2.);
    close(state(&r, HERO).energy, 0.);
}

#[test]
fn copied_skill_shares_one_attachment_but_runs_its_own_body() {
    let mut s = scene(
        AbilityLifecycle {
            on_add: vec![energy(5.)],
            on_remove: vec![energy(30.)],
        },
        vec![
            add(SelfUnit),
            attached(vec![energy(1.)]),
            damage(10., AbilityTarget),
        ],
    );
    s.allies[0].actions[0].kind = ActionKind::Skill;
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BeforeActionCopy,
        vec![Effect::CopyAction],
    ));
    s.max_actions = 2;
    s.max_av = 110.;
    let r = simulate(&s, 5).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, BOSS).hp, 980.);
    close(state(&r, HERO).energy, 7.);
}

#[test]
fn fork_inherits_the_attachment_and_removing_it_only_affects_that_branch() {
    let mut s = scene(
        AbilityLifecycle {
            on_add: vec![energy(1.)],
            on_remove: vec![read_slot()],
        },
        vec![remove(SelfUnit), attached(vec![energy(40.)])],
    );
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BattleStart,
        vec![pass(Expression::Constant { value: 6. })],
    ));
    s.allies[0].actions.push(Action {
        kind: ActionKind::Skill,
        ..action("keep", vec![attached(vec![read_slot(), read_slot()])])
    });
    let mut root = BattleSession::new(&s, 6).unwrap();
    assert!(matches!(root.advance().unwrap(), BattleStep::Decision(_)));
    for (session, choice, expected) in [(root.fork().unwrap(), 0, 7.), (root, 1, 13.)] {
        let r = session
            .run_with_choices(&mut || false, &mut |_, legal| {
                legal.iter().find(|op| op.action == choice).cloned()
            })
            .unwrap();
        close(state(&r, HERO).energy, expected);
    }
}

#[test]
fn declarations_bind_both_task_lists_and_errors_identify_invalid_inputs() {
    let missing = Effect::AddModifier {
        id: "missing".into(),
        stacks: Expression::Constant { value: 1. },
        target: SelfUnit,
    };
    for (on_add, on_remove) in [(vec![missing.clone()], vec![]), (vec![], vec![missing])] {
        let s = scene(AbilityLifecycle { on_add, on_remove }, vec![energy(0.)]);
        assert_eq!(
            simulate(&s, 7).unwrap_err(),
            "unknown modifier definition missing"
        );
    }
    let mut s = scene(AbilityLifecycle::default(), vec![add(SelfUnit)]);
    s.mechanics.ability_lifecycles.clear();
    assert_eq!(
        simulate(&s, 7).unwrap_err(),
        "unknown ability lifecycle relay"
    );
    let param = (SLOT, Expression::Constant { value: 1. });
    let duplicate = Effect::AddAbility {
        target: SelfUnit,
        id: "relay".into(),
        variables: vec![param.clone(), param],
    };
    let s = scene(AbilityLifecycle::default(), vec![duplicate]);
    assert_eq!(
        simulate(&s, 7).unwrap_err(),
        "duplicate ability slot 0 for relay"
    );
}
