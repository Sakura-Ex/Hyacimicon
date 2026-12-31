use run_core::{
    Consumable, CrystalQuality as Q, CrystalReward as R, NodeResult,
    session::{ActionResult, BattleReport, BattleStart, Decision},
    simulation::{Operation as Op, RunSession, View},
};

fn open(portal: u32) -> RunSession {
    open_matching(portal, |_| true)
}
fn open_matching(portal: u32, keep: impl Fn(u32) -> bool) -> RunSession {
    for seed in 0..10000 {
        #[cfg(feature = "diagnostics")]
        let mut game = RunSession::with_trace(seed, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut game = RunSession::new(seed);
        if !keep(game.companion().effect.0) {
            continue;
        }
        let (step, View::Environments { options, .. }) = game.decision() else {
            unreachable!()
        };
        if let Some(i) = options.iter().position(|p| p.number() == portal) {
            game.submit(step, Op::Choose(i)).unwrap();
            return game;
        }
    }
    panic!()
}

fn step(game: &mut RunSession, op: Op) -> ActionResult {
    game.submit(game.decision().0, op).unwrap()
}
fn start(game: &mut RunSession, op: Op) -> BattleStart {
    let ActionResult::Battle(b) = step(game, op) else {
        panic!()
    };
    b
}
fn finish(game: &RunSession, b: &BattleStart) -> Op {
    game.finish_with_loot(b.id, NodeResult::Win, 100., BattleReport::default())
        .unwrap()
}
#[test]
fn apology_contains_one_gold_trash_bag_and_pays_on_open() {
    for effect in [106005, 106006] {
        let mut g = open_matching(135, |e| e == effect);
        let run = g.game().unwrap().run();
        let before = run.coins();
        let (id, q) = run.pending_crystals().next().unwrap();
        assert_eq!(q, Q::Gold);
        assert!(run.equipment().iter().all(|e| e.definition_id != 352201));
        step(&mut g, Op::OpenCrystal(id));
        let run = g.game().unwrap().run();
        assert_eq!(run.coins(), before + 15);
        assert_eq!(
            run.equipment()
                .iter()
                .filter(|e| e.definition_id == 352201)
                .count(),
            1
        );
        assert!(g.submit(g.decision().0, Op::OpenCrystal(id)).is_err());
    }
}
fn pending(game: &RunSession) -> Vec<Q> {
    game.game()
        .unwrap()
        .run()
        .pending_crystals()
        .map(|(_, q)| q)
        .collect()
}

#[test]
fn inferred_loot_is_repeatable_and_explicit_empty_is_empty() {
    let mut g = open(135);
    let b = start(&mut g, Op::Start);
    let mut empty = g.fork().unwrap();
    let op = finish(&g, &b);
    assert_eq!(op, finish(&g, &b));
    assert_eq!(op, finish(&empty, &b));
    let Op::Finish { drops, .. } = &op else {
        panic!()
    };
    assert!((4..=5).contains(&drops.len()));
    assert_eq!(drops[0].contents.as_ref(), [R::Coins(2)]);
    assert_eq!(drops[1].contents.as_ref(), [R::Item(Consumable::Furnace)]);
    assert!(
        drops[2..]
            .iter()
            .all(|d| d.quality == Q::Blue && matches!(&*d.contents, [R::Equipment(_)]))
    );
    let retry = start(&mut g, Op::Restart);
    assert!(
        g.finish_with_loot(b.id, NodeResult::Win, 100., BattleReport::default())
            .is_err()
    );
    let second = finish(&g, &retry);
    let Op::Finish { drops: again, .. } = &second else {
        panic!()
    };
    assert_eq!(drops, again);
    step(&mut g, second);
    assert_eq!(
        pending(&g),
        drops.iter().map(|d| d.quality).collect::<Vec<_>>()
    );
    step(
        &mut empty,
        Op::Finish {
            attempt: b.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![],
        },
    );
    assert!(pending(&empty).is_empty());
    #[cfg(feature = "diagnostics")]
    assert_eq!(
        pending(&RunSession::replay_all(g.trace().unwrap().clone()).unwrap()),
        pending(&g)
    );
}

#[test]
fn trotter_progress_changes_only_inferred_drops() {
    for id in [105, 119] {
        let mut game = open(id);
        let b = start(&mut game, Op::Start);
        let Op::Finish { drops, .. } = finish(&game, &b) else {
            panic!()
        };
        assert!((15..=16).contains(&drops.len()));
        let base = drops.len() - 11;
        let special = &drops[base..];
        assert_eq!(
            special.iter().map(|d| d.quality).collect::<Vec<_>>(),
            [
                Q::Blue,
                Q::Blue,
                Q::White,
                Q::White,
                Q::Gold,
                Q::White,
                Q::White,
                Q::Gold,
                Q::Blue,
                Q::Blue,
                Q::Rainbow
            ]
        );
        let [R::Character(role)] = *special[8].contents else {
            panic!()
        };
        assert_eq!(game.game().unwrap().run().actual_cost(role).number(), 4);
        assert!(matches!(*special[9].contents, [R::Equipment(_)]));
        for (progress, count) in [
            (9.99, 0),
            (10., 1),
            (24.99, 1),
            (25., 4),
            (45., 7),
            (70., 10),
            (99.99, 10),
            (100., 11),
        ] {
            let Op::Finish { drops: partial, .. } = game
                .finish_with_loot(b.id, NodeResult::Win, progress, BattleReport::default())
                .unwrap()
            else {
                panic!()
            };
            let normal = (progress * base as f64 / 100.).round() as usize;
            assert_eq!(&partial[..normal], &drops[..normal]);
            assert_eq!(&partial[normal..], &special[..count]);
        }
        let no_loot = game
            .finish_with_loot(b.id, NodeResult::Win, 0., BattleReport::default())
            .unwrap();
        step(&mut game, no_loot);
        assert!(pending(&game).is_empty());
    }
}

#[test]
fn refresh_rewards_wait_for_opening_and_replay_the_manual_spend() {
    let mut game = open(135);
    let b = start(&mut game, Op::Start);
    let mut op = finish(&game, &b);
    let Op::Finish { drops, .. } = &mut op else {
        unreachable!()
    };
    *drops = vec![run_core::CrystalDrop {
        quality: Q::Blue,
        contents: Box::new([R::ShopRefreshes(4)]),
    }];
    step(&mut game, op);
    let run = game.game().unwrap().run();
    assert_eq!(run.free_shop_refreshes(), 0);
    let crystal = run.pending_crystals().next().unwrap().0;
    let coins = run.coins();
    step(&mut game, Op::OpenCrystal(crystal));
    assert_eq!(game.game().unwrap().run().free_shop_refreshes(), 4);
    step(&mut game, Op::RefreshShop);
    let run = game.game().unwrap().run();
    assert_eq!(run.free_shop_refreshes(), 3);
    assert_eq!(run.coins(), coins);
    #[cfg(feature = "diagnostics")]
    assert_eq!(
        RunSession::replay_all(game.trace().unwrap().clone())
            .unwrap()
            .game()
            .unwrap()
            .run()
            .free_shop_refreshes(),
        3
    );
}

#[test]
fn tea_break_pays_one_recorded_bundle_and_replays() {
    let mut g = open_matching(135, |e| e == 102005);
    for _ in 0..40 {
        if g.legal_actions().operations.contains(&Op::TeaBreak) {
            break;
        }
        let op = match g.decision().1 {
            View::Playing(Decision::Preparation)
                if g.game().unwrap().route().current().kind
                    == run_core::route::NodeKind::Encounter =>
            {
                Op::Reveal
            }
            View::Playing(Decision::Preparation) => Op::Start,
            View::Playing(
                Decision::InvestmentSlots { .. }
                | Decision::RefreshableSupply(_)
                | Decision::Encounters { .. },
            ) => Op::Choose(0),
            _ => Op::Reveal,
        };
        if let ActionResult::Battle(b) = step(&mut g, op) {
            let op = finish(&g, &b);
            step(&mut g, op);
        }
    }
    let before = pending(&g).len();
    let mut fork = g.fork().unwrap();
    step(&mut g, Op::TeaBreak);
    step(&mut fork, Op::TeaBreak);
    let after = pending(&g);
    assert_eq!(after, pending(&fork));
    assert!(matches!(
        &after[before..],
        [
            Q::White,
            Q::White,
            Q::Blue,
            Q::Blue,
            Q::Blue,
            Q::Blue,
            Q::Blue
        ] | [
            Q::White,
            Q::Blue,
            Q::Blue,
            Q::Blue,
            Q::Blue,
            Q::Blue,
            Q::Blue,
            Q::Gold
        ]
    ));
    assert!(g.submit(g.decision().0, Op::TeaBreak).is_err());
    #[cfg(feature = "diagnostics")]
    assert_eq!(
        pending(&RunSession::replay_all(g.trace().unwrap().clone()).unwrap()),
        after
    );
}

#[test]
fn receipts_select_only_issued_drops() {
    use run_core::simulation::{DropId, DropTrigger, Error};
    let mut g = open(105);
    let b = start(&mut g, Op::Start);
    let input = g.game().unwrap().battle_input(b.id).unwrap();
    let members = input.opponents.unwrap().members;
    let rules = input.drop_rules;
    let split = rules.len() - 11;
    assert!(
        rules[..split]
            .iter()
            .all(|r| r.trigger == DropTrigger::Exit(members[0].id))
    );
    assert_ne!(members[0].id, members[1].id);
    let giant = members[1].id;
    for (r, hp) in rules[split..]
        .iter()
        .zip([90, 75, 75, 75, 55, 55, 55, 30, 30, 30])
    {
        assert_eq!(r.trigger, DropTrigger::HpAtMost(giant, hp));
    }
    assert_eq!(rules.last().unwrap().trigger, DropTrigger::Exit(giant));
    let op = |ids: &[DropId]| {
        g.finish_with_receipt(b.id, NodeResult::Win, 100., BattleReport::default(), ids)
    };
    let id = rules[split].id;
    assert_eq!(op(&[id, id]), Err(Error::InvalidDropReceipt));
    // 一次退场、同一生命档不能拆领。降到 30% 也必须经过前三档。
    assert!(split > 1);
    for bad in [
        vec![rules[0].id],
        vec![id, rules[split + 1].id],
        rules[split + 7..split + 10].iter().map(|r| r.id).collect(),
    ] {
        assert_eq!(op(&bad), Err(Error::InvalidDropReceipt));
    }
    let to_75: Vec<_> = rules[split..split + 4].iter().rev().map(|r| r.id).collect();
    assert!(matches!(op(&to_75), Ok(Op::Finish { drops, .. }) if drops.len() == 4));
    assert_eq!(op(&[DropId(u16::MAX)]), Err(Error::InvalidDropReceipt));
    assert!(matches!(op(&[]),Ok(Op::Finish{drops,..}) if drops.is_empty()));
    assert_eq!(
        op(&rules.iter().rev().map(|r| r.id).collect::<Vec<_>>()).unwrap(),
        finish(&g, &b)
    );
    let partial = op(&[id]).unwrap();
    let mut branch = g.fork().unwrap();
    step(&mut branch, partial);
    assert_eq!(pending(&branch), [Q::Blue]);
    let retry = start(&mut g, Op::Restart);
    assert_eq!(
        g.game().unwrap().battle_input(retry.id).unwrap().drop_rules,
        rules
    );
    assert!(
        g.finish_with_receipt(b.id, NodeResult::Win, 100., BattleReport::default(), &[id])
            .is_err()
    );
}

#[test]
fn one_hit_crosses_all_giant_thresholds_and_exit_drops_survive_retries() {
    use run_core::{
        opponents::SpawnId,
        simulation::{Error, SpawnOutcome::*},
    };
    let mut g = open(105);
    let start_id = start(&mut g, Op::Start).id;
    let input = g.battle_input(start_id).unwrap();
    let members = input.opponents.unwrap().members;
    let (small, giant) = (members[0].id, members[1].id);
    let partial = [(giant, Active { min_hp_ratio: 0.55 }), (small, Pending)];
    let receipt = |rows: &[_]| {
        g.finish_with_spawns(
            start_id,
            NodeResult::Win,
            100.,
            BattleReport::default(),
            rows,
        )
    };
    let bad = Err(Error::InvalidDropReceipt);
    assert_eq!(receipt(&partial[..1]), bad);
    assert_eq!(receipt(&[partial[0], partial[0]]), bad);
    assert_eq!(receipt(&[(SpawnId(u16::MAX), Pending), partial[0]]), bad);
    for hp in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
        assert_eq!(
            receipt(&[(small, Exited { min_hp_ratio: hp }), partial[0]]),
            bad
        );
    }
    let expected = |ids: &[_]| {
        g.finish_with_receipt(
            start_id,
            NodeResult::Win,
            100.,
            BattleReport::default(),
            ids,
        )
        .unwrap()
    };
    let split = input.drop_rules.len() - 11;
    let ids: Vec<_> = input.drop_rules.iter().map(|r| r.id).collect();
    assert_eq!(receipt(&partial).unwrap(), expected(&ids[split..split + 7]));
    assert_eq!(
        receipt(&[(small, Pending), (giant, Pending)]).unwrap(),
        expected(&[])
    );
    assert_eq!(
        receipt(&[(small, Exited { min_hp_ratio: 0.7 }), (giant, Pending)]).unwrap(),
        expected(&ids[..split])
    );
    let all = receipt(&[(giant, Defeated), (small, Defeated)]).unwrap();
    assert_eq!(all, expected(&ids));
    assert_eq!(
        receipt(&[(giant, Exited { min_hp_ratio: 0.30 }), (small, Defeated)]).unwrap(),
        all
    );
    let mut branch = g.fork().unwrap();
    let retry = start(&mut g, Op::Restart);
    assert!(
        g.finish_with_spawns(
            start_id,
            NodeResult::Win,
            100.,
            BattleReport::default(),
            &partial
        )
        .is_err()
    );
    let op = g
        .finish_with_spawns(
            retry.id,
            NodeResult::Win,
            100.,
            BattleReport::default(),
            &partial,
        )
        .unwrap();
    step(&mut g, op);
    step(&mut branch, all);
    assert_eq!(pending(&g).len(), 7);
    assert_eq!(pending(&branch).len(), ids.len());
}

