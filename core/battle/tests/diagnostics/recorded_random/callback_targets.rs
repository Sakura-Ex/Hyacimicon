//! 监听器可读取施放者的目标，自行选敌只影响当前响应。
use super::*;

fn select() -> Effect {
    Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    }
}

fn enemy_response(point: TriggerPoint) -> Trigger {
    Trigger {
        subject: Some(UnitId(0).into()),
        ..Trigger::new(
            UnitId(1),
            point,
            vec![
                select(),
                Effect::Energy {
                    target: Target::AbilityTarget,
                    amount: 1.,
                },
            ],
        )
    }
}

#[test]
fn segment_end_listener_keeps_its_own_target_until_the_response_ends() {
    let mut s = input(vec![select(), damage(25., Target::AbilityTarget)]);
    s.mechanics
        .register_trigger(enemy_response(select().on_end()));
    for (chosen, expected) in [(None, UnitId(1)), (Some(UnitId(2)), UnitId(2))] {
        // 旧脚本在起手时已经点名，分段仍按自己的输入或默认规则重选。
        let mut script = normal_script(Some(UnitId(2)), vec![]);
        let mut choice = json!({"kind":"action","actor":0,"action":"strike"});
        if let Some(target) = chosen {
            choice["target"] = json!(target);
        }
        script["steps"].as_array_mut().unwrap().push(json!({
            "point":"segment_target", "choice": choice
        }));
        let report = run(&s, script, 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 1.);
        assert_eq!(damage_events(&report), [(expected, 25., false)]);
    }
}

#[test]
fn opposing_listener_leaves_the_first_controlled_read_to_the_caster() {
    let prep = Effect::Energy {
        target: Target::SelfUnit,
        amount: 2.,
    };
    let mut s = controlled_strike(vec![prep.clone(), damage(25., Target::AbilityTarget)]);
    s.mechanics.register_trigger(enemy_response(prep.on_end()));
    for taunted in [false, true] {
        let script = if taunted {
            force_taunt(&mut s, UnitId(2));
            controlled_script(&[])
        } else {
            controlled_script(&[UnitId(2)])
        };
        let report = run(&s, script, 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 3.);
        assert_eq!(damage_events(&report), [(UnitId(2), 25., false)]);
    }
}

#[test]
fn empty_selections_borrow_the_parent_context_and_return_its_primary() {
    let local = vec![
        Effect::Energy {
            target: Target::ContextTarget,
            amount: 1.,
        },
        select(),
        Effect::Energy {
            target: Target::AbilityTarget,
            amount: 2.,
        },
    ];
    let filtered = |condition| Effect::WithFilteredTargets {
        selection: TargetPattern::Single.selection(TargetSide::Opposing),
        condition,
        effects: local.clone(),
        empty_effects: local.clone(),
    };
    for nested in [
        filtered(Condition::HasLivingEnemy),
        filtered(Condition::SameUnit {
            left: Target::SelfUnit,
            right: Target::ContextTarget,
        }),
        Effect::WithNamedTarget {
            key: "missing".into(),
            effects: vec![],
            empty_effects: local.clone(),
        },
        Effect::RetargetAttackRandom {
            effects: vec![],
            empty_effects: local.clone(),
        },
    ] {
        let group = TargetPattern::Single.with_effects(
            TargetSide::Opposing,
            vec![nested, damage(25., Target::AbilityTarget)],
        );
        let s = input(vec![Effect::AttackInstance {
            effects: vec![group],
        }]);
        let report = run(&s, normal_script(Some(UnitId(2)), vec![]), 42).unwrap();
        assert_eq!(report["units"][2]["energy"], 1.);
        assert_eq!(report["units"][1]["energy"], 2.);
        assert_eq!(damage_events(&report), [(UnitId(2), 25., false)]);
    }
}

#[test]
fn a_nested_selection_restores_the_controlled_center_after_its_first_read() {
    let group = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![
            damage(1., Target::AbilityTarget),
            select(),
            damage(2., Target::AbilityTarget),
        ],
    };
    let s = controlled_strike(vec![group, damage(4., Target::AbilityTarget)]);
    let report = run(&s, controlled_script(&[UnitId(2)]), 42).unwrap();
    assert_eq!(
        damage_events(&report),
        [
            (UnitId(2), 1., false),
            (UnitId(1), 2., false),
            (UnitId(2), 1., false),
            (UnitId(1), 2., false),
            (UnitId(2), 4., false),
        ]
    );
}

#[test]
fn a_party_choice_preserves_the_first_controlled_draw_until_the_primary_is_read() {
    let party = Effect::ChoosePartyMember {
        effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 5.,
        }],
    };
    for choice in [
        party.clone(),
        Effect::Conditional {
            condition: Condition::HasLivingEnemy,
            then_effects: vec![party],
            else_effects: vec![],
        },
    ] {
        let s = controlled_strike(vec![
            choice,
            damage(1., Target::EnemyRandomUniform),
            damage(10., Target::AbilityTarget),
            damage(2., Target::AbilityTarget),
        ]);
        let report = run(&s, controlled_script(&[UnitId(1), UnitId(2)]), 42).unwrap();
        assert_eq!(report["units"][0]["energy"], 5.);
        assert_eq!(
            damage_events(&report),
            [
                (UnitId(1), 1., false),
                (UnitId(2), 10., false),
                (UnitId(2), 2., false)
            ]
        );
    }
}

#[test]
fn a_party_choice_shares_the_first_read_but_keeps_its_reselection_local() {
    for read_inside in [false, true] {
        let mut effects = vec![];
        if read_inside {
            effects.push(damage(1., Target::AbilityTarget));
        }
        effects.extend([select(), damage(2., Target::AbilityTarget)]);
        let s = controlled_strike(vec![
            Effect::ChoosePartyMember { effects },
            damage(4., Target::AbilityTarget),
        ]);
        let report = run(&s, controlled_script(&[UnitId(2)]), 42).unwrap();
        let mut expected = vec![(UnitId(1), 2., false), (UnitId(2), 4., false)];
        if read_inside {
            expected.insert(0, (UnitId(2), 1., false));
        }
        assert_eq!(damage_events(&report), expected);
    }
}
