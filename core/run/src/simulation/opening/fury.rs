//! 4.8 S2 开局编排、地图替换和词缀失效顺序。
use super::*;
use crate::{
    Difficulty, InvestmentId, NodeResult, SupplyOption,
    opponents::Plan,
    route::{NodeFury, NodeId, NodeKind, RouteStage},
    simulation::RunAccount,
};

fn game(portal: u32, affixes: &[u32], disabled: Option<u32>, high_roll: bool) -> MatchSession {
    let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
    let input = EnvironmentInputs {
        enemy_affixes: Some(affixes.into()),
        disabled_affix: disabled,
        equipment: GEAR.catalog.clone(),
        ..Default::default()
    };
    let opening = lineup(
        [100402, 111202, 110502, 121102],
        RunAccount::STANDARD,
        crate::MoonRoute::Experience,
    );
    let (mut run, mut route) = selection
        .choose_inner(
            EnvironmentAction {
                selection_id: 91,
                revision: 0,
                option_id: 0,
            },
            &opening,
            &input,
            Difficulty::A8
                .stage(1)
                .map(|stage| (stage, crate::MoonRoute::Experience)),
            |n| if high_roll { n - 1 } else { 0 },
        )
        .unwrap();
    route.reveal_opponents(&mut run, Plan::draw(false, |_| 0).into());
    MatchSession::new(run, route).unwrap()
}

#[test]
fn console_replacement_disallows_attacks_from_the_missing_assassin() {
    use crate::{
        Unit,
        route::FinishNodeError,
        session::{BattleReport, BattleStats},
    };

    let mut game = game(135, &[4035], None, false);
    for _ in 0..2 {
        let id = game.start_battle(|| 0).unwrap().id;
        game.finish_battle(id, NodeResult::Win, 100., &mut vec![], |_| 0)
            .unwrap();
    }
    let qualities = game.route().investment_requirements().unwrap().qualities;
    game.complete_quality_investment(qualities, 0, |_| 0)
        .unwrap();
    assert_eq!(game.route().current().key, NodeId(1, 3));
    let run = game.preparation().unwrap();
    let slot = run.field().iter().position(Option::is_some).unwrap();
    run.swap_positions(Position::Field(slot), Position::Bench(1))
        .unwrap();
    let wolf = run.insert_unit(Unit {
        character: run.catalog().s2_character(150602).unwrap(),
        stars: 3,
    });
    run.set_position(Position::Field(slot), Some(wolf)).unwrap();
    for id in [353303, 353405, 353505] {
        run.choose_silver_wolf_console(id).unwrap();
    }
    let mut id = game.start_battle(|| 0).unwrap().id;
    for seed in 1..=64 {
        let input = game.battle_input(id).unwrap();
        assert!(input.required_stats.assassin_attacks);
        if input
            .opponents
            .unwrap()
            .members
            .iter()
            .all(|m| m.monster.0 != 403202801)
        {
            let health = game.run().health();
            let report = |assassin_attacks| BattleReport {
                stats: Some(BattleStats {
                    assassin_attacks,
                    ..Default::default()
                }),
                ..Default::default()
            };
            let mut drops = vec![];
            assert!(matches!(
                game.finish_battle_with_report(
                    id,
                    NodeResult::Win,
                    100.,
                    report(3),
                    &mut drops,
                    |_| panic!()
                ),
                Err(FinishNodeError::InvalidOutcome)
            ));
            assert_eq!(game.run().health(), health);
            game.require_attempt(id).unwrap();
            game.finish_battle_with_report(id, NodeResult::Win, 100., report(0), &mut drops, |_| 0)
                .unwrap();
            assert_eq!(game.run().health(), health);
            return;
        }
        game.leave_battle().unwrap();
        id = game.reenter_battle(|| seed).unwrap().id;
    }
    panic!("expected a console replacement");
}

