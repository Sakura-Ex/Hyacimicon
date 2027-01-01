use super::*;

#[test]
fn kill_drop_rolls_belong_to_the_last_signed_attempt() {
    use crate::{
        route::{
            NodeResult, RouteProgress,
            session::{BattleReport, MatchSession},
        },
        simulation::SpawnOutcome,
    };
    let play = |reenter: Option<u64>, retry: bool, fill: usize| {
        let mut run = crate::simulation::s2_fixture();
        crate::tests::place_front(&mut run);
        // 固定一项命中，另一项按概率独立判定，检查每次追加击败时前缀不变。
        Arc::make_mut(&mut run.effects.bindings)
            .triggers
            .kill_drop
            .extend([100, 35]);
        let mut route = RouteProgress::default();
        route.opponents = Some(Arc::new(crate::opponents::Plan::draw(false, |_| 0)));
        let mut game = MatchSession::new(run, route).unwrap();
        let first = game.start_battle(|| 42).unwrap();
        assert!(first.required_stats.kills);
        let mut last = first.id;
        if retry {
            last = game.restart_battle().unwrap().id;
        }
        if let Some(seed) = reenter {
            game.leave_battle().unwrap();
            last = game.reenter_battle(|| seed).unwrap().id;
        }
        let input = game.battle_input(last).unwrap();
        let mut enemies: Vec<_> = input
            .opponents
            .as_ref()
            .unwrap()
            .members
            .iter()
            .map(|m| (m.id, SpawnOutcome::Pending))
            .collect();
        let mut seen = Vec::new();
        for i in 0..enemies.len() {
            enemies[i].1 = SpawnOutcome::Exited { min_hp_ratio: 0.25 };
            assert_eq!(input.crystal_snapshot(&enemies).unwrap().investment, seen);
            enemies[i].1 = SpawnOutcome::Defeated;
            let now = input.crystal_snapshot(&enemies).unwrap();
            assert_eq!(input.crystal_snapshot(&enemies).unwrap(), now);
            assert!(now.investment.starts_with(&seen));
            assert!(now.investment.len() > seen.len());
            assert!(
                now.investment[seen.len()..]
                    .iter()
                    .all(|d| usize::from(d.kill) == i + 1)
            );
            seen = now.investment;
        }
        let before = game.run().crystals.pending().len();
        assert_eq!(game.run().crystals.pending_loot(), 0);
        let report = |kills| BattleReport {
            stats: Some(BattleStats {
                kills,
                ..Default::default()
            }),
            ..Default::default()
        };
        let count = enemies.len() as u16;
        assert!(
            game.finish_battle_with_report(
                last,
                NodeResult::Win,
                100.,
                report(count + 1),
                &mut vec![],
                |_| 0
            )
            .is_err()
        );
        assert_eq!(game.run().crystals.pending().len(), before);
        let mut branch = game.clone();
        branch
            .finish_battle_with_report(last, NodeResult::Loss, 0., report(0), &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(branch.run().crystals.pending().len(), before);
        game.finish_battle_with_report(
            last,
            NodeResult::Loss,
            75.,
            report(count),
            &mut vec![],
            |n| fill % n,
        )
        .unwrap();
        let actual: Vec<_> = game
            .run()
            .crystals
            .pending()
            .skip(before)
            .map(|(_, q)| q)
            .collect();
        assert_eq!(actual, seen.iter().map(|d| d.quality).collect::<Vec<_>>());
        assert_eq!(game.run().crystals.pending_loot(), 0);
        seen
    };
    let first = play(None, false, 0);
    assert_eq!(play(None, true, 99), first);
    assert_eq!(play(Some(42), false, 41), first);
    assert!((0..16).any(|seed| play(Some(seed), false, 0) != first));
}
