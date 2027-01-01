use super::*;
use crate::route::EnvironmentRoute;
use crate::route::session::{Offer, Reroll};
use EncounterPool::*;

fn game(index: usize, environment: EnvironmentRoute, front: bool) -> DecisionSession {
    let mut run = state();
    if front {
        place_front(&mut run)
    }
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    let route = RouteProgress {
        index,
        environment,
        ..Default::default()
    };
    MatchSession::new(run, route).unwrap().into_decisions(|_| 0)
}

fn offer(options: [u8; 2], pool: EncounterPool, refreshable: bool) -> Action<'static> {
    Action::Offer(Offer::Encounters {
        options,
        pool,
        refreshable,
    })
}

fn rejected(game: &mut DecisionSession, action: Action<'_>, expected: ActionError) {
    let (id, _) = game.decision();
    assert_eq!(game.step(id, action, |_| panic!()).unwrap_err(), expected);
    assert_eq!(game.decision().0, id);
}

fn battle(game: &mut DecisionSession, action: Action<'_>) -> BattleStart {
    let ActionResult::Battle(battle) = submit(game, action) else {
        panic!()
    };
    battle
}

#[test]
fn encounter_gate_keeps_preparation_and_respects_the_actual_route() {
    let mut empty = game(6, EnvironmentRoute::Standard, false);
    rejected(
        &mut empty,
        offer([1, 2], Standard, true),
        ActionError::Start(StartBattleError::EmptyFront),
    );
    assert_eq!(empty.decision().1, Decision::Preparation);
    let mut ordinary = game(16, EnvironmentRoute::Standard, true);
    rejected(
        &mut ordinary,
        offer([1, 3], Standard, true),
        ActionError::UnexpectedAction,
    );
    let mut converted = game(16, EnvironmentRoute::ThirdPlaneEncounters, true);
    for pair in [[1, 1], [0, 3], [1, 5], [3, 1], [1, 2], [1, 4]] {
        rejected(
            &mut converted,
            offer(pair, Standard, true),
            ActionError::InvalidEncounter,
        );
    }
    submit(&mut converted, offer([1, 3], Standard, true));
    rejected(
        &mut converted,
        Action::Reroll(Reroll::Encounters([1, 2])),
        ActionError::InvalidEncounter,
    );
    submit(&mut converted, Action::Reroll(Reroll::Encounters([2, 3])));
    rejected(
        &mut converted,
        Action::Reroll(Reroll::Encounters([1, 3])),
        ActionError::RefreshUnavailable,
    );
    let chosen = battle(
        &mut converted,
        Action::ChooseEncounter { index: 0, seed: 1 },
    );
    assert_eq!(chosen.encounter_difficulty, Some(2));
    submit(&mut converted, win(chosen.id, &mut vec![]));
    assert!(matches!(
        converted.decision().1,
        Decision::NeedInvestments { plane: 3, .. }
    ));
}

#[test]
fn signed_investment_drops_survive_the_end_of_a_run_and_ignore_encounter_multipliers() {
    use crate::{
        effect::{Effect, Modifier, Trigger},
        route::{
            RouteStage,
            session::{BattleReport, BattleStats},
        },
        simulation::{SpawnOutcome, s2_fixture},
    };
    for (index, hp, expected_base, finished) in
        [(6, 100, 2, false), (22, 100, 1, true), (3, 1, 1, true)]
    {
        let mut run = s2_fixture();
        place_front(&mut run);
        run.set_health(Health {
            current: hp,
            maximum: 100,
        });
        run.bind_effects(
            crate::effect::EffectSource::Equipment(42),
            &[
                Effect::On(Trigger::KillDrop(100)),
                Effect::Modify(Modifier::EncounterRewards(2)),
            ],
        );
        let mut route = RouteProgress {
            index,
            opponents: Some(std::sync::Arc::new(crate::opponents::Plan::draw(
                false,
                |_| 0,
            ))),
            ..Default::default()
        };
        route.sync_version(&run);
        let mut game = MatchSession::new(run, route).unwrap();
        let start = game.start_branch((index == 6).then_some(1), || 4).unwrap();
        let input = game.battle_input(start.id).unwrap();
        let mut outcomes: Vec<_> = input
            .opponents
            .as_ref()
            .unwrap()
            .members
            .iter()
            .map(|m| (m.id, SpawnOutcome::Pending))
            .collect();
        outcomes[0].1 = SpawnOutcome::Defeated;
        let snapshot = input.crystal_snapshot(&outcomes).unwrap();
        assert_eq!(snapshot.investment.len(), 1);
        let mut drops = vec![CrystalDrop {
            quality: CrystalQuality::Rainbow,
            contents: Box::new([CrystalReward::Coins(1)]),
        }];
        let report = BattleReport {
            stats: Some(BattleStats {
                kills: 1,
                ..Default::default()
            }),
            ..Default::default()
        };
        let (result, progress) = if hp == 1 {
            (NodeResult::Loss, 10.)
        } else {
            (NodeResult::Win, 100.)
        };
        game.finish_battle_with_report(start.id, result, progress, report, &mut drops, |_| 0)
            .unwrap();
        assert_eq!(game.route().stage() == RouteStage::Finished, finished);
        assert_eq!(game.run().health().current == 0, hp == 1);
        let inventory: Vec<_> = game.run().crystals.pending().map(|(_, q)| q).collect();
        assert_eq!(
            inventory
                .iter()
                .filter(|q| **q == CrystalQuality::Rainbow)
                .count(),
            expected_base
        );
        assert_eq!(
            inventory
                .iter()
                .filter(|q| **q == snapshot.investment[0].quality)
                .count(),
            1
        );
        assert_eq!(game.run().crystals.pending_loot(), 0);
    }
}

