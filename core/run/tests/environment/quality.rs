use super::*;
use run_core::{
    environment::{InvestmentChoiceError::*, InvestmentQuality::*, InvestmentRequirements},
    route::{RouteChange, WrongRouteStage},
};

#[test]
fn only_designated_investment_rounds_require_the_three_visible_qualities() {
    for (portal, expected) in [
        (110, [Some([Prismatic; 3]); 3]),
        (111, [Some([Gold; 3]); 3]),
        (112, [Some([Silver; 3]); 3]),
        (123, [Some([Prismatic; 3]), None, None]),
        (124, [None, None, Some([Prismatic; 3])]),
        (135, [Some([Silver, Gold, Prismatic]); 3]),
        (138, [None; 3]),
    ] {
        let mut game = start(portal, &Default::default());
        for (choice, node) in ["1-3", "2-2", "3-2"].into_iter().enumerate() {
            while game.route().current().id != node {
                advance(&mut game);
            }
            let required = expected[choice].map(|qualities| InvestmentRequirements {
                qualities,
                extra_refreshes: if portal == 135 { 2 } else { 0 },
            });
            assert_eq!(game.route().investment_requirements(), required);
            let before = game.route().entered_nodes();
            if let Some(requirements) = required {
                assert_eq!(game.route().stage(), RouteStage::QualityInvestmentChoice);
                assert_eq!(
                    game.complete_investment(|_| panic!()).unwrap_err().actual,
                    RouteStage::QualityInvestmentChoice
                );
                let mut draws = 0;
                let result = game
                    .complete_quality_investment(requirements.qualities, choice, |_| {
                        draws += 1;
                        0
                    })
                    .unwrap();
                assert!(draws > 0);
                assert_eq!(result, RouteChange::Entered(game.route().current()));
            } else {
                assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
                assert!(matches!(
                    game.complete_quality_investment([Gold; 3], choice, |_| panic!()),
                    Err(WrongStage(_))
                ));
                game.complete_investment(|_| 0).unwrap();
            }
            assert_eq!(game.route().current().id, node);
            assert_eq!(game.route().entered_nodes(), before);
            assert_eq!(game.route().investment_requirements(), None);
        }
    }
}

#[test]
fn misplaced_qualities_or_stale_routes_do_not_spend_the_choice_or_deal() {
    let mut selection = EnvironmentSelection::new(91, 2, [135, 101, 102]).unwrap();
    let mut op = opening();
    op.bonuses = OpeningBonuses {
        coin_blessing_unlocked: true,
        cleared_first_plane_last_run: true,
    };
    let (run, route) = selection
        .choose(action(0, 0), &op, &Default::default(), |_| 0)
        .unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    let mut previous = game.run().clone();
    advance(&mut game);
    advance(&mut game);
    let mut pending = game.route().clone();
    let [a, b, c] = [Silver, Gold, Prismatic];
    assert_eq!(
        pending.complete_quality_investment(&mut previous, [a, b, c], 0, |_| panic!()),
        Err(WrongStage(WrongRouteStage {
            expected: RouteStage::QualityInvestmentChoice,
            actual: RouteStage::Stale
        }))
    );
    let coin_drop = game.run().crystals().pending().next().unwrap().0;
    let coins = game.run().economy().coins();
    assert!(game.open_crystal(coin_drop).is_some());
    assert_eq!(game.run().economy().coins(), coins + 2);
    let before = game.run().shop().offers().to_vec();
    assert_eq!(
        game.complete_quality_investment([a, b, c], 3, |_| panic!()),
        Err(InvalidChoice)
    );
    assert_eq!(
        game.complete_quality_investment([a, c, b], 0, |_| panic!()),
        Err(WrongQuality {
            index: 1,
            expected: Gold,
            actual: Prismatic
        })
    );
    assert_eq!(game.route().stage(), RouteStage::QualityInvestmentChoice);
    assert_eq!(game.run().shop().offers(), before);
    assert!(game.start_battle(|| panic!()).is_err());
    game.complete_quality_investment([a, b, c], 0, |_| 0)
        .unwrap();
    assert!(matches!(
        game.complete_quality_investment([a, b, c], 0, |_| panic!()),
        Err(WrongStage(_))
    ));
    assert_eq!(game.route().entered_nodes(), 3);
}
