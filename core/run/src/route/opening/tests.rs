use super::*;
use crate::route::RouteStage;

#[test]
fn only_a_granted_character_changes_the_first_deal() {
    let catalog = crate::tests::catalog([3, 2, 1, 0, 0], 3);
    let extra = catalog.character_id(1, 2);
    let start = StandardOpening {
        layout: Layout {
            offers: 5,
            field: 13,
            bench: 9,
        },
        starting_hp: 80,
        lineup: [
            (catalog.character_id(1, 0), Position::Field(0)),
            (catalog.character_id(1, 1), Position::Field(1)),
            (catalog.character_id(2, 0), Position::Field(2)),
            (catalog.character_id(2, 1), Position::Bench(0)),
        ],
        catalog,
        bonuses: OpeningBonuses::default(),
    };
    for (direct, expected) in [(true, [87, 86, 85, 84, 83]), (false, [88, 87, 86, 85, 84])] {
        let mut run = start.prepare().unwrap();
        if direct {
            run.grant_reward_character(extra);
        } else {
            run.add_crystal(
                crate::items::CrystalQuality::Blue,
                [crate::items::CrystalReward::Character(extra)],
            );
        }
        let mut draws = Vec::new();
        RouteProgress::opening(&mut run, start.bonuses, |n| {
            draws.push(n);
            0
        });
        assert_eq!(
            draws.into_iter().skip(1).step_by(2).collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
#[should_panic(expected = "starting HP must be positive")]
fn rejects_zero_health_before_dealing() {
    RunState::start_standard(
        Layout {
            offers: 5,
            field: 10,
            bench: 9,
        },
        crate::tests::fixtures(),
        0,
        std::array::from_fn(|i| (crate::tests::character(i), Position::Bench(i))),
        |_| unreachable!(),
    );
}

#[test]
fn opening_reserves_lineup_before_a_single_free_deal() {
    let catalog = crate::tests::catalog([3, 2, 1, 0, 0], 3);
    let ones = [0, 1, 2].map(|i| catalog.character_id(1, i));
    let twos = [0, 1].map(|i| catalog.character_id(2, i));
    let lineup = [
        (ones[0], Position::Field(0)),
        (ones[1], Position::Field(1)),
        (twos[0], Position::Field(2)),
        (twos[1], Position::Bench(0)),
    ];
    let start = |mut seed: u32| {
        let mut bounds = Vec::new();
        let (run, route) = RunState::start_standard(
            Layout {
                offers: 5,
                field: 13,
                bench: 9,
            },
            Arc::clone(&catalog),
            80,
            lineup,
            |bound| {
                bounds.push(bound);
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as usize % bound
            },
        );
        (run, route, bounds)
    };
    let (mut run, route, draws) = start(42);
    let (copy, copy_route, copy_draws) = start(42);
    assert_eq!(route, copy_route);
    assert_eq!(
        (route.current().id, route.stage(), route.entered_nodes()),
        ("1-1", RouteStage::NodeEntered, 1)
    );
    assert_eq!(draws, [100, 88, 100, 87, 100, 86, 100, 85, 100, 84]);
    assert_eq!(draws, copy_draws);
    assert_eq!(run.shop.offers(), copy.shop.offers());
    assert_eq!(
        (
            run.economy.coins(),
            run.economy.level(),
            run.economy.experience()
        ),
        (3, 3, 0)
    );
    assert_eq!(
        run.health(),
        Health {
            current: 80,
            maximum: 80
        }
    );
    for (id, pos) in lineup {
        let slot = match pos {
            Position::Field(i) => run.board.field()[i],
            Position::Bench(i) => run.board.bench()[i].and_then(crate::board::BenchOccupant::unit),
            Position::Overflow(_) => unreachable!(),
        };
        assert_eq!(
            *run.unit(slot.unwrap()),
            Unit {
                character: id,
                stars: 1
            }
        );
    }
    let pool = run.card_pool().unwrap();
    for id in ones
        .into_iter()
        .chain(twos)
        .chain([catalog.character_id(3, 0)])
    {
        let held = lineup.iter().filter(|(ch, _)| *ch == id).count() as u32;
        let offered = run
            .shop
            .offers()
            .iter()
            .filter(|ch| **ch == Some(id))
            .count() as u32;
        assert_eq!(pool.remaining(id), pool.capacity(id) - held - offered);
        assert_eq!(pool.remaining(id), copy.card_pool().unwrap().remaining(id));
    }
    run.buy_shop_offer(0).unwrap();
    assert_eq!(run.economy.coins(), 2);
    assert_eq!(copy.economy.coins(), 3);
    assert!(copy.shop.offers()[0].is_some());
}
