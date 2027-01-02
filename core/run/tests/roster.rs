use run_core::{
    Layout,
    Position::{Bench, Field},
    RunState,
    board::{CharacterCatalog, CharacterSpec},
    route::session::MatchSession,
};
#[test]
fn phainon_temporary_flame_preserves_feixiao_merit_settlement() {
    for field in [0, 1] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog
            .bind_s2_roles(&[100402, 111202, 122002, 140802])
            .unwrap();
        let lineup = [
            (catalog.character_id(3, 0), Field(field)),
            (catalog.character_id(5, 0), Field(1 - field)),
            (catalog.character_id(1, 0), Bench(0)),
            (catalog.character_id(1, 1), Bench(1)),
        ];
        let (run, route) = RunState::start_standard(
            Layout {
                field: 10,
                bench: 9,
                offers: 5,
            },
            catalog.into(),
            100,
            lineup,
            |_| 0,
        );
        let mut game = MatchSession::new(run, route).unwrap();
        let attempt = game.start_battle(|| 1).unwrap();
        game.finish_battle_with_merit(
            attempt.id,
            run_core::route::NodeResult::Win,
            100.,
            3,
            &mut vec![],
            |_| 0,
        )
        .unwrap();
        assert_eq!(game.run().feixiao_merit(), 3);
        assert_eq!(game.run().feixiao_field(), Some(field));
    }
}

