//! 4.8 S2 运营词缀。复用公开操作，先确认抽到的生效编号，再核对扣款和进度。
use super::*;
use run_core::{CrystalDrop, CrystalQuality, CrystalReward, ShopXpPrice};

fn audited(seed: u64, affix: u32) -> RunSession {
    #[cfg(feature = "diagnostics")]
    let mut game = RunSession::with_account_trace(seed, RunAccount::default(), true);
    #[cfg(not(feature = "diagnostics"))]
    let mut game = RunSession::with_account(seed, RunAccount::default());
    let (_, View::Environments { options, .. }) = game.decision() else {
        unreachable!()
    };
    let index = options.iter().position(|id| id.number() == 135).unwrap();
    step(&mut game, Op::Choose(index));
    assert!(game.observe().run.unwrap().affixes.contains(&affix));
    game
}

fn first_reward(game: &mut RunSession, contents: Vec<CrystalReward>) {
    let ActionResult::Battle(start) = step(game, Op::Start) else {
        panic!()
    };
    step(
        game,
        Op::Finish {
            attempt: start.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: contents.into(),
            }],
        },
    );
    let (id, _) = *game
        .observe()
        .run
        .unwrap()
        .inventory
        .crystals
        .last()
        .unwrap();
    step(game, Op::OpenCrystal(id));
}

#[test]
fn opening_loss_is_counted_once_before_the_first_action() {
    let mut game = audited(485, 4020);
    let opening = game.observe().run.unwrap();
    assert_eq!((opening.health.current, opening.health.maximum), (60, 100));
    assert_eq!(opening.cumulative_health_loss, 20);
    step(&mut game, Op::Start);
    step(&mut game, Op::Restart);
    let retry = game.observe().run.unwrap();
    assert_eq!(retry.health, opening.health);
    assert_eq!(retry.cumulative_health_loss, 20);
}

#[test]
fn squad_assassin_reports_only_count_the_current_attempt_in_normal_battles() {
    use run_core::simulation::observation::Menu;
    let mut g = game_with_affix(4035);
    for _ in 0..32 {
        let view = g.observe();
        let op = if let Menu::Battle(id) = view.menu {
            let input = g.battle_input(id).unwrap();
            let report = BattleReport {
                stats: Some(run_core::session::BattleStats {
                    assassin_attacks: 3,
                    ..Default::default()
                }),
                ..Default::default()
            };
            let finish = |attempt, report| Op::Finish {
                attempt,
                result: NodeResult::Win,
                progress: 100.,
                report,
                drops: vec![],
            };
            if input.kind == NodeKind::Battle {
                assert!(input.required_stats.assassin_attacks);
                assert!(
                    input
                        .opponents
                        .unwrap()
                        .members
                        .iter()
                        .any(|m| m.monster.0 == 403202801)
                );
                let before = view.run.unwrap();
                assert_eq!(input.population_limit, before.board.population_limit);
                assert_eq!(input.squad_health, before.health);
                let ActionResult::Battle(retry) = step(&mut g, Op::Restart) else {
                    panic!()
                };
                for bad in [
                    finish(id, report),
                    finish(retry.id, BattleReport::default()),
                ] {
                    assert!(g.validate_action(g.decision().0, &bad).is_err());
                    assert!(g.submit(g.decision().0, bad).is_err());
                    assert_eq!(g.observe().run.unwrap().health, before.health);
                }
                // 逐怪回执可区分仍未入场和已经退场。逆序提交，强制按出场编号核对。
                use run_core::simulation::SpawnOutcome::{Active, Exited, Pending};
                let lineup = g.battle_input(retry.id).unwrap().opponents.unwrap();
                let receipt = |assassin, report| {
                    let results: Vec<_> = lineup
                        .members
                        .iter()
                        .rev()
                        .map(|m| {
                            let outcome = if m.monster.0 == 403202801 {
                                assassin
                            } else {
                                Active { min_hp_ratio: 1. }
                            };
                            (m.id, outcome)
                        })
                        .collect();
                    g.finish_with_spawns(retry.id, NodeResult::Win, 100., report, &results)
                };
                let at = g.decision().0;
                assert!(matches!(
                    receipt(Pending, report),
                    Err(Error::InvalidDropReceipt)
                ));
                assert_eq!(g.decision().0, at);
                assert_eq!(g.observe().run.unwrap().health, before.health);
                let quiet = BattleReport {
                    stats: Some(Default::default()),
                    ..Default::default()
                };
                let corrected = receipt(Pending, quiet).unwrap();
                let entered = receipt(Exited { min_hp_ratio: 0.5 }, report).unwrap();
                let mut fork = g.fork().unwrap();
                step(&mut fork, corrected);
                step(&mut g, entered);
                let after = g.observe().run.unwrap();
                assert_eq!(
                    after.health.current + 6,
                    fork.observe().run.unwrap().health.current
                );
                assert_eq!(
                    after.cumulative_health_loss,
                    before.cumulative_health_loss + 6
                );
                return;
            }
            assert!(!input.required_stats.assassin_attacks);
            assert!(
                g.validate_action(g.decision().0, &finish(id, report))
                    .is_err()
            );
            finish(id, BattleReport::default())
        } else {
            super::observation::choose(&view)
        };
        step(&mut g, op);
    }
    panic!("missing ordinary fight");
}

