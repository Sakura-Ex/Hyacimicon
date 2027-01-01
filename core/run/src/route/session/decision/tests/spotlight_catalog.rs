//! 4.8 全部八十二项，覆盖正式选取、阵容变化、重选与开战签发。
mod combat;
mod eighth;
mod equipment;
mod ninth;
mod refresh;
mod rewards;
mod seventh;
mod team;

use super::*;
use crate::{
    Layout, Unit, UnitId,
    board::{CharacterCatalog, CharacterSpec},
    route::session::{GearAction, LineupAction, MemberBonuses, Offer, ShopAction},
    spotlight::SpotlightRules,
    traits::TraitKind,
};

fn setup() -> (DecisionSession, [UnitId; 5]) {
    setup_with_first(3)
}

fn setup_with_first(first_stars: u8) -> (DecisionSession, [UnitId; 5]) {
    let mut catalog = CharacterCatalog::new(std::array::from_fn(|_| {
        vec![CharacterSpec { max_stars: 3 }]
    }));
    catalog
        .bind_s2_roles(&[100402, 110502, 120302, 110302, 100502])
        .unwrap();
    let a = catalog
        .define_s2_trait(100502, TraitKind::Faction, [2, 5])
        .unwrap();
    let b = catalog
        .define_s2_trait(200202, TraitKind::Style, [2])
        .unwrap();
    let c = catalog.define_trait(TraitKind::Unique, [1]);
    catalog
        .define_s2_trait(200102, TraitKind::Style, [3, 5, 7, 10])
        .unwrap();
    for n in [400102, 400202, 400302, 400402, 400502] {
        catalog
            .define_s2_trait(
                n,
                TraitKind::Spotlight,
                if matches!(n, 400402 | 400502) {
                    vec![1]
                } else {
                    vec![1, 2]
                },
            )
            .unwrap();
    }
    let chars = [1, 2, 3, 4, 5].map(|cost| catalog.character_id(cost, 0));
    for (i, ch) in chars.into_iter().enumerate() {
        catalog.set_innate_traits(ch, if i < 2 { vec![a, b, c] } else { vec![a] });
    }
    let mut run = crate::RunState::with_card_pool(
        Layout {
            offers: 1,
            field: 9,
            bench: 9,
        },
        crate::shop::CardPool::new(catalog.into()),
    );
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    run.set_coins(100);
    assert!(run.set_shop_progress(6, 0));
    let ids = std::array::from_fn(|i| {
        crate::tests::place_unit(
            &mut run,
            Position::Field(i),
            chars[i],
            [first_stars, 2, 3, 1, 1][i],
        )
    });
    run.enable_spotlights(SpotlightRules {
        reselection: true,
        ..Default::default()
    });
    let route = RouteProgress {
        index: 8,
        ..Default::default()
    };
    (
        MatchSession::new(run, route).unwrap().into_decisions(|_| 0),
        ids,
    )
}

fn choose(g: &mut DecisionSession, mode: SpotlightMode, n: u32, unit: UnitId) {
    let options = [
        SpotlightOption::s2(n).unwrap(),
        SpotlightOption::s2(if n == 100900 { 100000 } else { 100900 }).unwrap(),
    ];
    submit(g, Action::Offer(Offer::Spotlights { mode, options }));
    submit(g, Action::ChooseSpotlight { index: 0, unit });
}

fn bonus(g: &DecisionSession, u: UnitId) -> MemberBonuses {
    g.session().run().member_investment_bonuses(u).unwrap()
}

fn start(g: &mut DecisionSession) -> super::BattleStart {
    let ActionResult::Battle(b) = submit(g, Action::Start { seed: 12 }) else {
        panic!()
    };
    b
}

fn signed_roster(game: &mut DecisionSession) -> crate::route::session::BattleRoster {
    let battle = start(game);
    game.session().battle_roster(battle.id).unwrap()
}
