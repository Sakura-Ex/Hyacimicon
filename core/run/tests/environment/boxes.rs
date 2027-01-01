use super::*;

#[test]
fn different_environments_share_the_same_deal_but_grant_only_their_own_rewards() {
    use EquipmentBoxKind::*;
    let mut start = opening();
    start.bonuses = OpeningBonuses {
        coin_blessing_unlocked: true,
        cleared_first_plane_last_run: true,
    };
    let play = |slot| {
        let mut seed = 42_u32;
        let mut draws = Vec::new();
        let mut selection = EnvironmentSelection::new(91, 2, [150, 101, 102]).unwrap();
        let (run, route) = selection
            .choose(action(0, slot), &start, &box_inputs(), |n| {
                draws.push(n);
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as usize % n
            })
            .unwrap();
        (MatchSession::new(run, route).unwrap(), draws)
    };
    let (free, reference) = play(0);
    let (mut basic, draws) = play(1);
    let (mut privilege, later_draws) = play(2);
    assert_eq!(reference, draws);
    assert_eq!(reference, later_draws);
    assert_eq!(free.run().free_shop_refreshes(), 2);
    assert!(boxes(free.run()).is_empty());
    for game in [&basic, &privilege] {
        assert_eq!(game.run().free_shop_refreshes(), 0);
        assert_eq!(game.run().shop().offers(), free.run().shop().offers());
        assert_eq!(game.run().crystals().pending().len(), 1);
        assert!(game.run().items().equipment().is_empty());
    }
    assert_eq!(boxes(basic.run()), [Basic, Basic]);
    assert!(boxes(privilege.run()).is_empty());
    let run = basic.preparation().unwrap();
    let pos = Position::Bench(1);
    assert_eq!(run.open_equipment_box(pos, 0), None);
    assert_eq!(run.view_equipment_box(pos, |_| 0), Some([11, 12, 13, 14]));
    assert_eq!(
        run.view_equipment_box(pos, |_| unreachable!()),
        Some([11, 12, 13, 14])
    );
    assert!(run.open_equipment_box(pos, 2).is_some());
    assert!(run.open_equipment_box(pos, 2).is_none());
    assert_eq!(run.items().equipment()[0].definition_id, 13);
    assert_eq!(boxes(run), [Basic]);

    for (node, crystals) in [("2-1", 2), ("3-1", 3)] {
        while privilege.route().current().id != node {
            assert!(boxes(privilege.run()).is_empty());
            advance(&mut privilege);
            advance(&mut basic);
        }
        assert_eq!(boxes(basic.run()), [Basic]);
        let run = privilege.preparation().unwrap();
        assert_eq!(
            run.crystals()
                .pending()
                .map(|(_, quality)| quality)
                .collect::<Vec<_>>(),
            vec![CrystalQuality::White; crystals]
        );
        if node == "2-1" {
            assert_eq!(boxes(run), [Privilege]);
            let pos = Position::Bench(2);
            assert_eq!(run.view_equipment_box(pos, |_| 0), Some([21, 22, 23, 24]));
            assert!(run.open_equipment_box(pos, 1).is_some());
            assert_eq!(run.items().equipment()[0].definition_id, 22);
        }
        assert!(boxes(run).is_empty());
    }
}

#[test]
fn box_pool_is_checked_before_dealing_and_full_bench_uses_overflow() {
    let mut selection = EnvironmentSelection::new(91, 2, [101, 102, 150]).unwrap();
    for (slot, kind) in [
        (0, EquipmentBoxKind::Basic),
        (1, EquipmentBoxKind::Privilege),
    ] {
        assert_eq!(
            selection
                .choose(
                    action(0, slot),
                    &opening(),
                    &Default::default(),
                    |_| unreachable!()
                )
                .unwrap_err(),
            EnvironmentError::Missing(RequiredInput::BoxOffers(kind))
        );
    }
    let mut start = opening();
    start.layout.bench = 1;
    let (run, route) = selection
        .choose(action(0, 0), &start, &box_inputs(), |_| 0)
        .unwrap();
    assert_eq!(run.board().overflow().len(), 2);
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(
        game.start_battle(|| unreachable!()),
        Err(run_core::route::StartBattleError::OverflowOccupied)
    );
    for i in 0..2 {
        let run = game.preparation().unwrap();
        let pos = Position::Overflow(i);
        assert!(run.view_equipment_box(pos, |_| 0).is_some());
        assert!(run.open_equipment_box(pos, 0).is_some());
    }
    assert!(!game.run().has_overflow_occupants());
    assert!(game.start_battle(|| 1).is_ok());
}

#[test]
fn regression_standard_costs_are_checked_before_confirming_and_can_be_retried() {
    let mut selection = EnvironmentSelection::new(91, 2, [150, 101, 102]).unwrap();
    let mut start = opening();
    start.lineup[3].0 = start.catalog.character_id(3, 0);
    let mut calls = 0;
    let result = selection.choose(action(0, 0), &start, &box_inputs(), |_| {
        calls += 1;
        0
    });
    assert_eq!(calls, 0);
    assert_eq!(
        result.unwrap_err(),
        EnvironmentError::Opening(OpeningError::InvalidCosts([1, 1, 2, 3]))
    );
    assert_eq!(selection.revision(), 0);
    start.lineup[2].0 = start.catalog.character_id(1, 2);
    start.lineup.swap(0, 3);
    assert!(
        selection
            .choose(action(0, 0), &start, &box_inputs(), |_| 0)
            .is_ok()
    );
}
