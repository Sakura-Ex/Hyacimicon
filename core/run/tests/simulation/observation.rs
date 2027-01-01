use super::*;
use run_core::route::session::{LineupAction, ShopAction};
use run_core::{
    companion::SupplyReward,
    items::{CrystalDrop, CrystalQuality, CrystalReward, EquipmentBoxKind, InvestmentCrystal},
    route::session::{BattleInputError, SupplyGroup},
    simulation::{
        EnemyPreview, ParameterizedAction,
        observation::{Menu, Observation, Supply},
    },
};

#[test]
fn fixed_loot_survives_reentry_but_only_the_final_attempt_grants_it() {
    use run_core::simulation::SpawnOutcome;
    let mut g = opening(135);
    let initial = g.observe().run.unwrap().inventory.crystals.len();
    let ActionResult::Battle(first) = step(&mut g, Op::Start) else {
        panic!()
    };
    let plan = |game: &RunSession, id| {
        let input = game.battle_input(id).unwrap();
        let outcomes: Vec<_> = input
            .opponents
            .as_ref()
            .unwrap()
            .members
            .iter()
            .map(|enemy| (enemy.id, SpawnOutcome::Defeated))
            .collect();
        // 逐怪回执已击败全部敌人，同一份战报不能把击败数填成零。
        let report = BattleReport {
            stats: Some(Default::default()),
            ..Default::default()
        };
        assert_eq!(
            game.finish_with_spawns(id, NodeResult::Win, 100., report, &outcomes),
            Err(run_core::simulation::Error::InvalidDropReceipt)
        );
        let dropped = input.dropped_crystals(&outcomes).unwrap();
        assert!(!dropped.is_empty());
        assert_eq!(input.dropped_crystals(&outcomes).unwrap(), dropped);
        assert_eq!(
            input.dropped_crystals(&[]),
            Err(run_core::simulation::Error::InvalidDropReceipt)
        );
        let pending: Vec<_> = outcomes
            .iter()
            .map(|(id, _)| (*id, SpawnOutcome::Pending))
            .collect();
        assert!(input.dropped_crystals(&pending).unwrap().is_empty());
        let mut encounter = game.battle_input(id).unwrap();
        for rule in &mut encounter.drop_rules {
            rule.trigger = run_core::simulation::DropTrigger::ProgressAtLeast(0);
        }
        assert!(encounter.dropped_crystals(&outcomes).unwrap().is_empty());
        let op = game
            .finish_with_spawns(
                id,
                NodeResult::Loss,
                60.,
                BattleReport::default(),
                &outcomes,
            )
            .unwrap();
        let Op::Finish { ref drops, .. } = op else {
            panic!()
        };
        (input.drop_rules, drops.clone(), op)
    };
    let (rules, items, stale) = plan(&g, first.id);
    assert!(!items.is_empty());
    let ActionResult::Battle(retry) = step(&mut g, Op::Restart) else {
        panic!()
    };
    assert_eq!(first.seed, retry.seed);
    assert!(g.submit(g.decision().0, stale).is_err());
    assert_eq!(plan(&g, retry.id).1, items);
    for _ in 0..4 {
        step(&mut g, Op::Pause);
        let ActionResult::Battle(new) = step(&mut g, Op::Reenter) else {
            panic!()
        };
        assert_ne!(first.seed, new.seed);
        let (rerolled_rules, rerolled_items, _) = plan(&g, new.id);
        assert_eq!(rerolled_rules, rules);
        assert_eq!(rerolled_items, items);
        assert_eq!(g.observe().run.unwrap().inventory.crystals.len(), initial);
    }
    let ActionResult::Battle(last) = step(&mut g, Op::Restart) else {
        panic!()
    };
    let mut empty = g.fork().unwrap();
    let input = empty.battle_input(last.id).unwrap();
    let outcomes: Vec<_> = input
        .opponents
        .unwrap()
        .members
        .iter()
        .map(|enemy| (enemy.id, SpawnOutcome::Pending))
        .collect();
    let empty_op = empty
        .finish_with_spawns(
            last.id,
            NodeResult::Loss,
            0.,
            BattleReport::default(),
            &outcomes,
        )
        .unwrap();
    step(&mut empty, empty_op);
    let final_op = plan(&g, last.id).2;
    step(&mut g, final_op);
    let view = g.observe();
    let crystals = &view.run.as_ref().unwrap().inventory.crystals;
    assert_eq!(
        crystals.len(),
        empty.observe().run.unwrap().inventory.crystals.len() + items.len()
    );
    assert!(
        crystals
            .iter()
            .any(|(id, _)| view.actions.operations.contains(&Op::OpenCrystal(*id)))
    );
}