// 关闭自动光环选择，沿正式路线逐节点核对每次签发。记录各位面最早公开的地图。
fn walk(mut game: MatchSession, first_investment: Option<u32>) -> Vec<(NodeId, NodeKind)> {
    let mut previous = Vec::new();
    let mut plane = 0;
    let mut marked = Vec::new();
    while game.route().stage() != RouteStage::Finished {
        let route = game.route();
        let node = route.current();
        let map: Vec<_> = route.plane_fury().collect();
        if route.plane() != plane {
            plane = route.plane();
            assert_eq!(node.key, NodeId(plane, 1));
            assert!(
                map.iter()
                    .all(|(id, state)| id.0 == plane && *state == NodeFury::Furious)
            );
            assert!(map.windows(2).all(|pair| {
                let (a, b) = (pair[0].0, pair[1].0);
                a.1 < b.1
            }));
            previous = map;
        } else {
            assert_eq!(map, previous);
        }
        match route.stage() {
            RouteStage::SupplyChoice => {
                assert_eq!(node.fury, NodeFury::Normal);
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
            RouteStage::InvestmentChoice => {
                if let Some(id) = first_investment.filter(|_| plane == 1) {
                    let options = [id, 100101, 100201].map(|n| InvestmentId::from_id(n).unwrap());
                    game.take_investment(options, 0, |_| 0).unwrap();
                    if id == 302301 {
                        game.preparation().unwrap().set_coins(180);
                    }
                } else {
                    game.complete_investment(|_| 0).unwrap();
                }
            }
            RouteStage::NodeEntered => {
                assert_eq!(
                    node.fury == NodeFury::Furious,
                    previous.iter().any(|(id, _)| *id == node.key)
                );
                if node.fury == NodeFury::Furious {
                    marked.push((node.key, node.kind));
                }
                let preview = game.lineup_for(None).unwrap();
                let start = game.start_battle(|| 41).unwrap();
                let input = game.battle_input(start.id).unwrap();
                assert_eq!(
                    (preview.fury, start.fury, input.fury),
                    (node.fury, node.fury, node.fury)
                );
                assert_eq!(input.opponents.as_ref(), Some(&preview));
                assert_eq!(input.kind, node.kind);
                if first_investment == Some(260601)
                    && node.key != NodeId(1, 1)
                    && node.key != NodeId(1, 2)
                {
                    assert!(!input.affixes.unwrap().contains(&4036));
                }
                game.finish_battle(start.id, NodeResult::Win, 100., &mut vec![], |_| 0)
                    .unwrap();
            }
            stage => panic!("unexpected stage {stage:?}"),
        }
    }
    marked
}

#[test]
fn opening_sabotage_and_absorption_precede_allocation_but_regression_keeps_seven() {
    let ids = [1001, 4009, 4013, 4036];
    let four = walk(game(146, &ids, Some(4036), false), None);
    assert_eq!(
        four.iter().map(|p| p.0).collect::<Vec<_>>(),
        [NodeId(1, 3), NodeId(2, 1), NodeId(3, 1), NodeId(3, 2)]
    );
    assert_eq!(
        walk(game(120, &[1001, 4036, 4041, 4013], None, false), None),
        four
    );
    let seven = walk(game(120, &ids, None, false), None);
    assert_eq!(
        seven.iter().map(|p| p.0).collect::<Vec<_>>(),
        [
            NodeId(1, 3),
            NodeId(1, 4),
            NodeId(2, 1),
            NodeId(2, 2),
            NodeId(3, 1),
            NodeId(3, 2),
            NodeId(3, 4)
        ]
    );
    assert_eq!(walk(game(146, &ids, Some(4013), false), None), seven);
    assert_eq!(walk(game(120, &ids, None, false), Some(260601)), seven);
}

#[test]
fn converted_reward_battle_keeps_its_own_template_under_both_trotter_portals() {
    for (portal, giant) in [(105, 800210901), (119, 800210902)] {
        let mut game = game(portal, &[], None, false);
        for parameter in [900, 901] {
            assert_eq!(
                game.route().trotter_encounter().unwrap().parameter,
                parameter
            );
            let id = game.start_battle(|| 0).unwrap().id;
            let group = game.battle_input(id).unwrap().opponents.unwrap();
            assert!(
                group
                    .members
                    .iter()
                    .any(|m| Some(m.id) == group.giant_trotter && m.monster.0 == giant)
            );
            game.finish_battle(id, NodeResult::Win, 100., &mut vec![], |_| 0)
                .unwrap();
        }
        let options = [302301, 100101, 100201].map(|n| InvestmentId::from_id(n).unwrap());
        game.take_investment(options, 0, |_| 0).unwrap();
        game.preparation().unwrap().set_coins(180);
        let id = game.start_battle(|| 0).unwrap().id;
        game.finish_battle(id, NodeResult::Win, 100., &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.route().current().key, NodeId(1, 4));
        assert_eq!(game.route().current().kind, NodeKind::Reward);
        assert_eq!(game.route().trotter_encounter(), None);
        let id = game.start_battle(|| 0).unwrap().id;
        let group = game.battle_input(id).unwrap().opponents.unwrap();
        assert_eq!(group.giant_trotter, None);
        assert_eq!(group.members.len(), 3);
        assert!(group.members.iter().all(|m| m.monster.0 == 800205803));
    }
}

#[test]
fn entertainment_planet_preserves_original_fury_on_converted_battles_and_encounters() {
    let ids = [1001, 4009, 4013, 4036];
    for high_roll in [false, true] {
        let original = walk(game(120, &ids, None, high_roll), None);
        let mut expected = original.clone();
        for (id, kind) in &mut expected {
            assert!(matches!(
                kind,
                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss
            ));
            if *id != NodeId(1, 3) && *kind != NodeKind::Boss {
                *kind = NodeKind::Reward;
            }
        }
        let actual = walk(game(120, &ids, None, high_roll), Some(302301));
        assert_eq!(actual, expected);
        assert!(actual.iter().any(|(_, k)| *k == NodeKind::Reward));
    }
}

#[test]
fn temporary_supply_does_not_consume_or_inherit_the_boss_mark() {
    let ids = [1001, 4009, 4013, 4036];
    let positions = walk(game(107, &ids, None, true), None);
    assert_eq!(
        positions
            .iter()
            .filter(|(_, k)| *k == NodeKind::Boss)
            .count(),
        3
    );
    assert_eq!(
        positions
            .iter()
            .filter(|(_, k)| *k == NodeKind::Encounter)
            .count(),
        3
    );
    assert_eq!(positions, walk(game(120, &ids, None, true), None));
}
