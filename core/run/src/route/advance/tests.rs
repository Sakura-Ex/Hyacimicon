use super::*;
use crate::{
    InvestmentId, Position, Unit,
    companion::TeaOption,
    route::{EnvironmentRoute, NodeFury, RouteStage, TrotterTheme, companion_tests::tea},
    session::MatchSession,
};

#[test]
fn only_the_chosen_event_moves_one_visit_per_later_plane() {
    use NodeKind::*;
    for (effect, kind, from, slot) in [
        (106003, Reward, 2, 6),
        (106004, Reward, 3, 6),
        (106008, Supply, 2, 3),
        (106009, Supply, 3, 3),
    ] {
        let (route, _) = tea(effect, TeaOption::Event);
        let (skipped, _) = tea(effect, TeaOption::Heal);
        assert_eq!(skipped.early_visit, None);
        for (i, node) in ROUTE.into_iter().enumerate() {
            if node.plane() < from {
                assert_eq!(route.template_index(i), i);
                continue;
            }
            assert_eq!(skipped.template_index(i), i);
            let next = route.resolve_node(i, node);
            assert_eq!(next.key, node.key);
            assert_eq!(next.investment_on_entry, node.key.1 == 2);
            match node.key.1 {
                1 => assert_eq!(next.kind, kind),
                n if n == slot => assert_eq!(next.kind, Battle),
                _ => assert_eq!(next.kind, node.kind),
            }
            assert_eq!(route.template_index(route.template_index(i)), i);
        }
        for p in from..=3 {
            let list: Vec<_> = route.future_nodes().filter(|n| n.plane() == p).collect();
            assert_eq!(list.iter().filter(|n| n.kind == kind).count(), 1);
            assert_eq!(
                list.iter().filter(|n| n.fury == NodeFury::Furious).count(),
                usize::from(p - 1)
            );
            assert_eq!(
                list[0].fury,
                if kind == Reward {
                    NodeFury::Furious
                } else {
                    NodeFury::Normal
                }
            );
            if kind == Supply {
                assert_eq!(list[2].fury, NodeFury::Furious);
            }
        }
    }
}

#[test]
fn relocated_reward_keeps_its_trotters_and_vacated_cell_has_real_enemies() {
    let (mut route, run) = tea(106003, TeaOption::Event);
    route.environment = EnvironmentRoute::Trotters(TrotterTheme::Super);
    for (i, param) in [(9, 903), (16, 904)] {
        route.index = i;
        assert_eq!(route.trotter_encounter().unwrap().parameter, param);
        let game = MatchSession::new(run.clone(), route.clone()).unwrap();
        assert_eq!(
            game.lineup_for(None)
                .unwrap()
                .members
                .last()
                .unwrap()
                .monster
                .0,
            800210902
        );
        route.index = i + 5;
        assert_eq!(route.trotter_encounter(), None);
        let game = MatchSession::new(run.clone(), route.clone()).unwrap();
        assert_eq!(game.lineup_for(None).unwrap().members.len(), 4);
        assert!(!game.route().tea_due());
    }
    route.environment = EnvironmentRoute::ThirdPlaneEncounters;
    assert_eq!(route.current().kind, NodeKind::Encounter);
    assert_eq!(
        MatchSession::new(run, route)
            .unwrap()
            .lineup_for(Some(4))
            .unwrap()
            .members
            .len(),
        5
    );
}

#[test]
fn battle_uses_moved_template_and_physical_level_values() {
    for (effect, index, key, template, hp, counter) in [
        (106003, 9, NodeId(2, 1), NodeId(2, 6), 24000, 6000),
        (106003, 14, NodeId(2, 6), NodeId(2, 1), 27000, 7200),
        (106004, 16, NodeId(3, 1), NodeId(3, 6), 32000, 8000),
        (106008, 11, NodeId(2, 3), NodeId(2, 1), 26000, 6800),
        (106009, 18, NodeId(3, 3), NodeId(3, 1), 34000, 8800),
        (106008, 10, NodeId(2, 2), NodeId(2, 2), 25000, 6400),
    ] {
        let (mut route, mut run) = tea(effect, TeaOption::Event);
        let character = run.catalog().s2_character(100402).unwrap();
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(unit)).unwrap();
        route.index = index;
        route.sync_version(&run);
        let mut game = MatchSession::new(run, route).unwrap();
        let preview = game.lineup_for(None).unwrap();
        let first = game.start_battle(|| 123).unwrap();
        let retry = game.restart_battle().unwrap();
        assert_ne!(first.id, retry.id);
        let input = game.battle_input(retry.id).unwrap();
        assert_eq!(NodeId(input.plane, input.node), key);
        assert_eq!(input.template, template);
        assert_eq!(
            (input.level_base_hp, input.level_base_counter),
            (hp, counter)
        );
        assert_eq!(input.opponents.as_ref(), Some(&preview));
    }
}

