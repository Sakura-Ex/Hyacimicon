use super::{aha_transform::ascended, *};
use crate::{
    Position,
    route::{CompletedNode, NodeResult, RouteProgress, session::MatchSession},
};

#[test]
fn opening_miracles_apply_once_per_attempt_and_expire_on_settlement() {
    for (id, price, loss, shield) in [
        (320, 1, 12, 0),
        (420, 0, 18, 0),
        (321, 0, 0, 25),
        (421, 0, 0, 50),
    ] {
        let mut run = ascended();
        buy(&mut run, id);
        assert_eq!(run.economy.coins(), 30 - price);
        run.settle_node(CompletedNode::Supply, 0);
        run.settle_node(CompletedNode::TeaBreak, 0);
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let first = game.start_battle(|| 7).unwrap();
        let last = game.restart_battle().unwrap();
        for start in [&first, &last] {
            assert_eq!(start.opening_enemy_loss, loss);
            assert_eq!(start.opening_front_shield, shield);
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
        assert_eq!(next.opening_enemy_loss, 0);
        assert_eq!(next.opening_front_shield, 0);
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
    let initial = game.run().board.field()[0];
    let first = game.start_battle(|| 7).unwrap();
    assert_eq!(first.opening_front_shield, 50);
    assert_eq!(first.front_damage.at(0).dealt, 200);
    game.leave_battle().unwrap();
    game.reposition(Position::Field(0), Position::Field(4))
        .unwrap();
    let last = game.reenter_battle(|| 8).unwrap();
    assert_eq!(game.run().board.field()[4], initial);
    assert_eq!(last.opening_front_shield, 50);
    let mut damage = Vec::new();
    last.front_damage.write_for_fields(&mut damage, [4, 0]);
    assert_eq!(damage[0].dealt, 100);
    assert_eq!(damage[1].dealt, 200);
}
