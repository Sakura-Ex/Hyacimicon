//! 变身实体在当前选招、预选和插入窗口读取条件，保留短路顺序和原始求值错误。
use super::*;

fn positive(field: ResourceField) -> Condition {
    Condition::Compare {
        left: Resource::Punchlines.read(field),
        comparison: Comparison::Greater,
        right: Expression::Constant { value: 0. },
    }
}

fn form(s: &mut Scenario) -> &mut Transformation {
    s.mechanics.transformations.get_mut(&UnitId(0)).unwrap()
}

fn with_fallback(checks: Vec<Condition>) -> Scenario {
    let mut s = single_turn_form();
    let rule = form(&mut s);
    rule.turns = 2;
    rule.entity_actions
        .push(action("fallback", vec![damage(2., Target::AllEnemies)]));
    rule.actions.push(("fallback".into(), vec![]));
    rule.required.insert("strike".into(), checks);
    s
}

fn manual(s: &Scenario) -> Result<BattleResult, String> {
    BattleSession::new(s, 42)
        .unwrap()
        .run_with_choices(&mut || false, &mut |_, legal| legal.first().cloned())
}

fn check_error(s: &Scenario, action: &str, reason: &str) {
    for outcome in [simulate(s, 42), manual(s)] {
        let error = outcome.map(|r| state(&r, UnitId(1)).hp).unwrap_err();
        assert!(
            error.contains(action) && error.contains("required") && error.contains(reason),
            "{error}"
        );
    }
}

#[test]
fn a_requirement_must_name_an_action_on_the_temporary_entity() {
    let mut s = single_turn_form();
    let rule = form(&mut s);
    rule.required
        .insert("strkie".into(), vec![positive(ResourceField::Amount)]);
    let error = match battle_core::engine::PreparedBattle::new(&s) {
        Ok(_) => panic!("accepted a requirement for a missing action"),
        Err(error) => error,
    };
    assert!(
        error.contains("strkie") && error.contains("required"),
        "{error}"
    );
}

#[test]
fn a_fallback_cannot_hide_a_failed_requirement() {
    let s = with_fallback(vec![positive(ResourceField::Maximum)]);
    check_error(&s, "strike", "resource maximum");

    let s = with_fallback(vec![Condition::ContextTargetIsEventSource]);
    check_error(&s, "strike", "missing scoped target");
}

#[test]
fn false_skips_the_action_and_short_circuits_the_remaining_checks() {
    let absent = positive(ResourceField::Amount);
    let invalid = positive(ResourceField::Maximum);
    for checks in [
        vec![absent.clone()],
        vec![absent.clone(), invalid.clone()],
        vec![Condition::All {
            conditions: vec![absent, invalid.clone()],
        }],
    ] {
        let s = with_fallback(checks);
        for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
            close(state(&result, UnitId(1)).hp, 998.);
        }
    }

    let s = with_fallback(vec![Condition::Any {
        conditions: vec![Condition::HasSelectableEnemy, invalid],
    }]);
    for result in [simulate(&s, 42).unwrap(), stepped(&s)] {
        assert_eq!(result.outcome, Outcome::Victory);
    }
}

