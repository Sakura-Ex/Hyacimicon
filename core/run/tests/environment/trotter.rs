use super::*;
use run_core::{
    environment::{TrotterEncounter, TrotterTheme},
    items::{CrystalDrop, CrystalReward, GrantedCrystalReward},
    route::NodeKind,
    traits::TraitKind,
};

fn coin(amount: u32) -> CrystalDrop {
    CrystalDrop {
        quality: CrystalQuality::Blue,
        contents: [CrystalReward::Coins(amount)].into(),
    }
}

fn collect(game: &mut MatchSession, amounts: &[u32]) {
    let pending: Vec<_> = game.run().crystals().pending().collect();
    assert_eq!(pending.len(), amounts.len());
    let before = game.run().economy().coins();
    for ((crystal, quality), &amount) in pending.into_iter().zip(amounts) {
        assert_eq!(quality, CrystalQuality::Blue);
        assert_eq!(
            &*game.open_crystal(crystal).unwrap(),
            &[GrantedCrystalReward::Coins(amount)]
        );
        assert_eq!(game.open_crystal(crystal), None);
    }
    assert_eq!(
        game.run().economy().coins(),
        before + amounts.iter().sum::<u32>()
    );
}

#[test]
fn only_reward_battles_use_the_selected_theme_and_their_own_drops() {
    use TrotterTheme::*;
    for (portal, theme) in [(105, Normal), (119, Super)] {
        let mut game = start(portal, &Default::default());
        let mut rewards = vec![];
        while game.route().stage() != RouteStage::Finished {
            let node = game.route().current();
            let encounter = game.route().trotter_encounter();
            if node.kind != NodeKind::Reward {
                assert_eq!(encounter, None);
                advance(&mut game);
                continue;
            }
            let encounter = encounter.unwrap();
            assert_eq!(encounter.theme, theme);
            rewards.push((node.id, encounter.parameter));
            let before = game.run().economy().coins();
            let streak = game.run().win_streak();
            let battle = game.start_battle(|| 42).unwrap();
            assert_eq!(game.route().trotter_encounter(), Some(encounter));
            // 两组独立的合成掉落，分别由外层根据本场主题提供。
            let observed: &[u32] = match encounter.theme {
                Normal => &[7],
                Super => &[4, 5],
            };
            let mut drops = observed.iter().copied().map(coin).collect();
            let (settled, _) = game
                .finish_battle(battle.id, NodeResult::Win, 60., &mut drops, |_| 0)
                .unwrap();
            assert!(drops.is_empty());
            assert_eq!(settled.shop_xp, 2);
            assert_eq!(settled.gold.streak_after, streak);
            assert_eq!(game.run().economy().coins(), before + settled.gold.total());
            collect(&mut game, observed);
        }
        assert_eq!(
            rewards,
            [
                ("1-1", 900),
                ("1-2", 901),
                ("1-8", 902),
                ("2-6", 903),
                ("3-6", 904)
            ]
        );
        assert_eq!(game.route().entered_nodes(), 20);
        assert_eq!(game.route().trotter_encounter(), None);
    }
    assert_eq!(
        start(138, &Default::default()).route().trotter_encounter(),
        None
    );
}

#[test]
fn only_the_final_attempt_pays_and_progress_does_not_determine_drops() {
    use FinishNodeError::*;
    let mut op = opening();
    let catalog = std::sync::Arc::get_mut(&mut op.catalog).unwrap();
    let wish = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    for &(ch, _) in &op.lineup[..3] {
        catalog.set_innate_traits(ch, [wish]);
    }
    let input = EnvironmentInputs {
        blue_ocean_result: Some(119),
        ..Default::default()
    };
    let mut selection = EnvironmentSelection::new(91, 2, [113, 105, 119]).unwrap();
    let (mut run, route) = selection.choose(action(0, 0), &op, &input, |_| 0).unwrap();
    assert!(run.enable_wish(wish, Default::default()));
    let mut game = MatchSession::new(run, route).unwrap();
    let expected = Some(TrotterEncounter {
        theme: TrotterTheme::Super,
        parameter: 900,
    });
    assert_eq!(game.route().trotter_encounter(), expected);
    let old = game.start_battle(|| 11).unwrap();
    let retry = game.restart_battle().unwrap();
    assert_eq!(game.route().trotter_encounter(), expected);
    game.leave_battle().unwrap();
    assert_eq!(game.route().trotter_encounter(), expected);
    let current = game.reenter_battle(|| 22).unwrap();
    assert_eq!(game.route().trotter_encounter(), expected);
    let mut unused = vec![coin(99)];
    for (attempt, progress, error) in [
        (&old, 100., StaleAttempt),
        (&retry, 60., StaleAttempt),
        (&current, f64::NAN, InvalidProgress),
    ] {
        assert_eq!(
            game.finish_battle(
                attempt.id,
                NodeResult::Win,
                progress,
                &mut unused,
                |_| unreachable!()
            ),
            Err(error)
        );
        assert_eq!(unused, [coin(99)]);
        assert_eq!(game.run().crystals().pending().len(), 0);
        assert_eq!(game.run().economy().coins(), 9);
        assert_eq!(game.run().traits().wish_progress().unwrap().points, 0);
    }
    for observed in [&[2, 3][..], &[20], &[]] {
        let mut branch = game.clone();
        let mut drops = observed.iter().copied().map(coin).collect();
        branch
            .finish_battle(current.id, NodeResult::Win, 60., &mut drops, |_| 0)
            .unwrap();
        assert!(drops.is_empty());
        assert_eq!(branch.run().traits().wish_progress().unwrap().points, 3);
        assert_eq!(
            branch.finish_battle(
                current.id,
                NodeResult::Win,
                60.,
                &mut unused,
                |_| unreachable!()
            ),
            Err(StaleAttempt)
        );
        assert_eq!(unused, [coin(99)]);
        assert_eq!(branch.route().current().id, "1-2");
        collect(&mut branch, observed);
    }
}

#[test]
fn tea_break_replaces_one_eligible_reward_battle_with_its_own_drops() {
    for (portal, target) in [(105, "1-8"), (119, "2-6"), (105, "3-6")] {
        let mut game = start(portal, &Default::default());
        let mut tea = vec![coin(8)];
        while game.route().current().id != target {
            if matches!(game.route().current().id, "1-1" | "1-2") {
                assert_eq!(
                    game.claim_tea_break(&mut tea, |_| unreachable!()),
                    Err(FinishNodeError::InvalidOutcome)
                );
                assert_eq!(tea, [coin(8)]);
            }
            advance(&mut game);
        }
        assert!(game.route().trotter_encounter().is_some());
        let (settled, _) = game.claim_tea_break(&mut tea, |_| 0).unwrap();
        assert_eq!(settled.shop_xp, 0);
        assert!(tea.is_empty());
        assert_eq!(game.route().current().kind, NodeKind::Boss);
        assert_eq!(game.route().trotter_encounter(), None);
        collect(&mut game, &[8]);
        while game.route().stage() != RouteStage::Finished {
            if game.route().trotter_encounter().is_some() {
                let mut repeated = vec![coin(12)];
                assert_eq!(
                    game.claim_tea_break(&mut repeated, |_| unreachable!()),
                    Err(FinishNodeError::InvalidOutcome)
                );
                assert_eq!(repeated, [coin(12)]);
            }
            advance(&mut game);
        }
        assert_eq!(game.run().crystals().pending().len(), 0);
    }
}
