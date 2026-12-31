//! 从观察中的实体反推备战指令，独立比较枚举、预检和分叉后的实际提交。
use super::*;
use run_core::{
    Consumable, CrystalReward as Reward, EquipmentBoxKind, Position, ReforgeTarget,
    simulation::{
        LegalActions,
        observation::{Menu, Reserve},
    },
};

fn check(g: &RunSession, actions: &LegalActions, op: Op) {
    let mut branch = g.fork().unwrap();
    let expected = g.validate_action(actions.step, &op);
    let actual = branch.submit(actions.step, op.clone()).map(|_| ());
    assert_eq!(expected, actual, "different validation for {op:?}");
    assert_eq!(
        actions.operations.contains(&op),
        actual.is_ok(),
        "missing or unusable {op:?}"
    );
    if actual.is_err() {
        assert_eq!(branch.decision().0, actions.step);
        #[cfg(feature = "diagnostics")]
        assert_eq!(branch.trace(), g.trace());
    }
}

fn check_entities(g: &RunSession) {
    let obs = g.observe();
    let run = obs.run.as_ref().unwrap();
    let board = &run.board;
    let test = |op| check(g, &obs.actions, op);
    for i in 0..=run.shop.offers.len() {
        test(Op::Buy(i));
    }
    for op in [
        Op::BuyAha,
        Op::BuyXp,
        Op::RefreshShop,
        Op::LockShop(!run.shop.locked),
        Op::OpenTrailblaze,
        Op::CloseTrailblaze,
        Op::Start,
        Op::Reveal,
        Op::SkipBattle,
        Op::ReturnToSelection,
        Op::Refresh,
        Op::OpenSpotlight(SpotlightMode::Boss),
    ] {
        test(op)
    }
    let mut positions = Vec::new();
    for (i, slot) in board.field.iter().enumerate() {
        positions.push((Position::Field(i), slot.is_some()));
    }
    for (slots, pos) in [
        (&board.bench, Position::Bench as fn(usize) -> Position),
        (&board.overflow, Position::Overflow),
    ] {
        for (i, slot) in slots.iter().enumerate() {
            positions.push((pos(i), slot.is_some()));
            if let Some(Reserve::Box { .. }) = slot {
                test(Op::ViewBox(pos(i)));
                for choice in 0..=4 {
                    test(Op::ChooseBox(pos(i), choice));
                }
            }
        }
    }
    for (i, &(a, x)) in positions.iter().enumerate() {
        for &(b, y) in &positions[i + 1..] {
            if x || y {
                test(Op::Swap(a, b));
            }
        }
    }
    let gear = run.inventory.equipment.iter().map(|p| p.item.instance_id);
    for id in gear.clone() {
        test(Op::SellEquipment(id));
        test(Op::UseFurnace(ReforgeTarget::BagEquipment(id)));
        for item in &run.inventory.consumables {
            test(Op::UsePrivilege {
                card: item.id,
                instance: id,
            });
        }
        for other in gear.clone() {
            test(Op::CombineInBag(id, other));
        }
    }
    for card in &board.cards {
        let unit = card.id;
        test(Op::Sell(unit));
        test(Op::UseLuckyToken(unit));
        test(Op::UseWrench(unit));
        test(Op::UseFurnace(ReforgeTarget::Character(unit)));
        for instance in gear.clone() {
            test(Op::Equip { instance, unit });
        }
        for (kind, _) in run.inventory.projectors {
            test(Op::UseProjector { kind, target: unit });
        }
        for other in &board.cards {
            test(Op::SacrificeToPhainon {
                owner: unit,
                source: other.id,
            });
            test(Op::ChooseMentor {
                student: unit,
                mentor: other.id,
            });
        }
    }
    for (item, _) in &run.inventory.crystals {
        test(Op::OpenCrystal(*item));
    }
    assert_eq!(obs, g.observe());
}