#[test]
fn boss_armament_and_plane_entry_items_follow_unlocks_and_only_the_settled_attempt() {
    use crate::NodeResult::{Loss, Win};
    for (plane, result, armed, alloy, basics, tools) in [
        (1, Win, true, true, 1, 1),
        (1, Win, false, false, 0, 0),
        (1, Loss, true, true, 0, 1),
        (1, Win, true, false, 1, 0),
        (2, Win, true, true, 1, 0),
        (3, Win, true, true, 0, 0),
    ] {
        let index = ROUTE
            .iter()
            .position(|n| n.plane() == plane && n.kind == NodeKind::Boss)
            .unwrap();
        let mut run = crate::simulation::s2_fixture();
        run.account.basic_armament = armed;
        run.account.alloy_master = alloy;
        let unit = run.insert_unit(Unit {
            character: run.catalog().s2_character(100402).unwrap(),
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(unit)).unwrap();
        let route = RouteProgress {
            index,
            ..Default::default()
        };
        assert_eq!(route.current().kind, NodeKind::Boss);
        let mut game = MatchSession::new(run, route).unwrap();
        let rewards = |game: &MatchSession| {
            let run = game.run();
            (
                run.equipment().len(),
                run.furnace_uses(),
                run.removal_wrench_uses(),
            )
        };
        let before = rewards(&game);
        let first = game.start_battle(|| 13).unwrap().id;
        assert_eq!(rewards(&game), before);
        let current = game.restart_battle().unwrap().id;
        assert_eq!(rewards(&game), before);
        assert_eq!(
            game.finish_battle(first, result, 100., &mut vec![], |_| unreachable!()),
            Err(crate::route::FinishNodeError::StaleAttempt)
        );
        assert_eq!(rewards(&game), before);
        game.finish_battle(current, result, 100., &mut vec![], |_| 0)
            .unwrap();
        let expected = (before.0 + basics, before.1 + tools, before.2 + tools);
        assert_eq!(rewards(&game), expected, "boss {index}, {result:?}");
        assert_eq!(
            game.finish_battle(current, result, 100., &mut vec![], |_| unreachable!()),
            Err(crate::route::FinishNodeError::StaleAttempt)
        );
        assert_eq!(rewards(&game), expected);
    }
}

#[test]
fn early_supply_pays_once_and_preserves_one_plane_entry_and_first_shop() {
    let (mut route, mut run) = tea(106009, TeaOption::Event);
    route.stage = RouteStage::InvestmentChoice;
    route
        .grant_investment(&mut run, InvestmentId::from_id(100601).unwrap(), |_| 0)
        .unwrap();
    route.coin_blessing = true;
    let before = (
        run.coins(),
        route.entered_nodes,
        run.pending_crystals().len(),
    );
    let mut extra = route.clone();
    extra.environment = EnvironmentRoute::SupplyBeforeBoss;
    assert_eq!(extra.entry_gold(&run), 0);
    extra.index = 21;
    assert_eq!(extra.entry_gold(&run), 30);
    route.advance(&mut run, |_| 0);
    assert_eq!(run.coins(), before.0 + 30);
    assert_eq!(route.stage(), RouteStage::SupplyChoice);
    assert_eq!(route.entered_nodes, before.1);
    assert_eq!(run.pending_crystals().len(), before.2 + 1);
    assert!(!route.first_shop());
    route.complete_supply(&mut run, |_| 0).unwrap();
    assert!(route.first_shop());
    assert_eq!(route.stage(), RouteStage::InvestmentChoice);
    assert_eq!(route.entered_nodes, before.1 + 1);
    assert_eq!(run.pending_crystals().len(), before.2 + 1);
    route.complete_investment(&mut run, |_| 0).unwrap();
    route.advance(&mut run, |_| 0);
    assert_eq!(run.coins(), before.0 + 30);
    assert_eq!(route.current().kind, NodeKind::Battle);
    assert!(!route.first_shop());
    assert!(
        MatchSession::new(run, route)
            .unwrap()
            .lineup_for(None)
            .is_some()
    );
}

#[test]
fn silver_wolf_replacements_use_the_attempt_not_the_preview() {
    use crate::simulation::DropTrigger;
    let (mut route, mut run) = tea(106008, TeaOption::Event);
    let character = run.catalog().s2_character(150602).unwrap();
    let wolf = run.insert_unit(Unit {
        character,
        stars: 3,
    });
    run.set_position(Position::Field(0), Some(wolf)).unwrap();
    for id in [353303, 353405, 353505] {
        run.choose_silver_wolf_console(id).unwrap();
    }
    route.index = 11;
    route.sync_version(&run);
    let mut game = MatchSession::new(run, route).unwrap();
    let preview = game.lineup_for(None).unwrap();
    assert!(preview.console_trotters.is_empty());
    let first = game.start_battle(|| 1).unwrap();
    let input = game.battle_input(first.id).unwrap();
    let retry = game.restart_battle().unwrap();
    let same = game.battle_input(retry.id).unwrap();
    assert_eq!(input.opponents, same.opponents);
    assert_eq!(input.drop_rules, same.drop_rules);
    let mut changed = false;
    let mut replaced = false;
    for seed in 2..=12 {
        game.leave_battle().unwrap();
        assert_eq!(game.lineup_for(None).unwrap(), preview);
        let next = game.reenter_battle(|| seed).unwrap();
        let battle = game.battle_input(next.id).unwrap();
        changed |= battle.opponents != input.opponents;
        let group = battle.opponents.unwrap();
        replaced |= !group.console_trotters.is_empty();
        assert_eq!(battle.drop_rules.len(), group.console_trotters.len());
        for (&id, rule) in group.console_trotters.iter().zip(&battle.drop_rules) {
            let slot = usize::from(id.0);
            assert_eq!(group.members[slot].monster.0, 800205075);
            assert_eq!(group.members[slot].stars, preview.members[slot].stars);
            assert_eq!(rule.trigger, DropTrigger::Defeat(id));
        }
    }
    assert!(changed && replaced);
}

#[test]
fn virus_can_replace_the_last_super_trotter_after_a_route_swap() {
    use crate::simulation::{DropTrigger, battle_loot};
    for (option, index) in [(TeaOption::Heal, 21), (TeaOption::Event, 16)] {
        let (mut route, mut run) = tea(106003, option);
        let character = run.catalog().s2_character(150602).unwrap();
        let wolf = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        run.set_position(Position::Field(0), Some(wolf)).unwrap();
        for id in [353303, 353405, 353505] {
            run.choose_silver_wolf_console(id).unwrap();
        }
        route.index = index;
        route.environment = EnvironmentRoute::Trotters(TrotterTheme::Super);
        route.sync_version(&run);
        assert_eq!(route.trotter_encounter().unwrap().parameter, 904);
        let mut game = MatchSession::new(run, route).unwrap();
        let before = game.lineup_for(None).unwrap();
        let giant = before
            .members
            .iter()
            .find(|m| m.monster.0 == 800210902)
            .unwrap();
        let mut seen = [false; 2];
        for seed in 0..32 {
            let start = if seed == 0 {
                game.start_battle(|| seed).unwrap()
            } else {
                game.leave_battle().unwrap();
                game.reenter_battle(|| seed).unwrap()
            };
            let actual = game.lineup(&start).unwrap();
            let replaced = actual.console_trotters.contains(&giant.id);
            seen[usize::from(replaced)] = true;
            if !replaced {
                assert_eq!(before, actual);
                continue;
            }
            let small = actual.members[usize::from(giant.id.0)];
            assert_eq!((small.monster.0, small.stars), (800205075, giant.stars));
            assert_eq!(actual.console_trotters, [giant.id]);
            let original = battle_loot(&game, &start, Some(&before));
            let planned = battle_loot(&game, &start, Some(&actual));
            assert_eq!(original.len() + 1, planned.len());
            for ((rule, drop), (updated, reward)) in original.iter().zip(&planned) {
                assert_eq!(drop, reward);
                assert_eq!(rule.id, updated.id);
                match rule.trigger {
                    DropTrigger::HpAtMost(id, _) | DropTrigger::Exit(id) if id == giant.id => {
                        assert_eq!(updated.trigger, DropTrigger::Replaced(giant.id));
                    }
                    _ => assert_eq!(rule, updated),
                }
            }
            assert_eq!(
                planned.last().unwrap().0.trigger,
                DropTrigger::Defeat(giant.id)
            );
            let retry = game.restart_battle().unwrap();
            assert_eq!(game.lineup(&retry).as_ref(), Some(&actual));
            assert_eq!(battle_loot(&game, &retry, Some(&actual)), planned);
        }
        assert_eq!(
            seen,
            [true, true],
            "expected a mix of replacements and misses"
        );
    }
}

#[test]
fn silver_wolf_targets_only_resolved_combat_slots() {
    let (mut route, mut run) = tea(106008, TeaOption::Event);
    let character = run.catalog().s2_character(150602).unwrap();
    let wolf = run.insert_unit(Unit {
        character,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(wolf)).unwrap();
    run.choose_silver_wolf_console(353303).unwrap();
    route.index = 8;
    for _ in 0..2 {
        run.settle_console(route.future_nodes(), &mut |_| 0);
    }
    assert_eq!(run.weakening_at(NodeId(2, 1)), 0);
    assert_eq!(run.weakening_at(NodeId(2, 2)), 8);
}
