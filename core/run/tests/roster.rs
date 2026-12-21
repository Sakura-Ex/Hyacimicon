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
    let roster = first.roster(game.run()).unwrap();
    assert_eq!(
        roster
            .members
            .iter()
            .map(|m| (m.field, m.role, m.stars))
            .collect::<Vec<_>>(),
        [(0, 140202, 1), (2, 151112, 1)]
    );
    let next = game.restart_battle().unwrap();
    assert!(first.roster(game.run()).is_err());
    assert!(next.roster(game.run()).is_ok());
}