#[test]
fn bag_board_shop_and_item_candidates_match_actual_transactions() {
    let mut g = super::preparation::preparation(
        &[140802],
        &[
            Reward::Coins(43),
            Reward::Equipment(350201),
            Reward::Equipment(350202),
            Reward::Equipment(47030101),
            Reward::Box(EquipmentBoxKind::Hiring(3)),
            Reward::Item(Consumable::PrivilegeCard),
            Reward::Item(Consumable::PrecisionWrench),
            Reward::Item(Consumable::PerfectProjector),
            Reward::Item(Consumable::LuckyToken),
            Reward::Item(Consumable::Furnace),
        ],
    );
    let owner = super::preparation::field(&mut g, 140802, 0);
    check_entities(&g);
    let inventory = g.observe().run.unwrap().inventory;
    let instance = inventory
        .equipment
        .iter()
        .find(|p| p.item.definition_id == 47030101)
        .unwrap()
        .item
        .instance_id;
    step(
        &mut g,
        Op::Equip {
            instance,
            unit: owner,
        },
    );
    let pos = g
        .observe()
        .actions
        .operations
        .iter()
        .find_map(|op| {
            if let Op::ViewBox(pos) = op {
                Some(*pos)
            } else {
                None
            }
        })
        .unwrap();
    let ActionResult::Hiring(options) = step(&mut g, Op::ViewBox(pos)) else {
        panic!()
    };
    let run = g.observe().run.unwrap();
    let Position::Bench(i) = pos else { panic!() };
    assert_eq!(
        run.board.bench[i],
        Some(Reserve::Box {
            kind: EquipmentBoxKind::Hiring(3),
            contents: Some(run_core::simulation::observation::BoxContents::Hiring(
                options
            ))
        })
    );
    check_entities(&g);
    step(&mut g, Op::UseLuckyToken(owner));
    assert!(matches!(g.observe().menu,Menu::LuckyToken {unit,..} if unit==owner));
    check_entities(&g);
    let actions = g.observe().actions;
    for index in 0..=4 {
        check(&g, &actions, Op::Choose(index));
    }
}

#[test]
fn invalid_swaps_keep_the_step_and_respect_paused_movement() {
    use run_core::{PositionError, session::ActionError};

    let mut game = super::opening(135);
    for paused in [false, true] {
        if paused {
            step(&mut game, Op::Start);
            step(&mut game, Op::Pause);
        }
        let actions = game.legal_actions();
        for (other, error) in [
            (Position::Field(usize::MAX), PositionError::LockedFieldSlot),
            (Position::Bench(usize::MAX), PositionError::InvalidSlot),
            (Position::Overflow(usize::MAX), PositionError::InvalidSlot),
        ] {
            let op = Op::Swap(Position::Field(0), other);
            let expected = if paused && !matches!(other, Position::Field(_)) {
                PositionError::MovementLocked
            } else {
                error
            };
            assert_eq!(
                game.validate_action(actions.step, &op),
                Err(Error::Action(ActionError::Position(expected)))
            );
            check(&game, &actions, op);
        }
    }
}

#[test]
fn opening_menu_and_pause_reject_actions_outside_their_scope() {
    let mut g = RunSession::new(42);
    for _ in 0..2 {
        let actions = g.observe().actions;
        for op in [
            Op::Choose(0),
            Op::Choose(2),
            Op::Choose(3),
            Op::Refresh,
            Op::Reveal,
            Op::Start,
            Op::Buy(0),
        ] {
            check(&g, &actions, op)
        }
        if actions.operations.contains(&Op::Refresh) {
            step(&mut g, Op::Refresh);
        }
    }
    let mut g = super::opening(135);
    step(&mut g, Op::Start);
    check_entities(&g);
    step(&mut g, Op::Pause);
    check_entities(&g);
    check(&g, &g.observe().actions, Op::Reenter);
}

#[test]
fn train_shop_open_and_close_require_an_actual_change() {
    let mut g = super::preparation::preparation(&[100402, 122402], &[Reward::Coins(50)]);
    while g.observe().run.unwrap().board.population_limit < 2 {
        step(&mut g, Op::BuyXp);
    }
    super::preparation::field(&mut g, 100402, 0);
    super::preparation::field(&mut g, 122402, 1);
    let train = |g: &RunSession| g.observe().run.unwrap().shop.train.unwrap();
    assert!(!train(&g).open);
    assert!(train(&g).offers.is_empty());
    let mut first = None;
    for _ in 0..2 {
        let before = g.observe().actions;
        check(&g, &before, Op::CloseTrailblaze);
        assert!(g.submit(before.step, Op::CloseTrailblaze).is_err());
        g.submit(before.step, Op::OpenTrailblaze).unwrap();
        let state = train(&g);
        assert!(state.open);
        assert!(!state.offers.is_empty());
        let active = g.observe().actions;
        for &(index, _) in &state.offers {
            check(&g, &active, Op::BuyTrailblaze(index));
        }
        if let Some(ref prior) = first {
            assert_eq!(prior, &state);
        }
        check(&g, &active, Op::OpenTrailblaze);
        assert!(g.submit(active.step, Op::OpenTrailblaze).is_err());
        g.submit(active.step, Op::CloseTrailblaze).unwrap();
        assert!(train(&g).offers.is_empty());
        for &(index, _) in &state.offers {
            check(&g, &g.observe().actions, Op::BuyTrailblaze(index));
        }
        first = Some(state);
    }
}