#[test]
fn protection_is_consumed_only_by_valid_final_loss() {
    let mut g = open_matching(135, |e| e == 102001);
    let mut b = start(&mut g, Op::Start);
    let rejected = g
        .finish_with_loot(b.id, NodeResult::Loss, 101., BattleReport::default())
        .unwrap();
    assert!(g.submit(g.decision().0, rejected).is_err());
    b = start(&mut g, Op::Restart);
    let op = g
        .finish_with_loot(b.id, NodeResult::Loss, 0., BattleReport::default())
        .unwrap();
    let mut branch = g.fork().unwrap();
    let win = finish(&branch, &b);
    let ActionResult::Settlement(protected) = step(&mut g, op) else {
        panic!()
    };
    let ActionResult::Settlement(expected) = step(&mut branch, win) else {
        panic!()
    };
    assert_eq!(protected, expected);
    // 进入第二关后首次失败保护已经被消耗。没有实际退场或血量触发时不补发奖励。
    assert!(pending(&g).is_empty());
    let b = start(&mut g, Op::Start);
    let op = g
        .finish_with_loot(b.id, NodeResult::Loss, 0., BattleReport::default())
        .unwrap();
    step(&mut g, op);
    assert!(pending(&g).is_empty());
}

#[test]
fn fantastic_animals_kill_is_separate_from_the_reward_wave() {
    use run_core::simulation::{DropTrigger, Error, RunAccount};
    let account = RunAccount {
        fantastic_animals: true,
        ..RunAccount::STANDARD
    };
    for seed in 0..10000 {
        #[cfg(feature = "diagnostics")]
        let mut game = RunSession::with_account_trace(seed, account, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut game = RunSession::with_account(seed, account);
        let View::Environments { options, .. } = game.decision().1 else {
            unreachable!()
        };
        let Some(i) = options.iter().position(|o| o.number() == 135) else {
            continue;
        };
        step(&mut game, Op::Choose(i));
        let first = start(&mut game, Op::Start);
        let input = game.game().unwrap().battle_input(first.id).unwrap();
        let group = input.opponents.unwrap();
        let Some(extra) = group.bonus_trotter else {
            continue;
        };
        assert_eq!(group.members.len(), 2);
        let split = input
            .drop_rules
            .partition_point(|r| r.trigger != DropTrigger::Defeat(extra));
        let (normal, bonus) = input.drop_rules.split_at(split);
        assert!((1..=2).contains(&bonus.len()));
        let mut plain = RunSession::new(seed);
        step(&mut plain, Op::Choose(i));
        let b = start(&mut plain, Op::Start);
        let base = plain.game().unwrap().battle_input(b.id).unwrap();
        assert_eq!(base.drop_rules, normal);
        assert_eq!(base.opponents.unwrap().members, group.members[..1]);
        let retry = start(&mut game, Op::Restart);
        assert_eq!(
            game.game()
                .unwrap()
                .battle_input(retry.id)
                .unwrap()
                .drop_rules,
            input.drop_rules
        );
        step(&mut game, Op::Pause);
        let reentry = start(&mut game, Op::Reenter);
        let next = game.game().unwrap().battle_input(reentry.id).unwrap();
        assert_eq!(next.opponents, Some(group));
        assert_ne!(first.seed, reentry.seed);
        assert_eq!(next.drop_rules, input.drop_rules);
        let bonus: Vec<_> = next
            .drop_rules
            .iter()
            .filter(|r| r.trigger == DropTrigger::Defeat(extra))
            .collect();
        if bonus.len() != 2 {
            continue;
        }
        assert_eq!(bonus[0].quality, bonus[1].quality);
        assert_ne!(bonus[0].quality, Q::Rainbow);
        let ids = [bonus[0].id, bonus[1].id];
        let receipt = |ids: &[_]| {
            game.finish_with_receipt(
                reentry.id,
                NodeResult::Win,
                100.,
                BattleReport::default(),
                ids,
            )
        };
        assert_eq!(receipt(&[ids[0], ids[0]]), Err(Error::InvalidDropReceipt));
        assert_eq!(receipt(&ids[..1]), Err(Error::InvalidDropReceipt));
        let with_kills = |kills| {
            game.finish_with_receipt(
                reentry.id,
                NodeResult::Win,
                100.,
                BattleReport {
                    stats: Some(run_core::session::BattleStats {
                        kills,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                &ids,
            )
        };
        assert_eq!(with_kills(0), Err(Error::InvalidDropReceipt));
        assert!(with_kills(1).is_ok());
        let mut escaped = game.fork().unwrap();
        let before = pending(&game);
        step(&mut escaped, receipt(&[]).unwrap());
        assert_eq!(pending(&escaped), before);
        let op = receipt(&ids).unwrap();
        use run_core::simulation::SpawnOutcome::{Defeated, Exited, Pending};
        let from_events = |outcome| {
            let events: Vec<_> = next
                .opponents
                .as_ref()
                .unwrap()
                .members
                .iter()
                .map(|m| (m.id, if m.id == extra { outcome } else { Pending }))
                .collect();
            game.finish_with_spawns(
                reentry.id,
                NodeResult::Win,
                100.,
                BattleReport::default(),
                &events,
            )
            .unwrap()
        };
        assert_eq!(
            from_events(Exited { min_hp_ratio: 0.10 }),
            receipt(&[]).unwrap()
        );
        assert_eq!(from_events(Defeated), op);
        step(&mut game, op);
        let mut expected = before;
        expected.extend(bonus.iter().map(|r| r.quality));
        assert_eq!(pending(&game), expected);
        #[cfg(feature = "diagnostics")]
        assert_eq!(
            pending(&RunSession::replay_all(game.trace().unwrap().clone()).unwrap()),
            expected
        );
        return;
    }
    panic!("sample lacks a dual-drop bonus trotter");
}