#[test]
fn disabled_actions_do_not_read_their_requirements() {
    let mut costly = with_fallback(vec![positive(ResourceField::Maximum)]);
    let mut replaced = costly.clone();
    let mut sealed = costly.clone();
    form(&mut costly).entity_actions[0].sp_cost = 1;
    let _ = war_buff(&mut replaced, "stance", &[]);
    replaced
        .mechanics
        .action_replacements
        .insert("stance".into(), vec!["strike".into()]);
    let lock = timed_status(
        &mut sealed,
        "lock",
        StatusKind::Debuff,
        1,
        &[battle_core::modifiers::Property::Restrict(
            Permission::Skill,
        )],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    form(&mut sealed).entity_actions[0].kind = ActionKind::Skill;
    form(&mut sealed).enter_effects.push(lock);
    for scene in [costly, replaced, sealed] {
        for result in [simulate(&scene, 42).unwrap(), stepped(&scene)] {
            close(state(&result, UnitId(1)).hp, 998.);
        }
    }
}

#[test]
fn only_automatic_selection_reads_priority_conditions_in_order() {
    let mut s = with_fallback(vec![]);
    form(&mut s).actions[1]
        .1
        .push(positive(ResourceField::Maximum));
    assert_eq!(simulate(&s, 42).unwrap().outcome, Outcome::Victory);
    // 首选条件为假后才轮到下一招，手动菜单仍保留首选。
    form(&mut s).actions[0].1 = vec![
        positive(ResourceField::Amount),
        Condition::ContextTargetIsEventSource,
    ];
    assert_eq!(stepped(&s).outcome, Outcome::Victory);
    let error = simulate(&s, 42).unwrap_err();
    assert!(
        error.contains("fallback")
            && error.contains("actions")
            && error.contains("resource maximum"),
        "{error}"
    );
}

#[test]
fn a_failed_menu_keeps_its_error_after_the_first_legal_action() {
    let mut s = with_fallback(vec![]);
    form(&mut s)
        .required
        .insert("fallback".into(), vec![positive(ResourceField::Maximum)]);
    let mut session = BattleSession::new_player(&s, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("missing opening ultimate");
    };
    assert_eq!(d.point, DecisionPoint::Insert);
    let (id, enter) = (d.id, d.legal.first().cloned());
    session.submit(id, enter).unwrap();
    let error = session.advance().unwrap_err();
    assert!(
        error.contains("fallback")
            && error.contains("required")
            && error.contains("resource maximum"),
        "{error}"
    );
    assert_eq!(session.advance().unwrap_err(), error);
}

fn request_probe(rule: &mut Transformation, kind: RequestKind, action_kind: ActionKind) {
    rule.entity_actions.push(Action {
        kind: action_kind,
        ..action("probe", vec![damage(2., Target::AllEnemies)])
    });
    rule.enter_effects.push(Effect::Request {
        kind,
        action: Some("probe".into()),
        target: Target::SelfUnit,
    });
}

#[test]
fn opening_callbacks_can_make_a_later_requirement_fail() {
    for (event, request) in [
        (BattleEvent::BeforeActionCopy, None),
        (
            BattleEvent::ExtraTurnStart,
            Some((RequestKind::ExtraTurn, ActionKind::Basic)),
        ),
        (
            BattleEvent::InsertEffectsStart,
            Some((RequestKind::InsertEffects, ActionKind::InsertEffects)),
        ),
    ] {
        let mut s = single_turn_form();
        let changed = war_buff(&mut s, "changed", &[]);
        s.mechanics.triggers.push(hook(UnitId(2), event, changed));
        let rule = form(&mut s);
        let name = if let Some((kind, action_kind)) = request {
            request_probe(rule, kind, action_kind);
            "probe"
        } else {
            rule.turns = 2;
            "strike"
        };
        // 开始回调前由第一项短路。回调改变状态后，复查必须读到第二项。
        rule.required.insert(
            name.into(),
            vec![Condition::Any {
                conditions: vec![
                    Condition::Not {
                        condition: Box::new(Condition::HasModifier {
                            id: "changed".into(),
                            target: Target::SelfUnit,
                        }),
                    },
                    positive(ResourceField::Maximum),
                ],
            }],
        );
        check_error(&s, name, "resource maximum");
    }
}

#[test]
fn requests_propagate_failed_requirements_before_abort_or_reselection() {
    for (kind, action_kind) in [
        (RequestKind::ExtraTurn, ActionKind::Basic),
        (RequestKind::FollowUp, ActionKind::FollowUp),
        (RequestKind::InsertEffects, ActionKind::InsertEffects),
    ] {
        // 变身时钟直接走尾击，只有本次请求会检查 probe。
        let mut s = single_turn_form();
        let rule = form(&mut s);
        request_probe(rule, kind, action_kind);
        rule.required
            .insert("probe".into(), vec![positive(ResourceField::Maximum)]);
        check_error(&s, "probe", "resource maximum");
    }
}
