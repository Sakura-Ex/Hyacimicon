use super::{aha_transform::ascended, *};
use crate::{
    CompletedNode, NodeResult, Position,
    route::{RouteProgress, session::MatchSession},
};
use battle_core::{
    diagnostics::ScenarioFile,
    engine::simulate,
    model::{Effect, Target},
};

#[test]
fn opening_miracles_apply_once_per_attempt_and_expire_on_settlement() {
    for (id, price, enemy_hp, shield) in [
        (320, 1, 132.0, 0.0),
        (420, 0, 123.0, 0.0),
        (321, 0, 150.0, 25.0),
        (421, 0, 150.0, 50.0),
    ] {
        let mut run = ascended();
        buy(&mut run, id);
        assert_eq!(run.coins(), 30 - price);
        run.settle_node(CompletedNode::Supply, 0);
        run.settle_node(CompletedNode::TeaBreak, 0);
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let mut scene = ScenarioFile::from_slice(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../battle/examples/duel.json"
        )))
        .unwrap()
        .battle;
        scene.max_actions = 1;
        scene.allies[0].actions[0].effects = vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 0.0,
        }];
        let first = game.start_battle(|| 7).unwrap();
        let last = game.restart_battle().unwrap();
        for start in [first, last] {
            start.apply_to(&mut scene.mechanics, &[0]);
            let result = simulate(&scene, start.seed).unwrap();
            assert_eq!(result.units[0].shield, shield);
            assert_eq!(result.units[1].hp, enemy_hp);
        }
        assert!(
            game.finish_battle(
                first.id,
                NodeResult::Win,
                100.0,
                &mut vec![],
                |_| unreachable!()
            )
            .is_err()
        );
        game.finish_battle(last.id, NodeResult::Loss, 35.0, &mut vec![], |_| 0)
            .unwrap();
        let next = game.start_battle(|| 8).unwrap();
        next.apply_to(&mut scene.mechanics, &[0]);
        let result = simulate(&scene, next.seed).unwrap();
        assert_eq!(result.units[0].shield, 0.0);
        assert_eq!(result.units[1].hp, 150.0);
    }
}

#[test]
fn reentry_rebinds_shield_and_damage_to_actual_field_slots() {
    let (mut run, _) = reward_run();
    let ally = run.catalog().character_id(1, 0);
    run.grant_reward_character(ally);
    run.swap_positions(Position::Bench(0), Position::Field(4))
        .unwrap();
    buy(&mut run, 421);
    run.settle_node(CompletedNode::TeaBreak, 0);
    buy(&mut run, 329);
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let mut mechanics = battle_core::model::Mechanics::default();
    game.start_battle(|| 7)
        .unwrap()
        .apply_to(&mut mechanics, &[0, 4]);
    assert_eq!(mechanics.opening_ally_shield_percent, [50, 0]);
    assert_eq!(mechanics.ally_damage_percent[0].dealt, 200);
    game.leave_battle().unwrap();
    game.reposition(Position::Field(0), Position::Field(4))
        .unwrap();
    game.reenter_battle(|| 8)
        .unwrap()
        .apply_to(&mut mechanics, &[4, 0]);
    use battle_core::model::{BattlePosition::Line, BattleRow};
    assert_eq!(
        mechanics.ally_positions,
        [
            Line {
                row: BattleRow::Back,
                slot: 0
            },
            Line {
                row: BattleRow::Front,
                slot: 0
            }
        ]
    );
    assert_eq!(mechanics.opening_ally_shield_percent, [0, 50]);
    assert_eq!(mechanics.ally_damage_percent[0].dealt, 100);
    assert_eq!(mechanics.ally_damage_percent[1].dealt, 200);
}
