use super::*;
use run_core::{
    environment::ContractDraws,
    items::{CrystalReward, EquipmentKind, EquipmentLocation},
    traits::TraitKind,
};

const GUARD: u32 = 355201102;

fn setup(bound: bool) -> (StandardOpening, EnvironmentInputs) {
    let mut catalog =
        CharacterCatalog::new([4, 2, 1, 1, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let roles = [
        100402, 111202, 120402, 150302, 110502, 121102, 120802, 130402,
    ];
    if bound {
        catalog.bind_s2_roles(&roles).unwrap();
    }
    // 100402 与 150302 都是一费。伪造相同的本地羁绊不能改变赛季角色身份。
    let local = catalog.define_trait(TraitKind::Style, [2]);
    for i in [0, 3] {
        catalog.set_innate_traits(catalog.character_id(1, i), [local]);
    }
    let recruits = [(3, 0), (4, 0), (1, 3)].map(|(cost, i)| catalog.character_id(cost, i));
    let start = StandardOpening {
        lineup: [
            (catalog.character_id(1, 0), Position::Field(0)),
            (catalog.character_id(1, 1), Position::Field(1)),
            (catalog.character_id(2, 0), Position::Field(2)),
            (catalog.character_id(2, 1), Position::Bench(0)),
        ],
        catalog: catalog.into(),
        ..opening()
    };
    let input = EnvironmentInputs {
        contract: Some(ContractDraws {
            emblem: GUARD,
            boss_recruits: recruits,
        }),
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(vec![], vec![], vec![], vec![GUARD, 355101102], [51, 52]),
            Default::default(),
        )
        .into(),
        ..Default::default()
    };
    (start, input)
}

#[test]
fn contract_checks_the_entire_replay_before_consuming_the_choice_or_dealing() {
    use EnvironmentError::*;
    let (start, mut input) = setup(true);
    let valid = input.contract.unwrap();
    let mut selection = EnvironmentSelection::new(91, 2, [118, 113, 109]).unwrap();
    let before = *selection.options().unwrap();
    let mut reject = |op: &StandardOpening, params: &EnvironmentInputs, error| {
        assert_eq!(
            selection
                .choose(action(0, 0), op, params, |_| unreachable!())
                .unwrap_err(),
            error
        );
        assert_eq!(selection.options(), Some(&before));
        assert_eq!(selection.revision(), 0);
    };
    reject(
        &start,
        &Default::default(),
        Missing(RequiredInput::ContractDraws),
    );
    reject(&setup(false).0, &input, Missing(RequiredInput::S2Roles));
    let missing = EnvironmentInputs {
        contract: Some(valid),
        ..Default::default()
    };
    reject(
        &start,
        &missing,
        Missing(RequiredInput::Equipment {
            definition: GUARD,
            expected: EquipmentKind::StarEmblem,
        }),
    );
    input.contract.as_mut().unwrap().emblem = 355101102;
    reject(
        &start,
        &input,
        Replay(ReplayError::ContractEmblem(355101102)),
    );
    input.contract = Some(valid);
    let foreign =
        CharacterCatalog::new([9, 0, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]))
            .character_id(1, 8);
    for character in [foreign, start.lineup[0].0] {
        input.contract.as_mut().unwrap().boss_recruits[2] = character;
        reject(
            &start,
            &input,
            Replay(ReplayError::ContractMember {
                plane: 3,
                character,
            }),
        );
    }
    input.contract = Some(valid);
    selection
        .choose(action(0, 0), &start, &input, |_| 0)
        .unwrap();
}