#[test]
fn encounter_bonus_follows_division_and_chosen_grade() {
    use crate::Difficulty;
    for (division, expected) in [
        (Difficulty::A0, [0, 0, 0, 0]),
        (Difficulty::A1, [0, 0, 0, 0]),
        (Difficulty::A2, [0, 5, 10, 20]),
        (Difficulty::A3, [0, 5, 10, 20]),
        (Difficulty::A4, [0, 10, 20, 30]),
        (Difficulty::A8, [0, 10, 20, 30]),
    ] {
        for (i, bonus) in expected.into_iter().enumerate() {
            let mut g = game(6, EnvironmentRoute::Standard, true);
            assert!(g.session.run.set_difficulty(division));
            // 额外的奖励档位不能强化敌人，四档奖励可升到五档。
            g.session.run.bind_effects(
                crate::effect::EffectSource::Equipment(42),
                &[crate::effect::Effect::Modify(
                    crate::effect::Modifier::EncounterRewardLevel(1),
                )],
            );
            let pair = if i < 2 { [1, 2] } else { [3, 4] };
            submit(&mut g, offer(pair, AllFour, false));
            let start = battle(
                &mut g,
                Action::ChooseEncounter {
                    index: i % 2,
                    seed: 4,
                },
            );
            assert_eq!(start.encounter_reward_level, Some(pair[i % 2] + 1));
            assert_eq!(start.enemy_difficulty_delta, bonus);
            assert_eq!(
                start.enemy_difficulty,
                start.base_enemy_difficulty + bonus as u64
            );
        }
    }
}

#[test]
fn encounter_uses_the_two_remaining_difficulties_and_survives_a_restart() {
    let mut main = game(20, EnvironmentRoute::Standard, true);
    submit(&mut main, Action::EnemyDifficulty(Some(42)));
    submit(&mut main, offer([1, 4], AllFour, true));
    let old = main.decision().0;
    rejected(
        &mut main,
        Action::Start { seed: 5 },
        ActionError::UnexpectedAction,
    );
    rejected(
        &mut main,
        Action::ReturnToPreparation,
        ActionError::UnexpectedAction,
    );
    rejected(
        &mut main,
        Action::Reroll(Reroll::Encounters([1, 3])),
        ActionError::InvalidEncounter,
    );
    let mut fork = main.clone();
    submit(&mut main, Action::Reroll(Reroll::Encounters([2, 3])));
    assert_eq!(
        main.step(
            old,
            Action::ChooseEncounter { index: 0, seed: 4 },
            |_| panic!()
        )
        .unwrap_err(),
        ActionError::StaleDecision
    );
    rejected(
        &mut main,
        Action::ChooseEncounter { index: 2, seed: 4 },
        ActionError::InvalidChoice,
    );
    assert_eq!(
        main.decision().1,
        Decision::Encounters {
            options: [2, 3],
            pool: AllFour,
            refresh_available: false
        }
    );
    assert_eq!(
        fork.decision().1,
        Decision::Encounters {
            options: [1, 4],
            pool: AllFour,
            refresh_available: true
        }
    );
    assert_eq!(
        battle(&mut fork, Action::ChooseEncounter { index: 1, seed: 4 }).encounter_difficulty,
        Some(4)
    );
    let first = battle(&mut main, Action::ChooseEncounter { index: 1, seed: 4 });
    assert_eq!(
        (first.encounter_difficulty, first.base_enemy_difficulty),
        (Some(3), 42)
    );
    let second = battle(&mut main, Action::Restart);
    assert_eq!((second.encounter_difficulty, second.seed), (Some(3), 4));
    submit(&mut main, Action::Pause);
    let last = battle(&mut main, Action::Reenter { seed: 19 });
    assert_eq!((last.encounter_difficulty, last.seed), (Some(3), 19));
    for start in [&first, &second, &last] {
        assert_eq!(start.enemy_difficulty, 62);
        assert_eq!(start.enemy_difficulty_delta, 20);
    }
    submit(&mut main, win(last.id, &mut vec![]));
    assert_eq!(main.session().route().current().id, "3-6");
    let next = battle(&mut main, Action::Start { seed: 8 });
    assert_eq!(next.encounter_difficulty, None);
    assert_eq!(next.enemy_difficulty_delta, 0);
}

#[test]
fn ordinary_encounter_offers_allow_plane_two_and_confirmed_unlocks() {
    assert_eq!(
        Standard.pairs(3, None).collect::<Vec<_>>(),
        [[1, 3], [2, 3]]
    );
    assert_eq!(RiskHedge.pairs(3, Some([1, 4])).count(), 6);
    assert_eq!(AllFour.pairs(0, None).count(), 0);
    assert_eq!(AllFour.pairs(3, Some([2, 2])).count(), 0);
    for pair in AllFour.pairs(3, None) {
        let mut replacements = AllFour.pairs(3, Some(pair));
        let other = replacements.next().unwrap();
        assert!(other.iter().all(|d| !pair.contains(d)));
        assert_eq!(replacements.next(), None);
    }
    let mut second = game(13, EnvironmentRoute::Standard, true);
    submit(&mut second, offer([2, 3], Standard, false));
    rejected(
        &mut second,
        Action::Reroll(Reroll::Encounters([1, 3])),
        ActionError::RefreshUnavailable,
    );
    assert_eq!(
        battle(&mut second, Action::ChooseEncounter { index: 0, seed: 11 }).encounter_difficulty,
        Some(2)
    );
}
