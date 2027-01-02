mod draws;
mod selection;

use super::*;
use crate::{
    Unit,
    effect::EffectSource,
    route::{
        NodeKind,
        session::{LineupAction, MemberBonuses, Offer, Reroll, ShopAction},
    },
    spotlight::SpotlightRules,
};

fn option(id: u32, speed: u16, difficulty: u8) -> SpotlightOption {
    SpotlightOption {
        id,
        difficulty,
        bonuses: MemberBonuses {
            speed,
            ..Default::default()
        },
    }
}

fn before_boss(extended_discount: bool, great_victory: bool) -> (DecisionSession, UnitId, UnitId) {
    let mut run = state();
    place_front(&mut run);
    let original = run.board.field()[0].unwrap();
    let other = run.insert_unit(Unit {
        character: run.catalog().character_id(1, 0),
        stars: 1,
    });
    run.set_position(Position::Bench(0), Some(other)).unwrap();
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    run.set_coins(10);
    assert!(run.enable_spotlights(SpotlightRules {
        extended_discount,
        reselection: true,
        great_victory,
    }));
    let route = RouteProgress {
        index: 8,
        ..Default::default()
    };
    let mut game = MatchSession::new(run, route).unwrap().into_decisions(|_| 0);
    let id = game.decision().0;
    assert_eq!(
        game.step(id, Action::Start { seed: 11 }, |_| panic!())
            .unwrap_err(),
        ActionError::Start(StartBattleError::MissingSpotlight)
    );
    (game, original, other)
}

fn boss() -> (DecisionSession, UnitId, UnitId) {
    let (mut game, original, other) = before_boss(false, true);
    submit(
        &mut game,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options: [option(1, 5, 2), option(2, 7, 4)],
        }),
    );
    (game, original, other)
}

fn rejected(game: &mut DecisionSession, action: Action<'_>, error: ActionError) {
    let id = game.decision().0;
    assert_eq!(game.step(id, action, |_| panic!()).unwrap_err(), error);
    assert_eq!(game.decision().0, id);
}

// 按固定图鉴的抽样顺序构造测试输入，直接走模拟器使用的抽取路径。
fn light_roll(wanted: u32, excluded: &[u32]) -> usize {
    crate::spotlight::lights()
        .filter(|(o, _)| !excluded.contains(&o.id))
        .position(|(o, _)| o.id == wanted)
        .unwrap()
}
