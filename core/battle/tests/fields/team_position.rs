//! 阵位条件在筛选前读取整排，并在每次命中时重新检查。
use super::*;
use FormationEnd::{HighSlot, LowSlot};
use TeamPosition::*;

fn at(target: Target, ally: bool, position: TeamPosition) -> Condition {
    Condition::AtTeamPosition {
        target,
        ally,
        row: BattleRow::Front,
        position,
    }
}

fn mark_opponents(condition: Condition) -> Effect {
    Effect::WithFilteredTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        condition,
        effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 1.,
        }],
        empty_effects: vec![],
    }
}

#[test]
fn slots_keep_gaps_and_ordered_positions_follow_the_selected_end_and_row() {
    use BattlePosition::Line;
    use BattleRow::{Back, Front};

    let mut s = scenario(
        (0..5).map(|id| unit(UnitId(id), 10.)).collect(),
        vec![vec![unit(UnitId(5), 120.)]],
    );
    s.max_actions = 1;
    // 敌方出手。前排实际顺序为 1、3、空、2、0，后台另有同槽号的单位。
    let line = |row, slot| Line { row, slot };
    s.mechanics.ally_positions = vec![
        line(Front, 4),
        line(Front, 0),
        line(Front, 3),
        line(Front, 1),
        line(Back, 1),
    ];
    let from = |end, offset| FromEnd { end, offset };
    let middle = |even| Middle { even };
    for (position, expected) in [
        (Slot(2), vec![]),
        (Slot(1), vec![3]),
        (from(LowSlot, 2), vec![2]),
        (from(HighSlot, 0), vec![0]),
        (from(HighSlot, 1), vec![2]),
        (from(LowSlot, 4), vec![]),
        (Flanked, vec![]),
        (middle(EvenMiddle::Neither), vec![]),
        (middle(EvenMiddle::Both), vec![2, 3]),
        (middle(EvenMiddle::Near(LowSlot)), vec![3]),
        (middle(EvenMiddle::Near(HighSlot)), vec![2]),
    ] {
        let check = |ally| at(Target::ContextTarget, ally, position);
        s.waves[0][0].actions[0].effects = vec![mark_opponents(Condition::All {
            conditions: vec![
                check(true),
                Condition::Not {
                    condition: Box::new(check(false)),
                },
            ],
        })];
        let r = simulate(&s, 1).unwrap();
        for id in 0..5 {
            let energy = state(&r, UnitId(id)).energy;
            assert_eq!(
                energy,
                if expected.contains(&id) { 1. } else { 0. },
                "{position:?} unit {id}"
            );
        }
    }
}

#[test]
fn half_and_middle_can_intersect_in_mirrored_filters() {
    let check = |position| at(Target::ContextTarget, false, position);
    // 四人按两个中位判断，五人按两侧均有相邻单位判断。
    let middle = Middle {
        even: EvenMiddle::Both,
    };
    for (len, interior) in [(4, middle), (5, Flanked)] {
        let mut s = scenario(
            vec![unit(UnitId(0), 120.)],
            vec![(1..=len).map(|id| unit(UnitId(id), 10.)).collect()],
        );
        s.max_actions = 1;
        for (end, opposite, expected) in [(LowSlot, HighSlot, 2), (HighSlot, LowSlot, len - 1)] {
            s.allies[0].actions[0].effects = vec![mark_opponents(Condition::All {
                conditions: vec![
                    check(Half(end)),
                    check(interior),
                    Condition::Not {
                        condition: Box::new(check(Half(opposite))),
                    },
                ],
            })];
            let r = simulate(&s, 1).unwrap();
            for id in 1..=len {
                close(
                    state(&r, UnitId(id)).energy,
                    if id == expected { 1. } else { 0. },
                );
            }
        }
    }
}

#[test]
fn hit_checks_use_the_living_pair_and_recount_after_death() {
    let middle = Middle {
        even: EvenMiddle::Neither,
    };
    let bonus = |target| X::When {
        condition: Box::new(Condition::All {
            conditions: vec![
                at(Target::SelfUnit, true, Slot(0)),
                at(target, false, middle),
            ],
        }),
        value: Box::new(constant(0.5)),
    };
    let mut s = hit_scene(bonus(Target::ContextTarget));
    s.waves[0][1].initial_hp = 50.;
    let r = simulate(&s, 1).unwrap();
    // 首轮有两人，中位为空。第二轮只剩第一人，命中加成生效。
    close(state(&r, UnitId(1)).hp, 1000. - 100. - 200.);
    assert!(!state(&r, UnitId(2)).alive);
    let error = simulate(&hit_scene(bonus(Target::EventTarget)), 1).unwrap_err();
    assert!(
        error.contains("unsupported hit target EventTarget"),
        "{error}"
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn position_and_even_middle_policy_require_explicit_bindings() {
    let condition = at(
        Target::SelfUnit,
        true,
        Middle {
            even: EvenMiddle::Near(LowSlot),
        },
    );
    let mut value = serde_json::to_value(&condition).unwrap();
    assert_eq!(
        serde_json::from_value::<Condition>(value.clone()).unwrap(),
        condition
    );
    value["position"]["middle"] = serde_json::json!({});
    let err = serde_json::from_value::<Condition>(value.clone()).unwrap_err();
    assert!(err.to_string().contains("missing field `even`"), "{err}");
    value.as_object_mut().unwrap().remove("position");
    let err = serde_json::from_value::<Condition>(value).unwrap_err();
    assert!(
        err.to_string().contains("missing field `position`"),
        "{err}"
    );
}
