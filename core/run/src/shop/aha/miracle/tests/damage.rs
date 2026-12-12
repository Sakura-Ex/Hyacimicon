use super::{aha_transform::ascended, *};
use crate::route::ROUTE;
use crate::{
    CompletedNode, NodeResult, Position,
    route::{RouteProgress, session::MatchSession},
};

#[test]
fn damage_miracles_pay_once_for_an_actual_perfect_win() {
    for (id, price, gold, first, rest, taken) in [
        (328, 0, 2, 150, 150, 150),
        (428, 0, 3, 150, 150, 150),
        (329, 3, 6, 200, 50, 100),
        (429, 3, 8, 200, 50, 100),
    ] {
        let mut run = ascended();
        buy(&mut run, id);
        assert_eq!(run.coins(), 30 - price);
        for node in [CompletedNode::Supply, CompletedNode::TeaBreak] {
            assert_eq!(run.settle_node(node, 0).gold.miracle_gold, 0);
        }
        let pending = run.front_damage();
        for (i, dealt) in [first, rest, rest, rest].into_iter().enumerate() {
            assert_eq!(
                pending.at(i),
                battle_core::model::DamagePercent { dealt, taken }
            );
        }
        assert_eq!(pending.at(4), Default::default());
        assert_eq!(run.pending_champagne_gold(), 0);
        assert_eq!(
            run.preview_node(CompletedNode::Battle(NodeResult::Win), 20)
                .gold
                .miracle_gold,
            gold
        );
        for (result, progress, expected) in [
            (NodeResult::Win, 100.0, gold),
            (NodeResult::Win, 99.99, 0),
            (NodeResult::Loss, 100.0, 0),
        ] {
            let mut game = MatchSession::new(run.clone(), RouteProgress::default()).unwrap();
            let before = game.run().coins();
            let first = game.start_battle(|| 7).unwrap();
            let last = game.restart_battle().unwrap();
            assert_eq!(last.front_damage, pending);
            assert!(
                game.finish_battle(first.id, result, progress, &mut vec![], |_| unreachable!())
                    .is_err()
            );
            assert_eq!(game.run().front_damage(), pending);
            let (paid, _) = game
                .finish_battle(last.id, result, progress, &mut vec![], |_| 0)
                .unwrap();
            assert_eq!(paid.gold.miracle_gold, expected);
            assert_eq!(paid.gold.interest, (before / 10).min(5));
            assert_eq!(game.run().coins(), before + paid.gold.total());
            assert_eq!(
                game.start_battle(|| 9).unwrap().front_damage,
                Default::default()
            );
            assert_eq!(
                game.run()
                    .preview_node(CompletedNode::Reward(ROUTE[1]), 0)
                    .gold
                    .miracle_gold,
                0
            );
        }
    }
}

#[test]
fn bounty_follows_the_first_slot_on_reentry_and_can_stack_after_tea() {
    let mut run = ascended();
    buy(&mut run, 328);
    run.settle_node(CompletedNode::TeaBreak, 0);
    buy(&mut run, 429);
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let mut mechanics = battle_core::model::Mechanics::default();
    let first = game.start_battle(|| 1).unwrap();
    first.front_damage.apply_to(&mut mechanics, [0]);
    assert_eq!(mechanics.ally_damage_percent[0].dealt, 300);
    game.leave_battle().unwrap();
    game.reposition(Position::Field(0), Position::Field(1))
        .unwrap();
    let last = game.reenter_battle(|| 2).unwrap();
    let occupied = game
        .run()
        .field()
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| slot.map(|_| i));
    last.front_damage.apply_to(&mut mechanics, occupied);
    assert_eq!(
        mechanics.ally_damage_percent,
        [battle_core::model::DamagePercent {
            dealt: 75,
            taken: 150
        }]
    );
    let (paid, _) = game
        .finish_battle(last.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(paid.gold.miracle_gold, 10);
    game.start_battle(|| 3)
        .unwrap()
        .front_damage
        .apply_to(&mut mechanics, [1]);
    assert!(mechanics.ally_damage_percent.is_empty());
}
