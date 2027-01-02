use run_core::route::{NodeKind, RouteChange, RouteProgress, RouteStage, WrongRouteStage};

#[test]
fn advances_through_all_positions_with_mandatory_choices() {
    use RouteStage::*;

    let expected = [
        ("1-1", NodeEntered, 1),
        ("1-2", NodeEntered, 2),
        ("1-3", InvestmentChoice, 3),
        ("1-3", NodeEntered, 3),
        ("1-4", NodeEntered, 4),
        ("1-5", SupplyChoice, 4),
        ("1-6", NodeEntered, 5),
        ("1-7", NodeEntered, 6),
        ("1-8", NodeEntered, 7),
        ("1-9", NodeEntered, 8),
        ("2-1", NodeEntered, 9),
        ("2-2", InvestmentChoice, 10),
        ("2-2", NodeEntered, 10),
        ("2-3", SupplyChoice, 10),
        ("2-4", NodeEntered, 11),
        ("2-5", NodeEntered, 12),
        ("2-6", NodeEntered, 13),
        ("2-7", NodeEntered, 14),
        ("3-1", NodeEntered, 15),
        ("3-2", InvestmentChoice, 16),
        ("3-2", NodeEntered, 16),
        ("3-3", SupplyChoice, 16),
        ("3-4", NodeEntered, 17),
        ("3-5", NodeEntered, 18),
        ("3-6", NodeEntered, 19),
        ("3-7", NodeEntered, 20),
    ];

    let mut route = RouteProgress::default();
    let mut run = run_core::RunState::empty(
        run_core::Layout {
            field: 1,
            bench: 0,
            offers: 0,
        },
        run_core::board::CharacterCatalog::new([
            vec![run_core::board::CharacterSpec { max_stars: 3 }],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .into(),
    );
    place_front(&mut run);
    for (id, stage, count) in expected {
        assert_eq!(
            (route.current().id, route.stage(), route.entered_nodes()),
            (id, stage, count)
        );
        match stage {
            NodeEntered => {
                if route.current().kind != NodeKind::Reward {
                    route.start_battle(&run).unwrap();
                }
                let change = route.complete_node(&mut run, |_| 0).unwrap();
                if id == "3-7" {
                    assert_eq!(change, RouteChange::Finished);
                }
            }
            InvestmentChoice => {
                assert_eq!(route.current().kind, NodeKind::Battle);
                assert_eq!(
                    route.complete_investment(&mut run, |_| 0),
                    Ok(RouteChange::Entered(route.current()))
                );
            }
            SupplyChoice => {
                assert_eq!(route.current().kind, NodeKind::Supply);
                let next = route.complete_supply(&mut run, |_| 0).unwrap();
                assert_eq!(next, RouteChange::Entered(route.current()));
            }
            EndorsementChoice { .. } => panic!("此路线回放跳过全部投资奖励"),
            InvestmentGrant => panic!("无环境路线不等待额外计奖"),
            QualityInvestmentChoice => panic!("无环境路线不指定投资品质"),
            BattleStarted | BattlePaused | Finished | Stale => {
                unreachable!("finished is checked after the final node")
            }
        }
    }
    assert_eq!(route.stage(), Finished);
    assert_eq!(route.entered_nodes(), 20);
    assert_eq!(
        route.complete_node(&mut run, |_| 0),
        Err(WrongRouteStage {
            expected: BattleStarted,
            actual: Finished
        })
    );
}

#[test]
fn cannot_skip_supply_or_enter_a_battle_before_choosing_an_investment() {
    let mut route = RouteProgress::default();
    let mut run = run_core::RunState::empty(
        run_core::Layout {
            field: 1,
            bench: 0,
            offers: 0,
        },
        run_core::board::CharacterCatalog::new([
            vec![run_core::board::CharacterSpec { max_stars: 3 }],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .into(),
    );
    place_front(&mut run);
    route.complete_node(&mut run, |_| 0).unwrap();
    let choice = route.complete_node(&mut run, |_| 0).unwrap();
    assert_eq!(
        choice,
        RouteChange::ChoiceRequired {
            node: route.current(),
            stage: RouteStage::InvestmentChoice
        }
    );
    let before = route.clone();
    assert_eq!(
        route.complete_node(&mut run, |_| 0),
        Err(WrongRouteStage {
            expected: RouteStage::BattleStarted,
            actual: RouteStage::InvestmentChoice
        })
    );
    assert_eq!(route, before);

    route.complete_investment(&mut run, |_| 0).unwrap();
    route.start_battle(&run).unwrap();
    route.complete_node(&mut run, |_| 0).unwrap();
    route.start_battle(&run).unwrap();
    let choice = route.complete_node(&mut run, |_| 0).unwrap();
    assert_eq!(
        choice,
        RouteChange::ChoiceRequired {
            node: route.current(),
            stage: RouteStage::SupplyChoice
        }
    );
    let before = route.clone();
    assert_eq!(
        route.complete_node(&mut run, |_| 0),
        Err(WrongRouteStage {
            expected: RouteStage::NodeEntered,
            actual: RouteStage::SupplyChoice
        })
    );
    assert_eq!(route, before);
}

fn place_front(run: &mut run_core::RunState) {
    let character = run.catalog().character_id(1, 0);
    let unit = run.insert_unit(run_core::Unit {
        character,
        stars: 1,
    });
    run.set_position(run_core::Position::Field(0), Some(unit))
        .unwrap();
}
