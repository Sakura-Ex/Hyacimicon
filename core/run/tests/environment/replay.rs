use super::*;
use run_core::{
    CharacterId, Unit, UnitId,
    items::{CrystalDrop, CrystalReward, Equipment},
    route::{RouteChange, RouteNode},
};

#[derive(Debug, PartialEq, Eq)]
struct Frame {
    node: RouteNode,
    stage: RouteStage,
    coins: u32,
    shop: (u8, u32, bool, u32),
    offers: Vec<Option<CharacterId>>,
    stock: Vec<(u32, u32)>,
    field: Vec<Option<UnitId>>,
    bench: Vec<Option<BenchOccupant>>,
    overflow: Vec<Option<BenchOccupant>>,
    units: Vec<Unit>,
    equipment: Vec<Equipment>,
    crystals: Vec<CrystalQuality>,
}

fn frame(game: &MatchSession) -> Frame {
    let run = game.run();
    let pool = run.card_pool().unwrap();
    let mut stock = vec![];
    for (cost, n) in [(1, 3), (2, 2), (3, 1)] {
        for i in 0..n {
            let id = pool.character_id(cost, i);
            stock.push((pool.remaining(id), pool.drawable(id)));
        }
    }
    let units = run
        .board()
        .field()
        .iter()
        .flatten()
        .copied()
        .chain(
            run.board()
                .bench()
                .iter()
                .chain(run.board().overflow())
                .flatten()
                .filter_map(|b| b.unit()),
        )
        .map(|id| *run.unit(id))
        .collect();
    Frame {
        node: game.route().current(),
        stage: game.route().stage(),
        coins: run.economy().coins(),
        shop: (
            run.economy().level(),
            run.economy().experience(),
            run.shop().locked(),
            run.free_shop_refreshes(),
        ),
        offers: run.shop().offers().to_vec(),
        stock,
        field: run.board().field().to_vec(),
        bench: run.board().bench().to_vec(),
        overflow: run.board().overflow().to_vec(),
        units,
        equipment: run.items().equipment().to_vec(),
        crystals: run
            .crystals()
            .pending()
            .map(|(_, quality)| quality)
            .collect(),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Replay {
    frames: Vec<Frame>,
    draws: Vec<(usize, usize)>,
    events: Vec<RouteChange>,
    boxes: Vec<[u32; 4]>,
}

fn play(slot: u8, mut seed: u32) -> Replay {
    let mut trace = Replay::default();
    let mut below = |bound| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let result = seed as usize % bound;
        trace.draws.push((bound, result));
        result
    };
    let mut selection = EnvironmentSelection::new(91, 2, [150, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(action(0, slot), &opening(), &box_inputs(), &mut below)
        .unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    loop {
        trace.frames.push(frame(&game));
        let change = match game.route().stage() {
            RouteStage::Finished => break,
            RouteStage::InvestmentChoice => game.complete_investment(&mut below).unwrap(),
            RouteStage::SupplyChoice => {
                let character = game.run().catalog().character_id(1, 2);
                game.take_supply(
                    &[SupplyOption {
                        character,
                        equipment: &[11],
                    }],
                    0,
                    &mut below,
                )
                .unwrap()
            }
            RouteStage::NodeEntered => {
                let node = game.route().current().id;
                let run = game.preparation().unwrap();
                while let Some(i) = run
                    .board()
                    .bench()
                    .iter()
                    .position(|b| matches!(b, Some(BenchOccupant::Box(_))))
                {
                    let pos = Position::Bench(i);
                    trace
                        .boxes
                        .push(run.view_equipment_box(pos, &mut below).unwrap());
                    run.open_equipment_box(pos, 1).unwrap();
                }
                if matches!(node, "1-1" | "2-1" | "3-1") {
                    run.buy_shop_refresh(&mut below).unwrap();
                }
                if node == "1-2" {
                    run.set_shop_locked(true);
                }
                let next = run.crystals().pending().next();
                if let Some((id, _)) = next {
                    run.open_crystal(id).unwrap();
                }
                trace.frames.push(frame(&game));
                let first = game.start_battle(|| below(1000) as u64).unwrap();
                let last = game.restart_battle().unwrap();
                assert_eq!(first.seed, last.seed);
                let mut drops = vec![CrystalDrop {
                    quality: CrystalQuality::Blue,
                    contents: [CrystalReward::Coins(1)].into(),
                }];
                let (_, change) = game
                    .finish_battle(last.id, NodeResult::Win, 100., &mut drops, &mut below)
                    .unwrap();
                assert!(drops.is_empty());
                change
            }
            other => panic!("unexpected {other:?}"),
        };
        trace.events.push(change);
    }
    assert_eq!(game.route().entered_nodes(), 20);
    trace
}

#[test]
fn seeded_runs_reproduce_all_three_planes_and_visible_events_including_inventory_and_draw_order() {
    for (slot, box_count) in [(0, 0), (1, 2), (2, 1)] {
        let original = play(slot, 42);
        let other = play(slot, 41);
        assert_eq!(original, play(slot, 42));
        assert_ne!(original.draws, other.draws);
        assert_ne!(original.frames[0].offers, other.frames[0].offers);
        assert_eq!(original.boxes.len(), box_count);
        assert_eq!(original.events.len(), 26);
        let last = original.frames.last().unwrap();
        assert_eq!(last.stage, RouteStage::Finished);
        assert_eq!(last.shop.3, if slot == 0 { 6 } else { 0 });
        assert_eq!(last.equipment.len(), box_count + 3);
    }
}
