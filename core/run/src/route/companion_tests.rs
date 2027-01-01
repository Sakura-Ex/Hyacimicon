use super::fury::FuryPlan;
use super::*;
use crate::{
    Difficulty,
    companion::{self, TeaOption},
    opponents::Plan,
    simulation::s2_fixture,
};

pub(super) fn tea(effect: u32, choice: TeaOption) -> (RouteProgress, RunState) {
    tea_with_animals(effect, choice, false)
}

fn tea_with_animals(effect: u32, choice: TeaOption, animals: bool) -> (RouteProgress, RunState) {
    let mut run = s2_fixture();
    assert!(run.set_difficulty(Difficulty::A8));
    let mut plan = Plan::draw(animals, |_| 0);
    plan.companion = companion::CompanionRoll::fixture(effect);
    let mut route = RouteProgress {
        index: ROUTE
            .iter()
            .position(|node| plan.companion.select(true).tea(node.key))
            .unwrap(),
        fury: FuryPlan::draw(&run, &mut |_| 0),
        ..RouteProgress::default()
    };
    route.reveal_opponents(&mut run, plan.into());
    run.companion.set_plane(route.plane());
    route.sync_version(&run);
    assert!(route.tea_due());
    let initial = route.clone();
    assert!(
        route
            .take_tea(&mut run, TeaOption::Gear, &mut vec![], |_| panic!())
            .is_err()
    );
    assert_eq!(route, initial);
    route
        .take_tea(&mut run, choice, &mut vec![], |_| 0)
        .unwrap();
    assert!(!route.tea_due());
    assert_eq!(route.current().kind, NodeKind::Boss);
    (route, run)
}

#[test]
fn hacked_wave_replaces_all_normals_and_keeps_separate_trotter_ids() {
    use crate::{
        Position, Unit,
        opponents::{MonsterId, SpawnId},
        route::session::MatchSession,
        simulation::DropTrigger,
    };
    for choice in [TeaOption::Event, TeaOption::Heal] {
        for roll in [0, 1] {
            let (mut route, mut run) = tea_with_animals(111003, choice, true);
            assert!(!run.companion.hacked_trotter);
            let character = run.catalog().s2_character(100402).unwrap();
            let unit = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            run.set_position(Position::Field(0), Some(unit)).unwrap();
            route.index = 9;
            route.sync_version(&run);
            assert_eq!(route.current().kind, NodeKind::Battle);
            run.enter_companion(route.current(), &mut |n| {
                assert_eq!(n, 5);
                roll
            });
            let changed = choice == TeaOption::Event && roll == 0;
            let mut g = MatchSession::new(run, route).unwrap();
            let preview = g.lineup_for(None).unwrap();
            assert_eq!(preview.members.len(), 5);
            assert_eq!(
                preview.hacked_trotters,
                if changed {
                    vec![SpawnId(1), SpawnId(2), SpawnId(3)]
                } else {
                    vec![]
                }
            );
            assert_eq!(preview.bonus_trotter, Some(SpawnId(4)));
            assert_eq!(preview.members[1].monster == MonsterId(800205075), changed);
            let start = g.start_battle(|| 33).unwrap();
            let first = g.battle_input(start.id).unwrap();
            assert_eq!(first.opponents, Some(preview.clone()));
            let restart = g.restart_battle().unwrap();
            let retry = g.battle_input(restart.id).unwrap();
            assert_eq!(retry.drop_rules, first.drop_rules);
            g.leave_battle().unwrap();
            let resumed = g.reenter_battle(|| 35).unwrap();
            for input in [first, retry, g.battle_input(resumed.id).unwrap()] {
                assert_eq!(input.opponents.as_ref(), Some(&preview));
                for i in 0..=4 {
                    let count = input
                        .drop_rules
                        .iter()
                        .filter(|r| r.trigger == DropTrigger::Defeat(SpawnId(i)))
                        .count();
                    if i == 4 {
                        assert!((1..=2).contains(&count));
                    } else if changed && i > 0 {
                        assert_eq!(count, 1);
                        assert!(
                            input
                                .drop_rules
                                .iter()
                                .any(|r| r.trigger == DropTrigger::Defeat(SpawnId(i))
                                    && r.quality == crate::items::CrystalQuality::Gold)
                        );
                    } else {
                        assert_eq!(count, 0);
                    }
                }
            }
        }
    }
}

#[test]
fn march_first_shops_on_entry_to_first_boss_after_the_tea_choice() {
    for (option, expected) in [(TeaOption::Event, 1), (TeaOption::Heal, 0)] {
        let (route, run) = tea(103005, option);
        assert_eq!(route.current().key, NodeId(1, 9));
        assert_eq!(run.board.bench().iter().flatten().count(), expected);
        assert_eq!(run.shop.offers().iter().flatten().count(), 5);
        assert_eq!(run.chamber().manual_refreshes, 0);
    }
}