#[test]
fn roster_exports_occupied_slots_and_rejects_superseded_attempts() {
    let mut catalog =
        CharacterCatalog::new([1, 0, 0, 2, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[100402, 151112, 121502, 140202])
        .unwrap();
    let dot = catalog
        .define_s2_trait(200202, run_core::traits::TraitKind::Style, [3, 5])
        .unwrap();
    let healing = catalog
        .define_s2_trait(201002, run_core::traits::TraitKind::Style, [2, 4, 6])
        .unwrap();
    let breaking = catalog
        .define_s2_trait(200502, run_core::traits::TraitKind::Style, [2, 4, 6, 8])
        .unwrap();
    for cost in [4, 5] {
        catalog.set_innate_traits(catalog.character_id(cost, 0), [dot, healing, breaking]);
    }
    catalog.set_innate_traits(catalog.character_id(1, 0), [dot]);
    let lineup = [(4, Field(2)), (5, Field(0)), (1, Bench(0)), (4, Bench(1))]
        .map(|(cost, p)| (catalog.character_id(cost, usize::from(p == Bench(1))), p));
    let (run, route) = RunState::start_standard(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
        100,
        lineup,
        |_| 0,
    );
    let mut game = MatchSession::new(run, route).unwrap();
    let mut team = game.clone();
    team.reposition(Bench(0), Field(3)).unwrap();
    let attempt = team.start_battle(|| 1).unwrap();
    let roster = team.battle_roster(attempt.id).unwrap();
    for (member, stats) in roster.members_with_bonuses() {
        assert_eq!(stats.damage_reduction.percent(), 29.6);
        assert_eq!(stats.dot_damage, 20);
        assert_eq!(stats.healing, if member.field == 3 { 0 } else { 20 });
    }

    let first = game.start_battle(|| 1).unwrap();
    let roster = game.battle_roster(first.id).unwrap();
    assert_eq!(
        roster
            .members
            .iter()
            .map(|m| (m.field, m.role, m.stars))
            .collect::<Vec<_>>(),
        [(0, 140202, 1), (2, 151112, 1)]
    );
    for (_, stats) in roster.members_with_bonuses() {
        assert_eq!(
            (
                stats.healing,
                stats.dot_damage,
                stats.break_damage,
                stats.speed
            ),
            (20, 0, 20, 10)
        );
        assert_eq!(stats.damage_reduction.percent(), 12.);
    }
    let next = game.restart_battle().unwrap();
    assert!(game.battle_roster(first.id).is_err());
    assert!(game.battle_roster(next.id).is_ok());
    game.leave_battle().unwrap();
    assert!(game.battle_roster(next.id).is_err());
    game.reposition(Field(0), Field(1)).unwrap();
    assert!(game.battle_roster(next.id).is_err());
    let current = game.reenter_battle(|| 2).unwrap();
    let roster = game.battle_roster(current.id).unwrap();
    assert_eq!(roster.members[0].field, 1);
    game.finish_battle(
        current.id,
        run_core::route::NodeResult::Win,
        100.,
        &mut vec![],
        |_| 0,
    )
    .unwrap();
    assert!(game.battle_roster(current.id).is_err());
}

#[test]
fn hard_cap_defers_companion_and_vacancy_restores_it_at_current_stars() {
    use run_core::{Unit, board::PositionError};
    let roles = [
        100402, 111202, 120402, 121002, 122202, 122402, 122502, 130702, 131502, 140502, 141202,
        141302, 121302, 141402,
    ];
    let mut catalog =
        CharacterCatalog::new([12, 0, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&roles).unwrap();
    let options =
        std::array::from_fn(|_| catalog.define_trait(run_core::traits::TraitKind::Style, [1]));
    let moon = catalog.character_id(5, 0);
    let mut run = RunState::empty(
        Layout {
            field: 13,
            bench: 4,
            offers: 5,
        },
        catalog.into(),
    );
    assert!(run.set_shop_progress(11, 0));
    assert!(run.set_extra_population(2));
    for i in 0..12 {
        let id = run.insert_unit(Unit {
            character: run.catalog().character_id(1, i),
            stars: 1,
        });
        run.set_position(Field(i), Some(id)).unwrap();
    }
    let id = run.insert_unit(Unit {
        character: moon,
        stars: 1,
    });
    run.set_position(Bench(0), Some(id)).unwrap();
    run.swap_positions(Bench(0), Field(12)).unwrap();
    assert_eq!(run.board().field().iter().flatten().count(), 13);
    assert!(run.twin_dragons().is_none());
    assert!(run.imbibitor_paths().is_err());
    let mut game = MatchSession::new(run.clone(), Default::default()).unwrap();
    assert_eq!(
        game.start_battle(|| panic!("no choice")),
        Err(run_core::route::StartBattleError::MissingImbibitorChoice)
    );
    let mut prepared = run.clone();
    assert!(prepared.enable_imbibitor(moon, options));
    assert!(prepared.choose_imbibitor_trait(options[0]));
    prepared.swap_positions(Field(0), Field(12)).unwrap();
    let mut pending = prepared.clone();
    pending.swap_positions(Field(1), Bench(2)).unwrap();
    let mut paused = MatchSession::new(pending, Default::default()).unwrap();
    paused.start_battle(|| 42).unwrap();
    paused.leave_battle().unwrap();
    paused.reposition(Field(4), Field(1)).unwrap();
    let again = paused.reenter_battle(|| 43).unwrap();
    assert!(
        paused
            .battle_roster(again.id)
            .unwrap()
            .twin_dragons
            .is_none()
    );
    paused
        .finish_battle(
            again.id,
            run_core::route::NodeResult::Win,
            100.0,
            &mut vec![],
            |_| 0,
        )
        .unwrap();
    assert!(paused.run().twin_dragons().is_some());
    let mut full = MatchSession::new(prepared, Default::default()).unwrap();
    let start = full.start_battle(|| 42).unwrap();
    let roster = full.battle_roster(start.id).unwrap();
    assert_eq!(roster.members.len(), 13);
    assert_eq!(roster.members[0].unit, id);
    assert_eq!(
        roster.imbibitor_paths,
        [currency_wars_rules::ImbibitorLunaePath::Summon]
    );
    assert!(roster.twin_dragons.is_none());
    let mut vacant = run.clone();
    vacant.set_position(Field(6), None).unwrap();
    let (_, companion) = vacant.twin_dragons().unwrap();
    assert_eq!(vacant.board().field()[6], Some(companion));
    let stronger = run.insert_unit(Unit {
        character: moon,
        stars: 2,
    });
    run.set_position(Bench(1), Some(stronger)).unwrap();
    run.swap_positions(Bench(1), Field(12)).unwrap();
    assert!(run.twin_dragons().is_none());
    let mut removed = run.clone();
    removed.swap_positions(Field(12), Bench(2)).unwrap();
    assert!(removed.twin_dragons().is_none());
    run.swap_positions(Field(0), Bench(2)).unwrap();
    assert!(run.twin_dragons().is_none());
    assert_eq!(run.board().back().len(), 9);
    run.swap_positions(Field(4), Field(0)).unwrap();
    let (owner, back) = run.twin_dragons().unwrap();
    assert_eq!(owner, stronger);
    assert_eq!(run.unit(back).stars, 2);
    assert_eq!(run.board().field().iter().flatten().count(), 13);
    assert_eq!(
        run.swap_positions(Field(4), Bench(2)),
        Err(PositionError::MovementLocked)
    );
    assert_eq!(run.twin_dragons(), Some((owner, back)));
    run.swap_positions(Field(12), Bench(3)).unwrap();
    assert_eq!(run.board().back().len(), 9);
    assert_eq!(run.board().field().len(), 13);
    assert!(run.twin_dragons().is_none());
}

#[test]
fn only_king_and_permansor_are_locked_to_the_back() {
    use run_core::{Unit, board::PositionError};
    for role in [604202, 141402] {
        let mut catalog =
            CharacterCatalog::new([1, 0, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog.bind_s2_roles(&[100402, role]).unwrap();
        let mut run = RunState::empty(
            Layout {
                field: 10,
                bench: 4,
                offers: 5,
            },
            catalog.into(),
        );
        run.set_shop_progress(3, 0);
        let id = run.insert_unit(Unit {
            character: run.catalog().character_id(5, 0),
            stars: 1,
        });
        let other = run.insert_unit(Unit {
            character: run.catalog().character_id(1, 0),
            stars: 1,
        });
        assert_eq!(
            run.set_position(Field(0), Some(id)),
            Err(PositionError::MovementLocked)
        );
        run.set_position(Field(0), Some(other)).unwrap();
        run.set_position(Bench(0), Some(id)).unwrap();
        assert_eq!(
            run.swap_positions(Bench(0), Field(1)),
            Err(PositionError::MovementLocked)
        );
        run.swap_positions(Bench(0), Field(4)).unwrap();
        let mut game = MatchSession::new(run, Default::default()).unwrap();
        game.start_battle(|| 1).unwrap();
        game.leave_battle().unwrap();
        for (a, b) in [(4, 0), (0, 4), (4, 1)] {
            assert_eq!(
                game.reposition(Field(a), Field(b)),
                Err(PositionError::MovementLocked)
            );
        }
        game.reposition(Field(4), Field(5)).unwrap();
        assert_eq!(game.run().board().field()[5], Some(id));
        assert_eq!(game.run().board().field()[0], Some(other));
    }
}

#[test]
fn companion_bonus_tracks_the_pair_across_swaps_and_other_bonuses() {
    use run_core::{Unit, board::PositionError};
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 0, 3].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[121302, 141402, 150402]).unwrap();
    let moon = catalog.character_id(5, 0);
    let other = catalog.character_id(5, 2);
    let mut run = RunState::empty(
        Layout {
            field: 5,
            bench: 2,
            offers: 5,
        },
        catalog.into(),
    );
    assert!(run.set_shop_progress(8, 0));
    let source = run.insert_unit(Unit {
        character: moon,
        stars: 1,
    });
    let ally = run.insert_unit(Unit {
        character: other,
        stars: 1,
    });
    run.set_position(Field(4), Some(ally)).unwrap();
    run.set_position(Bench(0), Some(source)).unwrap();
    let original = run.board().field().to_vec();
    for swap in [false, true].into_iter().cycle().take(16) {
        run.swap_positions(Bench(0), Field(0)).unwrap();
        assert_eq!(run.board().back().len(), 2);
        if swap {
            run.swap_positions(Field(4), Field(5)).unwrap();
        }
        run.swap_positions(Field(0), Bench(0)).unwrap();
        assert_eq!(run.board().back(), &[Some(ally)]);
        assert_eq!(run.board().field(), original);
        assert_eq!(run.population_limit(), 5);
        assert_eq!(
            run.swap_positions(Field(4), Field(5)),
            Err(PositionError::LockedFieldSlot)
        );
    }
    run.swap_positions(Bench(0), Field(0)).unwrap();
    assert_eq!(run.population_limit(), 6);
    assert!(run.set_extra_population(1));
    assert_eq!(run.board().back().len(), 3);
    run.swap_positions(Field(4), Field(5)).unwrap();
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.board().back(), &[None, Some(ally)]);
    run.swap_positions(Bench(0), Field(0)).unwrap();
    run.sell_unit(source);
    assert_eq!(run.board().back(), &[None, Some(ally)]);
}

#[test]
fn level_eleven_and_companion_each_open_one_slot_even_with_empty_back_row() {
    use run_core::Unit;
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[121302, 141402]).unwrap();
    let moon = catalog.character_id(5, 0);
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 2,
            offers: 5,
        },
        catalog.into(),
    );
    let source = run.insert_unit(Unit {
        character: moon,
        stars: 1,
    });
    assert!(run.set_shop_progress(8, 0));
    assert_eq!((run.board().back().len(), run.population_limit()), (6, 8));
    run.set_position(Field(0), Some(source)).unwrap();
    let pair = run.twin_dragons().unwrap();
    assert_eq!(run.board().back()[0], Some(pair.1));
    assert_eq!((run.board().back().len(), run.population_limit()), (7, 9));
    assert!(run.set_shop_progress(10, 0));
    assert_eq!((run.board().back().len(), run.population_limit()), (7, 11));
    for _ in 0..2 {
        assert!(run.set_shop_progress(11, 0));
        assert_eq!((run.board().back().len(), run.population_limit()), (8, 12));
    }
    run.swap_positions(Field(4), Field(11)).unwrap();
    assert!(run.set_shop_progress(10, 0));
    assert_eq!(run.board().back().len(), 7);
    assert_eq!(run.board().back()[6], Some(pair.1));
    assert_eq!(run.twin_dragons(), Some(pair));
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!((run.board().back().len(), run.population_limit()), (6, 10));
    assert!(run.set_shop_progress(11, 0));
    assert_eq!((run.board().back().len(), run.population_limit()), (7, 11));
}

