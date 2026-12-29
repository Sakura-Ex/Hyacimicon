//! 用单次合成动作检查脚本循环的求值时机和待核查任务的执行路径。

use crate::common::{action, scenario, state, unit};
use battle_core::{engine::simulate, expression::Expression, model::*};

/// 让先手单位执行一次脚本，返回执行后的计数。
fn run(count: f64, effects: Vec<Effect>) -> Result<f64, String> {
    let mut actor = unit(UnitId(0), 100.);
    actor.actions = vec![action("script", effects)];
    let mut input = scenario(vec![actor], vec![vec![unit(UnitId(1), 1.)]]);
    input.max_actions = 1;
    input
        .mechanics
        .dynamic_values
        .insert(UnitId(0), [("count".into(), count)].into());
    let result = simulate(&input, 0)?;
    Ok(state(&result, UnitId(0)).dynamic_values[&"count".into()])
}

/// 读取施放者当前的计数。
fn counter() -> Expression {
    Expression::Variable {
        key: "count".into(),
    }
}

/// 每轮将计数减一，供下一轮条件读取。
fn decrement() -> Effect {
    Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: "count".into(),
        value: Expression::Subtract {
            left: Box::new(counter()),
            right: Box::new(Expression::Constant { value: 1. }),
        },
    }
}

/// 每轮开始时检查计数是否仍达到指定阈值。
fn while_at_least(minimum: f64, max_count: Option<Expression>, effects: Vec<Effect>) -> Effect {
    Effect::RepeatWhile {
        condition: Condition::Compare {
            left: counter(),
            comparison: Comparison::GreaterEqual,
            right: Expression::Constant { value: minimum },
        },
        max_count,
        effects,
    }
}

/// 构造带有合成文件路径和嵌套指针的待核查任务。
fn pending() -> Effect {
    Effect::PendingTask {
        source: "fixtures/script.json".into(),
        pointer: "/actions/0/tasks/2".into(),
        kind: "SyntheticTask".into(),
    }
}

#[test]
fn repeat_while_rechecks_the_counter_before_each_iteration() {
    let limit = Some(Expression::Constant { value: 5. });
    let effect = while_at_least(2., limit, vec![decrement()]);
    assert_eq!(run(3., vec![effect]), Ok(1.));
}

#[test]
fn repeat_while_captures_the_limit_once_at_entry() {
    let effect = while_at_least(0., Some(counter()), vec![decrement()]);
    assert_eq!(run(3., vec![effect]), Ok(0.));
}

#[test]
fn zero_iterations_and_unselected_branches_skip_pending_tasks() {
    let effects = vec![
        while_at_least(
            1.,
            Some(Expression::Constant { value: 0. }),
            vec![pending()],
        ),
        while_at_least(2., None, vec![pending()]),
        Effect::Conditional {
            condition: Condition::ActionKind {
                kind: ActionKind::Basic,
            },
            then_effects: vec![decrement()],
            else_effects: vec![pending()],
        },
    ];
    assert_eq!(run(1., effects), Ok(0.));
}

#[test]
fn reached_pending_task_reports_original_location_and_kind() {
    let effect = while_at_least(1., None, vec![pending()]);
    let error = run(1., vec![effect]).unwrap_err();
    assert!(
        error.contains("fixtures/script.json#/actions/0/tasks/2"),
        "{error}"
    );
    assert!(error.contains("SyntheticTask"), "{error}");
}

#[test]
fn repeat_while_validates_the_limit_before_testing_the_condition() {
    for value in [-1., 0.5, 10_001.] {
        let effect = while_at_least(1., Some(Expression::Constant { value }), vec![]);
        let error = run(0., vec![effect]).unwrap_err();
        assert!(error.contains("repeat count"), "{value}: {error}");
    }
}

#[test]
fn repeat_while_accepts_the_last_iteration_and_rejects_an_endless_empty_body() {
    let until_zero = while_at_least(1., None, vec![decrement()]);
    assert_eq!(run(10_000., vec![until_zero]), Ok(0.));

    let capped = while_at_least(1., Some(Expression::Constant { value: 10_000. }), vec![]);
    assert_eq!(run(1., vec![capped]), Ok(1.));

    let endless = while_at_least(1., None, vec![]);
    let error = run(1., vec![endless]).unwrap_err();
    assert!(error.contains("budget exceeded"), "{error}");
}