#[test]
fn only_formal_boss_entries_grant_the_three_recruits_in_order() {
    let (start, mut input) = setup(true);
    let recruits = input.contract.unwrap().boss_recruits;
    input.blue_ocean_result = Some(118);
    for portal in [118, 113] {
        let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
        let (run, route) = selection
            .choose(action(0, 0), &start, &input, |_| 0)
            .unwrap();
        assert_eq!(run.environment().map(|env| env.selected), Some(id(portal)));
        assert_eq!(run.environment().map(|env| env.id), Some(id(118)));
        assert_eq!(run.economy().coins(), if portal == 113 { 9 } else { 3 });
        assert_eq!(run.items().equipment()[0].definition_id, GUARD);
        assert_eq!(run.items().equipment()[0].location, EquipmentLocation::Bag);
        let mut game = MatchSession::new(run, route).unwrap();
        let mut received = 0;
        let check = |run: &RunState, n| {
            assert_eq!(run.items().equipment().len(), 1);
            for (i, &character) in recruits.iter().enumerate() {
                let owned = run
                    .units()
                    .filter(|(_, u)| u.character == character)
                    .map(|(_, u)| u.copies())
                    .sum::<u32>();
                let pool = run.card_pool().unwrap();
                assert_eq!(owned, u32::from(i < n));
                assert_eq!(pool.remaining(character), pool.capacity(character) - owned);
            }
        };
        while game.route().stage() != RouteStage::Finished {
            if !matches!(game.route().current().id, "1-9" | "2-7" | "3-7") {
                check(game.run(), received);
                advance(&mut game);
                continue;
            }
            received += 1;
            check(game.run(), received);
            let old = game.start_battle(|| 42).unwrap();
            let retry = game.restart_battle().unwrap();
            game.leave_battle().unwrap();
            let current = game.reenter_battle(|| 45).unwrap();
            for stale in [old, retry] {
                assert_eq!(
                    game.finish_battle(
                        stale.id,
                        NodeResult::Win,
                        100.0,
                        &mut vec![],
                        |_| unreachable!()
                    ),
                    Err(FinishNodeError::StaleAttempt)
                );
                check(game.run(), received);
            }
            game.finish_battle(current.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
                .unwrap();
        }
        assert_eq!(received, 3);
        check(game.run(), 3);
    }
}

#[test]
fn a_full_bench_keeps_the_reward_and_a_ninth_copy_promotes_before_the_deal() {
    let (start, mut input) = setup(true);
    let target = start.catalog.s2_character(150302).unwrap();
    input.contract.as_mut().unwrap().boss_recruits = [target; 3];
    for copies in [0, 8] {
        let mut selection = EnvironmentSelection::new(91, 2, [118, 101, 102]).unwrap();
        let (run, route) = selection
            .choose(action(0, 0), &start, &input, |_| 0)
            .unwrap();
        let mut game = MatchSession::new(run, route).unwrap();
        while game.route().current().id != "1-8" {
            advance(&mut game);
        }
        let run = game.preparation().unwrap();
        let rewards = vec![CrystalReward::Character(target); copies];
        if copies > 0 {
            let drop = run.add_crystal(CrystalQuality::Gold, rewards);
            run.open_crystal(drop).unwrap();
        }
        let empty = run
            .board()
            .bench()
            .iter()
            .filter(|slot| slot.is_none())
            .count();
        let boxes = vec![CrystalReward::Box(EquipmentBoxKind::Basic); empty];
        let drop = run.add_crystal(CrystalQuality::White, boxes);
        run.open_crystal(drop).unwrap();
        assert!(!run.board().bench().contains(&None));
        run.set_shop_locked(copies == 0);
        let mut draws = vec![];
        let attempt = game.start_battle(|| 42).unwrap();
        game.finish_battle(attempt.id, NodeResult::Win, 100.0, &mut vec![], |bound| {
            draws.push(bound);
            0
        })
        .unwrap();
        assert_eq!(game.route().current().id, "1-9");
        let run = game.preparation().unwrap();
        let (reward, unit) = {
            let mut matching = run.units().filter(|(_, u)| u.character == target);
            let first = matching.next().unwrap();
            assert!(matching.next().is_none());
            first
        };
        assert_eq!(unit.copies(), copies as u32 + 1);
        assert_eq!(
            run.card_pool().unwrap().remaining(target),
            29 - copies as u32
        );
        if copies == 0 {
            assert_eq!(
                run.board().overflow()[0].and_then(BenchOccupant::unit),
                Some(reward)
            );
            assert!(draws.is_empty());
        } else {
            // 第九张合成三星。首张货架的一费候选只剩 3 × 30 减开局两张和补给一张。
            assert_eq!(draws[1], 87);
            assert_eq!(unit.stars, 3);
            assert_eq!(run.card_pool().unwrap().drawable(target), 0);
        }
        run.sell_unit(reward);
        assert_eq!(run.card_pool().unwrap().remaining(target), 30);
    }
}

#[test]
fn future_contract_awards_stay_out_of_preparation_diagnostics() {
    let (op, mut input) = setup(true);
    let replay = |inputs: &EnvironmentInputs| {
        let mut selection = EnvironmentSelection::new(91, 2, [118, 101, 102]).unwrap();
        let (r, t) = selection.choose(action(0, 0), &op, inputs, |_| 0).unwrap();
        MatchSession::new(r, t).unwrap()
    };
    let first = replay(&input);
    input.contract.as_mut().unwrap().boss_recruits.swap(0, 2);
    let second = replay(&input);
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
}