#[test]
fn shrinking_a_full_back_row_keeps_members_in_order_until_space_opens() {
    let catalog =
        CharacterCatalog::new([7, 0, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 2,
            offers: 5,
        },
        catalog.into(),
    );
    assert!(run.set_shop_progress(11, 17));
    for i in 0..7 {
        let id = run.insert_unit(run_core::Unit {
            character: run.catalog().character_id(1, i),
            stars: 1,
        });
        run.set_position(Field(4 + i), Some(id)).unwrap();
    }
    let before = run.board().field().to_vec();
    assert!(run.set_shop_progress(10, 0));
    assert_eq!((run.economy().level(), run.economy().experience()), (10, 0));
    assert_eq!(run.board().field(), before);
    assert!(run.has_overflow_occupants());
    let mut game = MatchSession::new(run, run_core::route::RouteProgress::default()).unwrap();
    assert_eq!(
        game.start_battle(|| panic!()),
        Err(run_core::route::StartBattleError::OverflowOccupied)
    );
    game.reposition(Field(5), Field(0)).unwrap();
    assert_eq!(game.run().board().front()[0], before[5]);
    assert_eq!(game.run().board().back()[0], before[4]);
    assert_eq!(&game.run().board().back()[1..], &before[6..]);
    assert!(!game.run().has_overflow_occupants());
    game.start_battle(|| 7).unwrap();
}