fn game_with_affix(affix: u32) -> RunSession {
    (0..4096)
        .find_map(|s| {
            let mut game = RunSession::with_account(s, RunAccount::default());
            if !game.opening_affixes().contains(&affix) {
                return None;
            }
            let View::Environments { options, .. } = game.decision().1 else {
                unreachable!()
            };
            let i = options.iter().position(|id| id.number() == 135)?;
            step(&mut game, Op::Choose(i));
            game.observe()
                .run
                .unwrap()
                .affixes
                .contains(&affix)
                .then_some(game)
        })
        .expect("seed with the chosen S2 affix")
}

#[test]
fn rust_limits_the_bag_count_to_ten() {
    use run_core::simulation::observation::Menu;
    let mut game = game_with_affix(4026);
    let ActionResult::Battle(first) = step(&mut game, Op::Start) else {
        panic!()
    };
    let input = game.battle_input(first.id).unwrap();
    assert_eq!(
        (
            input.level_base_attack,
            input.level_base_hp,
            input.level_base_counter
        ),
        (5600, 16000, 4000)
    );
    assert_eq!(input.rust_stacks, 0);
    let mut branch = game.fork().unwrap();
    for (g, count, expected) in [(&mut branch, 3, 3), (&mut game, 12, 10)] {
        let contents = vec![CrystalReward::Equipment(350201); count];
        step(
            g,
            Op::Finish {
                attempt: first.id,
                result: NodeResult::Win,
                progress: 100.,
                report: Default::default(),
                drops: vec![CrystalDrop {
                    quality: CrystalQuality::Gold,
                    contents: contents.into(),
                }],
            },
        );
        let (id, _) = *g.observe().run.unwrap().inventory.crystals.last().unwrap();
        step(g, Op::OpenCrystal(id));
        let ActionResult::Battle(b) = step(g, Op::Start) else {
            panic!()
        };
        assert!(matches!(g.observe().menu, Menu::Battle(_)));
        assert_eq!(g.battle_input(b.id).unwrap().rust_stacks, expected);
    }
}

#[test]
fn financing_crisis_charges_the_displayed_price_for_thirty_manual_refreshes() {
    let mut game = audited(296, 4039);
    first_reward(&mut game, vec![CrystalReward::Coins(100)]);
    for left in (1..=30).rev() {
        let before = game.observe().run.unwrap();
        assert_eq!(before.shop.refresh_price, 3);
        assert_eq!(before.shop.financing_refreshes_left, Some(left));
        step(&mut game, Op::RefreshShop);
        assert_eq!(game.game().unwrap().run().coins(), before.coins - 3);
    }
    assert_eq!(game.observe().run.unwrap().shop.refresh_price, 2);
}

