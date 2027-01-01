use super::*;
use run_core::{
    UnitId,
    environment::{GrowthGain, GrowthProperty, GrowthReplay, GrowthStart},
};

fn bound() -> StandardOpening {
    let mut setup = opening();
    std::sync::Arc::get_mut(&mut setup.catalog)
        .unwrap()
        .bind_s2_roles(&[122202, 111202, 120402, 110502, 121102, 120302])
        .unwrap();
    setup
}

fn game_for(portal: u32, input: &EnvironmentInputs) -> MatchSession {
    let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
    let (run, route) = selection
        .choose(action(0, 0), &bound(), input, |_| 0)
        .unwrap();
    MatchSession::new(run, route).unwrap()
}

fn schedule(portal: u32, start: GrowthStart) -> EnvironmentInputs {
    let recruit = match portal {
        136 => opening().catalog.character_id(1, 2),
        137 => opening().catalog.character_id(2, 1),
        _ => unreachable!(),
    };
    let count = match start {
        GrowthStart::Opening => 20,
        GrowthStart::AfterOpening => 19,
    };
    let gains = (0..count)
        .map(|i| GrowthGain {
            property: if i % 3 == 0 {
                GrowthProperty::ExtraSpeedAddedRatio1
            } else {
                GrowthProperty::ExtraAttackAddedRatio1
            },
            micros: (i + 1) * 1100,
        })
        .collect();
    EnvironmentInputs {
        growth_replay: Some(GrowthReplay {
            recruit,
            start,
            gains,
        }),
        ..Default::default()
    }
}

fn visible(run: &RunState, holder: UnitId, expected: &[GrowthGain]) {
    assert_eq!(run.growth_triggers(), Some((holder, expected.len())));
    assert_eq!(run.growth_gains(holder), Some(expected));
    for property in [
        GrowthProperty::ExtraSpeedAddedRatio1,
        GrowthProperty::ExtraAttackAddedRatio1,
        GrowthProperty::ExtraBackPowerBase,
    ] {
        let total: u64 = expected
            .iter()
            .filter(|gain| gain.property == property)
            .map(|gain| u64::from(gain.micros))
            .sum();
        assert_eq!(run.growth_bonus_micros(holder, property), Some(total));
    }
}

#[test]
fn explicit_schedule_errors_preserve_candidates_and_do_not_deal() {
    use EnvironmentError::*;
    for (target, chosen) in [(136, 136), (137, 137), (136, 113), (137, 113)] {
        let mut selection = EnvironmentSelection::new(91, 2, [101, chosen, 150]).unwrap();
        let before = *selection.options().unwrap();
        let initial = schedule(target, GrowthStart::Opening);
        let mut reject = |mut input: EnvironmentInputs, expected| {
            input.blue_ocean_result = Some(target);
            assert_eq!(
                selection
                    .choose(action(0, 1), &bound(), &input, |_| unreachable!())
                    .unwrap_err(),
                expected
            );
            assert_eq!(selection.options(), Some(&before));
            assert_eq!(selection.revision(), 0);
        };
        reject(
            EnvironmentInputs::default(),
            Missing(RequiredInput::GrowthReplay),
        );
        for (start, expected) in [(GrowthStart::Opening, 20), (GrowthStart::AfterOpening, 19)] {
            for actual in [0, expected - 1, expected + 1] {
                let mut input = schedule(target, start);
                let r = input.growth_replay.as_mut().unwrap();
                r.gains = vec![r.gains[0]; actual].into();
                reject(
                    input,
                    Replay(ReplayError::GrowthLength { expected, actual }),
                );
            }
            for slot in [0, expected - 1] {
                let mut input = schedule(target, start);
                input.growth_replay.as_mut().unwrap().gains[slot].micros = 0;
                reject(
                    input,
                    Replay(ReplayError::EmptyGrowthGain {
                        entry: 21 - expected + slot,
                    }),
                );
            }
        }
        let mut wrong = schedule(target, GrowthStart::Opening);
        let other = opening().catalog.character_id(3, 0);
        wrong.growth_replay.as_mut().unwrap().recruit = other;
        reject(wrong, Replay(ReplayError::GrowthRecruit(other)));
        if target == 136 {
            let mut wrong = schedule(target, GrowthStart::Opening);
            let recruit = opening().catalog.character_id(1, 0);
            wrong.growth_replay.as_mut().unwrap().recruit = recruit;
            reject(wrong, Replay(ReplayError::GrowthRecruit(recruit)));
        }
        let mut valid = initial;
        valid.blue_ocean_result = Some(target);
        let (run, route) = selection
            .choose(action(0, 1), &bound(), &valid, |_| 0)
            .unwrap();
        assert_eq!(route.current().id, "1-1");
        assert_eq!(run.environment().map(|env| env.id), Some(id(target)));
        assert_eq!(run.environment().map(|env| env.selected), Some(id(chosen)));
    }
}