#[test]
fn silver_wolf_console_follows_unlocks_and_removes_bonus_when_benched() {
    use run_core::{Unit, traits::TraitKind};
    let mut catalog =
        CharacterCatalog::new([0, 0, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[150602]).unwrap();
    let elation = catalog
        .define_s2_trait(200702, TraitKind::Style, [2])
        .unwrap();
    let character = catalog.character_id(3, 0);
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
    );
    let wolf = run.insert_unit(Unit {
        character,
        stars: 3,
    });
    run.set_position(Bench(0), Some(wolf)).unwrap();
    assert!(run.choose_silver_wolf_console(353301).is_err());
    run.swap_positions(Bench(0), Field(1)).unwrap();
    assert!(run.choose_silver_wolf_console(353401).is_err());
    run.choose_silver_wolf_console(353301).unwrap();
    assert!(run.choose_silver_wolf_console(353301).is_err());
    run.choose_silver_wolf_console(353404).unwrap();
    run.add_extra_trait(character, elation);
    assert_eq!(run.traits().status(elation).members, 1);
    run.choose_silver_wolf_console(353506).unwrap();
    assert_eq!(run.traits().status(elation).active_threshold, 2);
    assert!(run.choose_silver_wolf_console(353601).is_err());
    run.swap_positions(Field(1), Bench(0)).unwrap();
    assert_eq!(run.traits().status(elation).members, 0);
    run.swap_positions(Field(2), Bench(0)).unwrap();
    assert_eq!(run.traits().silver_wolf_console(), [353301, 353404, 353506]);
    assert_eq!(run.traits().status(elation).members, 2);
}
