//! 自动选招、目标评分与手动操作共用同一个合成场景。
use crate::common::*;
use battle_core::{
    decision::{DecisionPoint, Operation},
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

fn line(row: BattleRow, slot: usize) -> BattlePosition {
    BattlePosition::Line { row, slot }
}

fn aid_scene() -> Scenario {
    let mut actor = unit(UnitId(0), 100.);
    actor.actions = vec![
        Action {
            kind: ActionKind::Skill,
            ..action(
                "aid",
                vec![Effect::Energy {
                    target: Target::AbilityTarget,
                    amount: 10.,
                }],
            )
        },
        action("basic", vec![damage(10., Target::AbilityTarget)]),
    ];
    let mut s = scenario(
        vec![actor, unit(UnitId(1), 1.), unit(UnitId(2), 1.)],
        vec![vec![unit(UnitId(3), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.ally_positions = vec![
        line(BattleRow::Front, 0),
        line(BattleRow::Front, 1),
        line(BattleRow::Back, 0),
    ];
    s.mechanics
        .ally_target_actions
        .insert(UnitId(0), ["aid".into()].into());
    s
}

fn turn(session: &mut BattleSession<'_>) -> (u64, Vec<Operation>) {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing turn");
        };
        let id = d.id;
        if d.point == DecisionPoint::NormalTurn {
            return (id, d.legal.to_vec());
        }
        assert_eq!(d.point, DecisionPoint::Insert);
        session.submit(id, None).unwrap();
    }
}

#[test]
fn row_heal_checks_only_selectable_units_and_preserves_manual_targets() {
    let mut s = aid_scene();
    s.allies[1].initial_hp = 10.;
    s.allies[2].initial_hp = 501.;
    s.mechanics.auto_healing.insert(
        UnitId(0),
        [(
            "aid".into(),
            AutoHeal::AtMostOnRow {
                row: BattleRow::Back,
                limit: 0.5,
            },
        )]
        .into(),
    );
    let enemy_hp = |s: &Scenario| state(&simulate(s, 42).unwrap(), UnitId(3)).hp;
    close(enemy_hp(&s), 990.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, ops) = turn(&mut session);
    assert_eq!(ops.len(), 2);
    assert_eq!(
        session.legal_primary_targets(id, &ops[0]).unwrap(),
        [UnitId(0), UnitId(1), UnitId(2)]
    );
    session
        .submit_targeted(id, ops[0].clone(), UnitId(2))
        .unwrap();
    s.allies[2].initial_hp = 500.;
    close(enemy_hp(&s), 1000.);
    let mut hidden = s.clone();
    let hide = restrict_turn(
        &mut hidden,
        "hidden",
        Permission::Target,
        Target::SelfUnit,
        None,
    );
    hidden.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![hide],
    ));
    close(enemy_hp(&hidden), 990.);
    s.mechanics.ally_positions[2] = BattlePosition::Support;
    close(enemy_hp(&s), 990.);
    s.mechanics
        .auto_healing
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("aid".into(), AutoHeal::AtMost(0.5));
    close(enemy_hp(&s), 1000.);
}

#[test]
fn row_heal_rejects_invalid_thresholds_at_setup() {
    for limit in [-0.1, 1.1, f64::NAN] {
        let mut s = aid_scene();
        s.mechanics.auto_healing.insert(
            UnitId(0),
            [(
                "aid".into(),
                AutoHeal::AtMostOnRow {
                    row: BattleRow::Front,
                    limit,
                },
            )]
            .into(),
        );
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("invalid automatic heal threshold"),
            "{error}"
        );
    }
}
