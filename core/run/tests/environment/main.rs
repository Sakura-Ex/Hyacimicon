use run_core::{
    Layout, Position, RunState,
    board::{BenchOccupant, CharacterCatalog, CharacterSpec},
    environment::{
        AffixError, EnvironmentAction, EnvironmentError, EnvironmentId, EnvironmentInputs,
        EnvironmentSelection, ReplayError, RequiredInput, SelectionError, UnusedRefreshes,
    },
    items::{CrystalQuality, EquipmentBoxKind, EquipmentCatalog, ReforgePool},
    route::{
        FinishNodeError, NodeResult, OpeningBonuses, OpeningError, RouteStage, StandardOpening,
        SupplyOption, session::MatchSession,
    },
    shop::PurchaseError,
};
mod affix;
mod blue;
mod boxes;
mod choice;
mod concept;
mod contract;
mod countdown;
mod decisions;
mod entry;
mod evolution;
mod gifts;
mod growth;
mod identity;
mod peppy;
mod promotions;
mod quality;
mod refresh;
mod replay;
mod reserve;
mod rotation;
mod routes;
mod season;
mod trotter;
mod two_star;
mod waste;

fn opening() -> StandardOpening {
    let catalog =
        CharacterCatalog::new([3, 2, 1, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    StandardOpening {
        layout: Layout {
            offers: 5,
            field: 13,
            bench: 9,
        },
        starting_hp: 80,
        lineup: [
            (catalog.character_id(1, 0), Position::Field(0)),
            (catalog.character_id(1, 1), Position::Field(1)),
            (catalog.character_id(2, 0), Position::Field(2)),
            (catalog.character_id(2, 1), Position::Bench(0)),
        ],
        catalog: catalog.into(),
        bonuses: OpeningBonuses::default(),
    }
}

fn action(revision: u8, option_id: u8) -> EnvironmentAction {
    EnvironmentAction {
        selection_id: 91,
        revision,
        option_id,
    }
}

fn id(portal_id: u32) -> EnvironmentId {
    EnvironmentId {
        season: 2,
        portal_id,
    }
}

fn inputs(policy: UnusedRefreshes) -> EnvironmentInputs {
    EnvironmentInputs {
        unused_refreshes: Some(policy),
        ..Default::default()
    }
}

fn start(portal: u32, input: &EnvironmentInputs) -> MatchSession {
    let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(action(0, 0), &opening(), input, |_| 0)
        .unwrap();
    MatchSession::new(run, route).unwrap()
}

fn advance(game: &mut MatchSession) {
    match game.route().stage() {
        RouteStage::InvestmentChoice => {
            game.complete_investment(|_| 0).unwrap();
        }
        RouteStage::SupplyChoice => {
            let character = game.run().catalog().character_id(1, 2);
            game.take_supply(
                &[SupplyOption {
                    character,
                    equipment: &[],
                }],
                0,
                |_| 0,
            )
            .unwrap();
        }
        RouteStage::NodeEntered => {
            let battle = game.start_battle(|| 42).unwrap();
            game.finish_battle(battle.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
                .unwrap();
        }
        stage => panic!("unexpected stage {stage:?}"),
    }
}

fn box_inputs() -> EnvironmentInputs {
    EnvironmentInputs {
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(
                vec![11, 12, 13, 14],
                vec![],
                vec![21, 22, 23, 24],
                vec![],
                [51, 52],
            ),
            Default::default(),
        )
        .into(),
        ..inputs(UnusedRefreshes::Carry)
    }
}

fn boxes(run: &RunState) -> Vec<EquipmentBoxKind> {
    run.board()
        .bench()
        .iter()
        .chain(run.board().overflow())
        .filter_map(|slot| match slot {
            Some(BenchOccupant::Box(b)) => Some(b.kind),
            _ => None,
        })
        .collect()
}