#[test]
fn growing_pains_uses_the_level_before_the_purchase() {
    let mut game = audited(246, 4018);
    first_reward(&mut game, vec![CrystalReward::Coins(250)]);
    while game.game().unwrap().run().shop_level() < 8 {
        let before = game.observe().run.unwrap();
        assert_eq!(before.shop.xp_price, ShopXpPrice::Coins(4));
        step(&mut game, Op::BuyXp);
        assert_eq!(game.game().unwrap().run().coins(), before.coins - 4);
    }
    let before = game.observe().run.unwrap();
    assert_eq!(before.shop.xp_price, ShopXpPrice::Coins(4));
    assert_eq!(before.shop.xp_coin_loss, 1);
    step(&mut game, Op::BuyXp);
    assert_eq!(game.game().unwrap().run().coins(), before.coins - 5);
}

#[test]
fn craft_previews_leave_the_roll_for_the_committed_action_and_its_fork() {
    let mut game = (0..4096)
        .find_map(|seed| {
            #[cfg(feature = "diagnostics")]
            let mut game = RunSession::with_trace(seed, true);
            #[cfg(not(feature = "diagnostics"))]
            let mut game = RunSession::new(seed);
            if !game.opening_affixes().contains(&4019) || game.companion().effect.0 == 110002 {
                return None;
            }
            let (_, View::Environments { options, .. }) = game.decision() else {
                unreachable!()
            };
            let index = options.iter().position(|id| id.number() == 135)?;
            step(&mut game, Op::Choose(index));
            game.observe()
                .actions
                .operations
                .contains(&Op::Start)
                .then_some(game)
        })
        .expect("active waste with a standard opening");
    first_reward(&mut game, vec![CrystalReward::Equipment(350201); 2]);
    let before = game.observe();
    let inventory = &before.run.as_ref().unwrap().inventory;
    assert!(inventory.craft_waste_pending);
    let mut materials = inventory
        .equipment
        .iter()
        .filter(|e| e.item.definition_id == 350201)
        .map(|e| e.item.instance_id);
    let (a, b) = (materials.next().unwrap(), materials.next().unwrap());
    assert!(
        game.submit(before.actions.step, Op::CombineInBag(a, a))
            .is_err()
    );
    let action = Op::CombineInBag(a, b);
    game.validate_action(before.actions.step, &action).unwrap();
    assert_eq!(game.observe(), before);
    let mut fork = game.fork().unwrap();
    step(&mut fork, action.clone());
    assert_eq!(game.observe(), before);
    step(&mut game, action);
    let after = game.observe().run.unwrap();
    assert!(!after.inventory.craft_waste_pending);
    assert_eq!(fork.observe().run.unwrap(), after);
    #[cfg(feature = "diagnostics")]
    {
        let trace = game.trace().unwrap().clone();
        assert_eq!(
            RunSession::replay_all(trace)
                .unwrap()
                .observe()
                .run
                .unwrap(),
            after
        );
    }
}

#[test]
fn sold_out_is_visible_but_never_legal_and_replays_at_the_same_index() {
    use run_core::simulation::observation::Goods;
    let (mut game, index) = (0..2048)
        .find_map(|seed| {
            #[cfg(feature = "diagnostics")]
            let mut game = RunSession::with_trace(seed, true);
            #[cfg(not(feature = "diagnostics"))]
            let mut game = RunSession::new(seed);
            if !game.opening_affixes().contains(&4040) {
                return None;
            }
            step(&mut game, Op::Choose(0));
            let run = game.observe().run?;
            let slot = run
                .shop
                .offers
                .iter()
                .position(|g| *g == Some(Goods::SoldOut))?;
            Some((game, slot))
        })
        .expect("a visible sold-out shop");
    let before = game.observe();
    assert!(!before.actions.operations.contains(&Op::Buy(index)));
    assert!(game.submit(before.actions.step, Op::Buy(index)).is_err());
    assert_eq!(game.observe(), before);
    let fork = game.fork().unwrap();
    assert_eq!(fork.observe().run, before.run);
    #[cfg(feature = "diagnostics")]
    {
        let trace = game.trace().unwrap().clone();
        let replay = RunSession::replay_all(trace.clone()).unwrap();
        assert_eq!(game.observe().run, replay.observe().run);
        let mut changed = trace;
        changed
            .events
            .last_mut()
            .unwrap()
            .snapshot
            .as_mut()
            .unwrap()
            .sold_out
            .clear();
        assert!(matches!(
            RunSession::replay_all(changed),
            Err(Error::ReplayMismatch { .. })
        ));
    }
}
