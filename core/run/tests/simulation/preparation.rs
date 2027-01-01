//! 通过整局的晶矿、换位和道具操作构造局面，并复核诊断回放。
use super::*;
use run_core::{
    Position, UnitId,
    board::FieldOccupant,
    items::{Consumable, CrystalDrop, CrystalQuality, CrystalReward as Reward, EquipmentLocation},
    route::session::{GearAction, LineupAction, ShopAction},
    simulation::observation::Reserve,
};

mod choices;
mod lineup;
mod trade;

pub(super) fn preparation(roles: &[u32], extras: &[Reward]) -> RunSession {
    let mut g = opening(135);
    let mut contents = extras.to_vec();
    for &role in roles {
        contents.push(Reward::Character(
            g.game()
                .unwrap()
                .run()
                .catalog()
                .s2_character(role)
                .unwrap(),
        ));
    }
    let ActionResult::Battle(first) = step(&mut g, Op::Start) else {
        panic!()
    };
    step(
        &mut g,
        Op::Finish {
            attempt: first.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: contents.into_boxed_slice(),
            }],
        },
    );
    let (id, _) = *g.observe().run.unwrap().inventory.crystals.last().unwrap();
    step(&mut g, Op::OpenCrystal(id));
    g
}

pub(super) fn field(g: &mut RunSession, role: u32, slot: usize) -> UnitId {
    let run = g.game().unwrap().run();
    let target = run.catalog().s2_character(role).unwrap();
    let board = g.observe().run.unwrap().board;
    let unit = board
        .cards
        .iter()
        .find(|c| c.unit.character == target)
        .unwrap()
        .id;
    let position = board
        .field
        .iter()
        .position(|&x| x == Some(FieldOccupant::Unit(unit)))
        .map(Position::Field)
        .or_else(|| {
            board
                .bench
                .iter()
                .position(|&x| x == Some(Reserve::Unit(unit)))
                .map(Position::Bench)
        })
        .unwrap();
    if position != Position::Field(slot) {
        step(
            g,
            Op::Lineup(LineupAction::Swap(Position::Field(slot), position)),
        );
    }
    unit
}

fn check_replay(g: &RunSession) {
    #[cfg(feature = "diagnostics")]
    {
        let bytes = serde_json::to_vec(g.trace().unwrap()).unwrap();
        let replay = RunSession::replay_all(serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(g.trace(), replay.trace());
        // 回放重新签发光环句柄，按操作记录中的选择顺序关联同一枚光环。
        let mut expected = g.observe().run.unwrap();
        let history = g.game().unwrap().run().spotlights().history();
        let replayed = replay.game().unwrap().run().spotlights().history();
        assert_eq!(history.len(), replayed.len());
        for entry in &mut expected.spotlights {
            let index = history
                .iter()
                .position(|row| row.handle == entry.handle)
                .unwrap();
            entry.handle = replayed[index].handle;
        }
        assert_eq!(expected, replay.observe().run.unwrap());
    }
    #[cfg(not(feature = "diagnostics"))]
    assert_eq!(g.observe(), g.fork().unwrap().observe());
}

fn rejected(g: &mut RunSession, op: Op) {
    let before = g.observe();
    assert!(!before.actions.operations.contains(&op));
    let err = g.validate_action(before.actions.step, &op).unwrap_err();
    assert_eq!(g.submit(before.actions.step, op).unwrap_err(), err);
    assert_eq!(before, g.observe());
}

fn lineup(
    g: &mut RunSession,
) -> run_core::route::session::BattleRoster<run_core::route::session::BattleUnitInput> {
    let ActionResult::Battle(start) = step(g, Op::Start) else {
        panic!()
    };
    g.game().unwrap().battle_input(start.id).unwrap().roster
}

fn only_choices(g: &mut RunSession, expected: usize) {
    let actions = g.observe().actions;
    assert_eq!(actions.parameterized, None);
    assert_eq!(actions.operations.len(), expected);
    assert!(
        actions
            .operations
            .iter()
            .all(|op| matches!(op, Op::Choose(_)))
    );
    rejected(g, Op::Start);
    rejected(g, Op::Shop(ShopAction::Refresh));
    rejected(g, Op::Wait(1));
    rejected(
        g,
        Op::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    rejected(g, Op::ReturnToSelection);
    rejected(g, Op::Choose(usize::MAX));
    verify_actions(g, &actions.operations[0]);
}

fn reposition_before_spotlight(g: &mut RunSession) {
    use run_core::simulation::observation::Menu;
    for _ in 0..90 {
        let view = g.observe();
        let open = Op::OpenSpotlight(SpotlightMode::Boss);
        if view.actions.operations.contains(&open) {
            step(g, open);
            return;
        }
        if matches!(view.menu, Menu::Battle(_)) {
            win(g);
        } else {
            step(g, super::observation::choose(&view));
        }
    }
    panic!("boss spotlight not reached");
}