#[test]
fn battle_members_get_only_active_environment_gains_and_height_once() {
    use run_core::route::session::EnvironmentBonus;
    for portal in [136, 137] {
        let mut input = schedule(portal, GrowthStart::Opening);
        let gains = &mut input.growth_replay.as_mut().unwrap().gains;
        gains[1] = GrowthGain {
            property: GrowthProperty::ExtraHeight,
            micros: 2_000_000,
        };
        let first = gains[0];
        let mut game = game_for(portal, &input);
        game.reposition(Position::Bench(1), Position::Field(0))
            .unwrap();
        advance(&mut game);
        let attempt = game.start_battle(|| 42).unwrap();
        let roster = game.battle_roster(attempt.id).unwrap();
        assert_eq!(
            roster.members[0].environment,
            Some(EnvironmentBonus::Growth(vec![first]))
        );
        assert_eq!(roster.members[0].extra_height, 2);
        assert!(
            roster.members[1..]
                .iter()
                .all(|member| member.environment.is_none())
        );
    }
    let mut game = game_for(145, &Default::default());
    let attempt = game.start_battle(|| 43).unwrap();
    for member in game.battle_roster(attempt.id).unwrap().members {
        assert_eq!(
            member.environment,
            Some(EnvironmentBonus::Evolution(
                game.run().evolution_boost(member.unit).unwrap()
            ))
        );
    }
}

#[test]
fn only_the_current_prefix_is_active_on_the_original_instance() {
    for portal in [136, 137] {
        let mut input = schedule(portal, GrowthStart::Opening);
        input.growth_replay.as_mut().unwrap().gains[1].micros = 987654321;
        let mut game = game_for(portal, &input);
        let holder = game.run().board().bench()[1].unwrap().unit().unwrap();
        let record = input.growth_replay.as_mut().unwrap();
        assert_eq!(game.run().unit(holder).stars, 2);
        let pool = game.run().card_pool().unwrap();
        let initial = if portal == 136 { 30 } else { 25 - 1 };
        let on_shelf = game
            .run()
            .shop()
            .offers()
            .iter()
            .filter(|&&c| c == Some(record.recruit))
            .count() as u32;
        assert_eq!(pool.remaining(record.recruit), initial - 3 - on_shelf);
        let gains = record.gains.clone();
        record.gains[1].micros = 1234567;
        visible(game.run(), holder, &gains[..1]);
        assert!(!format!("{:?}", game.run()).contains("987654321"));
        let other = game.run().board().bench()[0].unwrap().unit().unwrap();
        if portal == 137 {
            assert_eq!(
                game.run().unit(holder).character,
                game.run().unit(other).character
            );
        }
        assert_eq!(game.run().growth_gains(other), None);
        let mut old = game.clone();
        game.reposition(Position::Bench(1), Position::Field(0))
            .unwrap();
        advance(&mut game);
        visible(game.run(), holder, &gains[..2]);
        visible(old.run(), holder, &gains[..1]);
        let sold = old.preparation().unwrap();
        let unit = *sold.unit(holder);
        sold.sell_unit(holder);
        let replacement = sold.insert_unit(unit);
        sold.set_position(Position::Bench(1), Some(replacement))
            .unwrap();
        advance(&mut old);
        assert_eq!(old.run().growth_triggers(), None);
        for unit in [holder, replacement, other] {
            assert_eq!(old.run().growth_gains(unit), None);
            assert_eq!(old.run().growth_bonus_micros(unit, gains[0].property), None);
        }
        visible(game.run(), holder, &gains[..2]);
    }
}

#[test]
fn all_formal_nodes_apply_a_single_record_and_totals_do_not_wrap() {
    for portal in [136, 137] {
        for (start_at, skip) in [(GrowthStart::Opening, 0), (GrowthStart::AfterOpening, 1)] {
            for selected in [portal, 113] {
                let mut input = schedule(portal, start_at);
                input.blue_ocean_result = Some(portal);
                let max = GrowthGain {
                    property: GrowthProperty::ExtraSpeedAddedRatio1,
                    micros: u32::MAX,
                };
                input.growth_replay.as_mut().unwrap().gains.fill(max);
                let mut game = game_for(selected, &input);
                let holder = game.run().board().bench()[1].unwrap().unit().unwrap();
                let mut entered = 0;
                let mut last = None;
                let mut choices = 0;
                loop {
                    let node = game.route().current();
                    if game.route().stage() != RouteStage::SupplyChoice && last != Some(node.id) {
                        entered += 1;
                        last = Some(node.id);
                    }
                    match game.route().stage() {
                        RouteStage::NodeEntered => {}
                        RouteStage::InvestmentChoice | RouteStage::SupplyChoice => choices += 1,
                        RouteStage::Finished => {}
                        _ => unreachable!(),
                    }
                    visible(game.run(), holder, &[max; 20][..entered - skip]);
                    if game.route().stage() == RouteStage::Finished {
                        break;
                    }
                    advance(&mut game);
                }
                assert_eq!((entered, choices), (20, 6));
                assert_eq!(
                    game.run().growth_bonus_micros(holder, max.property),
                    Some((20 - skip as u64) * u64::from(u32::MAX))
                );
            }
        }
    }
}
