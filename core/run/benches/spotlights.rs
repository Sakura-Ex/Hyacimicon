use run_core::{
    NodeResult,
    route::{NodeKind, ROUTE},
    session::{ActionResult, BattleReport, Decision},
    simulation::{Operation as Op, RunSession, View},
    spotlight::SpotlightMode,
};

use std::{hint::black_box, time::Instant};
fn step(game: &mut RunSession, op: Op) -> ActionResult {
    game.submit(game.decision().0, op).unwrap()
}
fn opening(id: u32) -> RunSession {
    for seed in 0..10000 {
        let mut game = RunSession::new(seed);
        let (step, View::Environments { options, .. }) = game.decision() else {
            unreachable!()
        };
        if let Some(index) = options.iter().position(|o| o.number() == id) {
            game.submit(step, Op::Choose(index)).unwrap();
            return game;
        }
    }
    panic!()
}
fn win(game: &mut RunSession) {
    let (_, View::Playing(Decision::Battle(attempt))) = game.decision() else {
        panic!()
    };
    step(
        game,
        Op::Finish {
            attempt,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![],
        },
    );
}
fn fixture() -> RunSession {
    let mut game = opening(135);
    for node in ROUTE {
        assert_eq!(game.game().unwrap().route().current(), node);
        while matches!(
            game.decision().1,
            View::Playing(Decision::NeedInvestments { .. })
        ) {
            step(&mut game, Op::Reveal);
            step(&mut game, Op::Choose(0));
        }
        if node.kind == NodeKind::Supply {
            step(&mut game, Op::Reveal);
            step(&mut game, Op::Refresh);
            step(&mut game, Op::Choose(0));
            continue;
        }
        while game.game().unwrap().run().has_overflow_occupants() {
            let run = game.game().unwrap().run();
            let (slot, occupant) = run
                .overflow()
                .iter()
                .enumerate()
                .find_map(|(i, entry)| entry.map(|item| (i, item)))
                .unwrap();
            if let Some(unit) = occupant.unit() {
                step(&mut game, Op::Sell(unit));
            } else {
                let pos = run_core::Position::Overflow(slot);
                step(&mut game, Op::ViewBox(pos));
                step(&mut game, Op::ChooseBox(pos, 0));
            }
        }
        if game.game().unwrap().can_skip_battle() {
            step(&mut game, Op::SkipBattle);
            continue;
        }
        if game
            .game()
            .unwrap()
            .can_offer_spotlights(SpotlightMode::Boss)
        {
            let unit = game
                .game()
                .unwrap()
                .run()
                .field()
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap();
            step(&mut game, Op::OpenSpotlight(SpotlightMode::Boss));
            step(&mut game, Op::RefreshSlot(0));
            step(&mut game, Op::ChooseSpotlight { index: 1, unit });
            if game.game().unwrap().run().owned_spotlights().count() == 2 {
                return game;
            }
        }
        if game.game().unwrap().route().tea_due() {
            step(&mut game, Op::TeaBreak);
            continue;
        }
        if node.kind == NodeKind::Encounter {
            step(&mut game, Op::Reveal);
            if matches!(
                game.decision().1,
                View::Playing(Decision::Encounters {
                    refresh_available: true,
                    ..
                })
            ) {
                step(&mut game, Op::Refresh);
            }
            step(&mut game, Op::Choose(0));
        } else {
            step(&mut game, Op::Start);
        }
        win(&mut game);
    }
    unreachable!()
}
fn measure(label: &str, count: u32, mut f: impl FnMut()) {
    let mut times = [0.; 7];
    for time in &mut times {
        let start = Instant::now();
        for _ in 0..count {
            f();
        }
        *time = start.elapsed().as_secs_f64() * 1e9 / f64::from(count);
    }
    times.sort_by(f64::total_cmp);
    println!("{label} {:.1} ns", times[3]);
}
fn main() {
    let mut g = fixture();
    let run = g.game().unwrap().run();
    println!(
        "lights {:?}",
        run.owned_spotlights()
            .map(|r| r.selected.id)
            .collect::<Vec<_>>()
    );
    measure("owned", 200000, || {
        black_box(
            black_box(run)
                .owned_spotlights()
                .map(|r| r.selected.id)
                .sum::<u32>(),
        );
    });
    measure("fork", 5000, || {
        black_box(g.fork().unwrap());
    });
    println!("legal operations {}", g.legal_actions().operations.len());
    measure("legal_actions", 200, || {
        black_box(g.legal_actions());
    });
    measure("observe", 200, || {
        black_box(g.observe());
    });
    let ActionResult::Battle(b) = step(&mut g, Op::Start) else {
        panic!()
    };
    let session = g.game().unwrap();
    measure("roster", 10000, || {
        black_box(session.battle_roster(b.id).unwrap());
    });
}
