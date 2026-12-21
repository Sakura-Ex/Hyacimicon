use run_core::{
    CharacterCatalog, CharacterSpec, Layout,
    Position::{Bench, Field},
    RunState,
    session::MatchSession,
};
#[test]
fn roster_exports_occupied_slots_and_rejects_superseded_attempts() {
    let mut catalog =
        CharacterCatalog::new([1, 0, 0, 2, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[100402, 151112, 121502, 140202])
        .unwrap();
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
    let next = game.restart_battle().unwrap();
    assert!(game.battle_roster(first.id).is_err());
    assert!(game.battle_roster(next.id).is_ok());
    game.leave_battle().unwrap();
    assert!(game.battle_roster(next.id).is_err());
    game.reposition(Field(0), Field(1)).unwrap();
    assert!(game.battle_roster(next.id).is_err());
    let current = game.reenter_battle(|| 2).unwrap();
    assert_eq!(game.battle_roster(current.id).unwrap().members[0].field, 1);
    game.finish_battle(
        current.id,
        run_core::NodeResult::Win,
        100.,
        &mut vec![],
        |_| 0,
    )
    .unwrap();
    assert!(game.battle_roster(current.id).is_err());
}

#[test]
fn hard_cap_defers_companion_and_vacancy_restores_it_at_current_stars() {
    use run_core::{PositionError, Unit};
    let roles = [
        100402, 111202, 120402, 121002, 122202, 122402, 122502, 130702, 131502, 140502, 141202,
        141302, 121302, 141402,
    ];
    let mut catalog =
        CharacterCatalog::new([12, 0, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&roles).unwrap();
    let options = std::array::from_fn(|_| catalog.define_trait(run_core::TraitKind::Style, [1]));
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
    assert!(run.set_team_capacity(2, 9));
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
    assert_eq!(run.field().iter().flatten().count(), 13);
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
    assert_eq!(vacant.field()[6], Some(companion));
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
    let (owner, back) = run.twin_dragons().unwrap();
    assert_eq!(owner, stronger);
    assert_eq!(run.unit(back).stars, 2);
    assert_eq!(run.field().iter().flatten().count(), 13);
    assert_eq!(
        run.swap_positions(Field(0), Bench(2)),
        Err(PositionError::PopulationFull)
    );
    assert_eq!(run.twin_dragons(), Some((owner, back)));
    run.swap_positions(Field(12), Bench(3)).unwrap();
    assert_eq!(run.back().len(), 9);
    assert_eq!(run.field().len(), 13);
    assert!(run.twin_dragons().is_none());
}

#[test]
fn only_king_and_permansor_are_locked_to_the_back() {
    use run_core::{PositionError, Unit};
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
        assert_eq!(game.run().field()[5], Some(id));
        assert_eq!(game.run().field()[0], Some(other));
    }
}

#[test]
fn companion_extension_is_released_even_after_swapping_or_promoting_its_slot() {
    use run_core::{PositionError, Unit};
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
    let original = run.field().to_vec();
    for swap in [false, true].into_iter().cycle().take(16) {
        run.swap_positions(Bench(0), Field(0)).unwrap();
        assert_eq!(run.back().len(), 2);
        if swap {
            run.swap_positions(Field(4), Field(5)).unwrap();
        }
        run.swap_positions(Field(0), Bench(0)).unwrap();
        assert_eq!(run.back(), &[Some(ally)]);
        assert_eq!(run.field(), original);
        assert_eq!(run.population_limit(), 5);
        assert_eq!(
            run.swap_positions(Field(4), Field(5)),
            Err(PositionError::LockedFieldSlot)
        );
    }
    run.swap_positions(Bench(0), Field(0)).unwrap();
    assert_eq!(run.population_limit(), 5);
    assert!(run.set_team_capacity(1, 1));
    assert_eq!(run.back().len(), 2);
    assert!(run.set_team_capacity(1, 2));
    run.swap_positions(Field(4), Field(5)).unwrap();
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.back(), &[None, Some(ally)]);
    run.swap_positions(Bench(0), Field(0)).unwrap();
    run.sell_unit(source);
    assert_eq!(run.back(), &[None, Some(ally)]);
}