#[test]
fn unrevealed_crystals_hide_their_contents_and_keep_their_actions() {
    let mut left = opening(135);
    let ActionResult::Battle(first) = step(&mut left, Op::Start) else {
        panic!()
    };
    let mut right = left.fork().unwrap();
    for (g, coins) in [(&mut left, 1), (&mut right, 23)] {
        step(
            g,
            Op::Finish {
                attempt: first.id,
                result: NodeResult::Win,
                progress: 100.,
                report: BattleReport::default(),
                drops: vec![CrystalDrop {
                    quality: CrystalQuality::Gold,
                    contents: Box::new([CrystalReward::Coins(coins)]),
                }],
            },
        );
    }
    let x = left.observe();
    let mut y = right.observe();
    assert_ne!(x.actions.step, y.actions.step);
    y.actions.step = x.actions.step;
    assert_eq!(x, y);
    let (crystal, color) = *x.run.as_ref().unwrap().inventory.crystals.last().unwrap();
    assert_eq!(color, CrystalQuality::Gold);
    assert!(x.actions.operations.contains(&Op::OpenCrystal(crystal)));
    for g in [&mut left, &mut right] {
        step(g, Op::OpenCrystal(crystal));
    }
    assert_eq!(
        right.observe().run.unwrap().coins - left.observe().run.unwrap().coins,
        22
    );
    assert_eq!(
        x.run.unwrap().inventory.crystals.last(),
        Some(&(crystal, color))
    );
}

#[test]
fn reward_menus_discard_replaced_characters_and_hidden_orb_ids() {
    let g = opening(135);
    let catalog = g.game().unwrap().run().catalog();
    let box_reward = SupplyReward::Box(EquipmentBoxKind::Advanced);
    let shown = |ordinal| {
        Menu::from(View::Playing(Decision::RefreshableSupply(&[SupplyGroup {
            primary: box_reward,
            character: catalog.character_id(1, ordinal),
            equipment: Box::new([1, 2]),
        }])))
    };
    assert_eq!(shown(0), shown(1));
    assert_eq!(
        shown(1),
        Menu::Supply {
            options: vec![Supply {
                primary: box_reward,
                equipment: Box::new([1, 2])
            }],
            refresh_available: true,
        }
    );
    let ore = |orb_id| {
        Menu::from(View::Playing(Decision::InvestmentCrystal(
            InvestmentCrystal {
                quality: CrystalQuality::Rainbow,
                orb_id,
            },
        )))
    };
    assert_eq!(ore(None), ore(Some(123)));
    assert_eq!(ore(None), Menu::InvestmentCrystal(CrystalQuality::Rainbow));
}

// 模拟策略只拿这份值。战斗战果由下方的测试驱动单独提交。
pub(super) fn choose(view: &Observation) -> Op {
    let ops = &view.actions.operations;
    if let Some(EnemyPreview::Encounters(options)) = &view.enemies {
        return Op::Choose(
            options
                .iter()
                .position(|branch| branch.lineup.bonus_trotter.is_some())
                .unwrap_or(0),
        );
    }
    // 例如闭关移走最后一名前台时，先用可见操作补位，缺人再从货架购买。
    if matches!(view.menu, Menu::Preparation)
        && let Some(r) = &view.run
    {
        use run_core::{Position, board::FieldOccupant};
        if r.board.field[..r.board.front_len]
            .iter()
            .all(Option::is_none)
        {
            for op in ops {
                if let Op::Lineup(LineupAction::Swap(Position::Field(i), other)) = op
                    && *i < r.board.front_len
                    && match *other {
                        Position::Field(j) => {
                            matches!(r.board.field[j], Some(FieldOccupant::Unit(_)))
                        }
                        _ => true,
                    }
                {
                    return op.clone();
                }
            }
            if let Some(op) = ops
                .iter()
                .find(|op| matches!(op, Op::Shop(ShopAction::Buy(_))))
            {
                return op.clone();
            }
        }
    }
    if matches!(view.menu, Menu::Svarog(_)) {
        return ops[0].clone();
    }
    for preferred in [
        Op::Reveal,
        Op::Choose(0),
        Op::OpenSpotlight(SpotlightMode::Boss),
        Op::TeaBreak,
        Op::ClaimTreasury,
        Op::Start,
    ] {
        if ops.contains(&preferred) {
            return preferred;
        }
    }
    ops.iter()
        .find(|op| {
            matches!(
                op,
                Op::ChooseSpotlight { .. } | Op::RefreshSlot(_) | Op::Lineup(LineupAction::Sell(_))
            )
        })
        .unwrap_or_else(|| panic!("no scripted action at {:?}: {ops:?}", view.menu))
        .clone()
}

