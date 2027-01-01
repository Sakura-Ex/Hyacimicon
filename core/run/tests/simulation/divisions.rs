use super::*;
use run_core::{Difficulty, items::Consumable, route::NodeId, simulation::observation::Menu};

fn open(level: u8) -> RunSession {
    let mut g = RunSession::with_account(485, RunAccount::default());
    step(
        &mut g,
        Op::SetDifficulty(Difficulty::try_from(level).unwrap().stage(1).unwrap()),
    );
    let View::Environments { options, .. } = g.decision().1 else {
        unreachable!()
    };
    let index = options.iter().position(|id| id.number() == 135).unwrap();
    step(&mut g, Op::Choose(index));
    g
}

#[test]
fn starting_wrench_and_health_follow_the_confirmed_difficulty() {
    for level in 0..=8 {
        assert_eq!(
            Difficulty::try_from(level).unwrap().revival_penalty(),
            if level < 3 { 15 } else { 35 }
        );
        let mut g = open(level);
        let before = g.observe().run.unwrap();
        let count = before
            .inventory
            .consumables
            .iter()
            .filter(|item| item.kind == Consumable::PrecisionWrench)
            .count();
        assert_eq!(
            (count, before.inventory.removal_wrench_uses),
            if level < 6 { (1, 0) } else { (0, 1) },
            "A{level}"
        );
        let loss = u32::from(before.affixes.contains(&4020)) * 20;
        assert_eq!(
            before.health.current,
            if level < 5 { 100 } else { 80 } - loss
        );
        assert_eq!(before.cumulative_health_loss, loss);
        assert_eq!(before.health.maximum, 100);
        step(&mut g, Op::Start);
        step(&mut g, Op::Restart);
        let after = g.observe().run.unwrap();
        assert_eq!(before.health, after.health);
        assert_eq!(before.inventory, after.inventory);
    }
}

#[test]
fn encounter_progress_applies_to_estimates_and_receipts_even_on_a_loss() {
    use run_core::simulation::DropTrigger;
    for level in [2, 3, 4, 5] {
        let mut g = open(level);
        let mut checked = false;
        for _ in 0..60 {
            let view = g.observe();
            let op = if let Menu::Battle(id) = view.menu {
                let input = g.battle_input(id).unwrap();
                assert_eq!(input.stage, g.difficulty_stage());
                if input.kind == NodeKind::Encounter {
                    let min = if level >= 4 { 25 } else { 0 };
                    let drop = input.drop_rules.first().unwrap();
                    assert_eq!(drop.trigger, DropTrigger::ProgressAtLeast(min));
                    for p in [0., 24.99, 25., 99.] {
                        let earned = p >= f64::from(min);
                        let Op::Finish { drops, .. } = g
                            .finish_with_loot(id, NodeResult::Loss, p, BattleReport::default())
                            .unwrap()
                        else {
                            unreachable!()
                        };
                        assert_eq!(!drops.is_empty(), earned);
                        let actual = g.finish_with_receipt(
                            id,
                            NodeResult::Loss,
                            p,
                            BattleReport::default(),
                            &[drop.id],
                        );
                        if earned {
                            assert!(
                                matches!(actual.unwrap(),Op::Finish{drops:from_receipt,..} if from_receipt==drops)
                            );
                        } else {
                            assert_eq!(actual, Err(Error::InvalidDropReceipt));
                        }
                    }
                    checked = true;
                    break;
                }
                Op::Finish {
                    attempt: id,
                    result: NodeResult::Win,
                    progress: 100.,
                    report: BattleReport {
                        stats: Some(Default::default()),
                        ..Default::default()
                    },
                    drops: vec![],
                }
            } else {
                super::observation::choose(&view)
            };
            step(&mut g, op);
        }
        assert!(checked);
    }
}

#[test]
fn early_ranks_have_an_ordinary_fight_and_a0_keeps_one_star_in_the_second_plane() {
    for level in 0..=2 {
        let mut g = open(level);
        let mut first = false;
        let mut second = false;
        for _ in 0..90 {
            let view = g.observe();
            let node = view.run.as_ref().unwrap().node;
            let op = if let Menu::Battle(id) = view.menu {
                let input = g.battle_input(id).unwrap();
                if node == NodeId(1, 7) {
                    first = true;
                    assert_eq!(
                        input.kind,
                        if level >= 2 {
                            NodeKind::Encounter
                        } else {
                            NodeKind::Battle
                        }
                    );
                    assert_eq!(input.encounter_difficulty.is_some(), level >= 2);
                }
                if node == NodeId(2, 1) {
                    second = true;
                    assert!(
                        input
                            .opponents
                            .unwrap()
                            .members
                            .iter()
                            .all(|m| m.stars == if level == 0 { 1 } else { 2 })
                    );
                    break;
                }
                Op::Finish {
                    attempt: id,
                    result: NodeResult::Win,
                    progress: 100.,
                    report: BattleReport {
                        stats: Some(Default::default()),
                        ..Default::default()
                    },
                    drops: vec![],
                }
            } else {
                super::observation::choose(&view)
            };
            step(&mut g, op);
        }
        assert!(first && second);
    }
}
