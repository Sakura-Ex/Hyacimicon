use run_core::{
    route::{
        NodeKind, NodeResult, ROUTE,
        session::{ActionResult, BattleReport, Decision, GearAction, LineupAction, ShopAction},
    },
    simulation::{Error, Operation as Op, RunAccount, RunSession, View},
    spotlight::SpotlightMode,
};
mod affixes;
mod audit;
mod campaign;
mod divisions;
mod forks;
mod fury;
mod handoff;
mod legal;
mod observation;
mod opening;
mod player;
mod preparation;
#[cfg(feature = "diagnostics")]
mod replay;

fn step(game: &mut RunSession, op: Op) -> ActionResult {
    game.validate_action(game.decision().0, &op).unwrap();
    game.submit(game.decision().0, op).unwrap()
}

// 每个候选都交给真实提交入口，原局面继续沿脚本推进。
fn verify_actions(g: &RunSession, expected: &Op) {
    use run_core::simulation::ParameterizedAction as Param;
    let view = g.observe();
    assert_eq!(view.enemies, g.enemy_preview());
    let menu = view.actions;
    assert_eq!(menu.step, g.decision().0);
    assert_eq!(g.legal_actions(), menu);
    match expected {
        Op::Finish { attempt, .. } => assert_eq!(menu.parameterized, Some(Param::Finish(*attempt))),
        Op::Wait(_) => assert_eq!(menu.parameterized, Some(Param::Wait)),
        Op::SetDifficulty(_) => assert_eq!(menu.parameterized, Some(Param::SetDifficulty)),
        _ => assert!(
            menu.operations.contains(expected),
            "{expected:?} is missing from {menu:?}"
        ),
    }
    for (i, op) in menu.operations.iter().enumerate() {
        assert!(!menu.operations[..i].contains(op), "duplicate {op:?}");
        assert_eq!(g.validate_action(menu.step, op), Ok(()));
        let mut copy = g.fork().unwrap();
        if let Err(error) = copy.submit(menu.step, op.clone()) {
            panic!(
                "query offered {op:?} at {:?}, rejected by submit: {error:?}",
                g.decision().1
            );
        }
    }
    assert_eq!(g.decision().0, menu.step);
}

fn opening(id: u32) -> RunSession {
    account_opening(id, RunAccount::STANDARD)
}

fn account_opening(id: u32, account: RunAccount) -> RunSession {
    for seed in 0..10000 {
        #[cfg(feature = "diagnostics")]
        let mut game = RunSession::with_account_trace(seed, account, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut game = RunSession::with_account(seed, account);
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
            report: BattleReport {
                stats: Some(Default::default()),
                ..Default::default()
            },
            drops: vec![],
        },
    );
}

fn clear_overflow(game: &mut RunSession) {
    while game.game().unwrap().run().has_overflow_occupants() {
        let run = game.game().unwrap().run();
        if let Some(i) = run
            .board()
            .overflow()
            .iter()
            .position(|v| matches!(v, Some(run_core::board::BenchOccupant::Box(_))))
        {
            let pos = run_core::Position::Overflow(i);
            step(game, Op::Gear(GearAction::ViewBox(pos)));
            step(game, Op::Gear(GearAction::ChooseBox(pos, 0)));
        } else {
            let unit = run
                .board()
                .overflow()
                .iter()
                .chain(run.board().bench())
                .flatten()
                .find_map(|v| v.unit())
                .unwrap();
            step(game, Op::Lineup(LineupAction::Sell(unit)));
        }
    }
}