#[test]
fn an_observation_only_policy_can_reach_the_final_boss() {
    let mut g = opening(135);
    let mut encounters = 0;
    for _ in 0..180 {
        let obs = g.observe();
        assert_eq!(obs, g.observe());
        let run = obs.run.as_ref().unwrap();
        if !matches!(obs.menu, Menu::Finished) {
            assert_eq!(obs.outcome(), None);
        }
        let op = match obs.menu {
            Menu::Finished => {
                assert_eq!(
                    obs.outcome(),
                    Some(run_core::simulation::RunOutcome::Cleared)
                );
                assert_eq!(run.entered_nodes, 20);
                assert!(encounters > 0);
                assert!(obs.actions.operations.is_empty());
                assert_eq!(obs.actions.parameterized, None);
                #[cfg(feature = "diagnostics")]
                {
                    let replay = RunSession::replay_all(g.trace().unwrap().clone()).unwrap();
                    assert_eq!(replay.trace(), g.trace());
                    assert!(matches!(replay.observe().menu, Menu::Finished));
                }
                return;
            }
            Menu::Battle(attempt) => {
                assert_eq!(
                    obs.actions.parameterized,
                    Some(ParameterizedAction::Finish(attempt))
                );
                // 测试驱动假定全灭敌人并触发本场全部掉落。控制器只读取 obs。
                let input = g.battle_input(attempt).unwrap();
                let ids: Vec<_> = input.drop_rules.iter().map(|rule| rule.id).collect();
                let count = input.opponents.as_ref().unwrap().members.len();
                let report = BattleReport {
                    counters: input.roster.counters(),
                    stats: Some(run_core::route::session::BattleStats {
                        kills: u16::try_from(count).unwrap(),
                        ..Default::default()
                    }),
                };
                let op = g
                    .finish_with_receipt(attempt, NodeResult::Win, 100., report, &ids)
                    .unwrap();
                assert_eq!(obs, g.observe());
                op
            }
            _ => choose(&obs),
        };
        let result = g.submit(obs.actions.step, op.clone()).unwrap();
        if let Menu::Battle(id) = obs.menu {
            assert_eq!(
                g.battle_input(id).unwrap_err(),
                BattleInputError::StaleAttempt
            );
        }
        if let ActionResult::Battle(start) = result {
            assert_eq!(
                g.observe().run.unwrap().enemy_difficulty,
                start.enemy_difficulty
            );
            assert_eq!(
                g.battle_input(start.id).unwrap().silver_wolf,
                run.silver_wolf
            );
            let lineup = match (&obs.enemies, op) {
                (Some(EnemyPreview::Encounters(branches)), Op::Choose(i)) => {
                    encounters += 1;
                    assert_eq!(start.encounter_difficulty, Some(branches[i].difficulty));
                    assert_eq!(start.enemy_difficulty, branches[i].enemy_difficulty);
                    &branches[i].lineup
                }
                (Some(EnemyPreview::Current(lineup)), Op::Start) => {
                    assert_eq!(start.enemy_difficulty, run.enemy_difficulty);
                    lineup
                }
                _ => panic!("missing preview"),
            };
            assert_eq!(
                g.observe().enemies,
                Some(EnemyPreview::Current(lineup.clone()))
            );
        }
    }
    panic!("did not finish at {:?}", g.observe().menu);
}

#[test]
fn observation_can_target_an_extra_trotter_on_the_right() {
    let account = RunAccount {
        fantastic_animals: true,
        ..RunAccount::STANDARD
    };
    // 1-7 的右侧多一只扑满。控制器拿到两份可见名单，不读奖励计划。
    let mut g = RunSession::with_account(477, account);
    let Menu::Environments { options, .. } = g.observe().menu else {
        unreachable!()
    };
    let slot = options.iter().position(|i| i.number() == 135).unwrap();
    step(&mut g, Op::Choose(slot));
    for _ in 0..72 {
        let obs = g.observe();
        if let Some(EnemyPreview::Encounters(pair)) = &obs.enemies {
            assert!(pair[0].lineup.bonus_trotter.is_none());
            assert!(pair[1].lineup.bonus_trotter.is_some());
            let selected = choose(&obs);
            assert_eq!(selected, Op::Choose(1));
            let mut left = g.fork().unwrap();
            let ActionResult::Battle(right) = g.submit(obs.actions.step, selected).unwrap() else {
                panic!()
            };
            let ActionResult::Battle(other) = left.submit(obs.actions.step, Op::Choose(0)).unwrap()
            else {
                panic!()
            };
            for (branch, start, index) in [(&left, other, 0), (&g, right, 1)] {
                let battle = branch.battle_input(start.id).unwrap();
                assert_eq!(battle.opponents.as_ref(), Some(&pair[index].lineup));
                assert_eq!(battle.encounter_difficulty, Some(pair[index].difficulty));
                let increment = [0, 10, 20, 30][usize::from(pair[index].difficulty - 1)];
                let expected = obs.run.as_ref().unwrap().enemy_difficulty + increment;
                assert_eq!(pair[index].enemy_difficulty, expected);
                assert_eq!(battle.enemy_difficulty, expected);
                assert_eq!(
                    battle.enemy_stats,
                    run_core::route::EnemyDifficultyStats::for_plane(battle.plane, expected)
                );
            }
            return;
        }
        if matches!(obs.menu, Menu::Battle(_)) {
            win(&mut g);
        } else {
            step(&mut g, choose(&obs));
        }
    }
    panic!("missing side by side preview");
}
