use run_core::route::session::LineupAction;
use run_core::{
    route::{
        NodeKind, NodeResult, ROUTE,
        session::{ActionResult, BattleReport, Decision},
    },
    simulation::{Operation as Op, RunSession, View},
    spotlight::SpotlightMode,
};
use std::{hint::black_box, time::Instant};

fn step(game: &mut RunSession, op: Op) -> ActionResult {
    game.submit(game.decision().0, op)
        .expect("光环基准的准备步骤应可执行")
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
        // 伙伴会把路线上的战斗替换成茶歇，按当前会话结算再进入下一节点。
        if game.game().unwrap().route().tea_due() {
            step(&mut game, Op::TeaBreak);
            continue;
        }
        if node.kind == NodeKind::Supply {
            step(&mut game, Op::Reveal);
            step(&mut game, Op::Refresh);
            step(&mut game, Op::Choose(0));
            continue;
        }
        // 领取茶歇与补给后先腾出溢出位，避免带着额外角色开战。
        while game.game().unwrap().run().has_overflow_occupants() {
            let board = game.game().unwrap().run().board();
            let id = board
                .overflow()
                .iter()
                .chain(board.bench())
                .flatten()
                .find_map(|v| v.unit())
                .expect("溢出时应有可出售的备战角色");
            step(&mut game, Op::Lineup(LineupAction::Sell(id)));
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
                .board()
                .field()
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap();
            step(&mut game, Op::OpenSpotlight(SpotlightMode::Boss));
            step(&mut game, Op::RefreshSlot(0));
            step(&mut game, Op::ChooseSpotlight { index: 1, unit });
            if game.game().unwrap().run().spotlights().owned().count() == 2 {
                return game;
            }
        }
        if node.kind == NodeKind::Encounter {
            step(&mut game, Op::Reveal);
            step(&mut game, Op::Refresh);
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
        run.spotlights()
            .owned()
            .map(|r| r.selected.id)
            .collect::<Vec<_>>()
    );
    measure("owned", 200000, || {
        black_box(
            black_box(run)
                .spotlights()
                .owned()
                .map(|r| r.selected.id)
                .sum::<u32>(),
        );
    });
    measure("fork", 5000, || {
        black_box(g.fork().unwrap());
    });
    let ActionResult::Battle(b) = step(&mut g, Op::Start) else {
        panic!()
    };
    let session = g.game().unwrap();
    measure("roster", 10000, || {
        black_box(session.battle_roster(b.id).unwrap());
    });
}
