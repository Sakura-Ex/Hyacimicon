use run_core::{
    Layout, Position, RunState, Unit, UnitId,
    board::{CharacterCatalog, CharacterSpec},
    items::EquipmentLocation,
    route::{NodeKind, NodeOutcome, NodeResult, RouteProgress, RouteStage},
    shop::CardPool,
};
use std::{hint::black_box, time::Instant};

#[derive(Clone)]
struct Fixture {
    run: RunState,
    route: RouteProgress,
    rng: u64,
}

fn fixture() -> Fixture {
    let catalog =
        CharacterCatalog::new([15, 15, 14, 15, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 5,
            field: 13,
            bench: 9,
        },
        CardPool::new(catalog.into()),
    )
    .with_equipment_catalog(
        run_core::items::EquipmentCatalog::new(
            [(1, 2, 12)],
            Default::default(),
            Default::default(),
        )
        .into(),
    );
    run.set_shop_progress(7, 0);
    run.set_coins(100);
    run.set_health(run_core::Health {
        current: 100,
        maximum: 100,
    });
    for slot in 0..5 {
        run.set_offer(slot, Some(run.catalog().character_id(2, slot)));
    }
    Fixture {
        run,
        route: RouteProgress::default(),
        rng: 1,
    }
}

fn place(run: &mut RunState, cost: u8, ordinal: usize, stars: u8, pos: Position) -> UnitId {
    let id = run.insert_unit(Unit {
        character: run.catalog().character_id(cost, ordinal),
        stars,
    });
    run.set_position(pos, Some(id)).unwrap();
    id
}

fn equip(run: &mut RunState, owner: UnitId, slot: usize, definition_id: u32) {
    let index = run.items().equipment().len();
    run.add_equipment(definition_id);
    run.set_equipment_location(index, EquipmentLocation::Equipped { unit: owner, slot });
}

fn buy(f: &mut Fixture) -> UnitId {
    f.run.buy_shop_offer(0).unwrap()
}

fn below(rng: &mut u64) -> impl FnMut(usize) -> usize + '_ {
    |bound| {
        *rng ^= *rng << 13;
        *rng ^= *rng >> 7;
        *rng ^= *rng << 17;
        ((u128::from(*rng) * bound as u128) >> 64) as usize
    }
}

fn refresh(f: &mut Fixture) {
    f.run.buy_shop_refresh(below(&mut f.rng)).unwrap();
}

fn settle(f: &mut Fixture, outcome: NodeOutcome) {
    if matches!(outcome, NodeOutcome::Combat { .. }) {
        f.route.start_battle(&f.run).unwrap();
    }
    black_box(
        f.route
            .finish_node(&mut f.run, outcome, below(&mut f.rng))
            .unwrap(),
    );
}

// 一个样本计时整批操作，克隆、输入准备、析构均在计时区间外。
fn measure<R>(name: &str, template: &Fixture, steps: usize, op: impl Fn(&mut Fixture) -> R) {
    const BATCH: usize = 256;
    const SAMPLES: usize = 51;
    let mut times = Vec::with_capacity(SAMPLES);
    for sample in 0..SAMPLES + 5 {
        let mut batch = vec![template.clone(); BATCH];
        for (i, f) in batch.iter_mut().enumerate() {
            f.rng = (1 + sample * BATCH + i) as u64 * 0x9e3779b9;
        }
        let start = Instant::now();
        for f in &mut batch {
            black_box(op(black_box(f)));
        }
        let elapsed = start.elapsed();
        black_box(&batch);
        if sample >= 5 {
            times.push(elapsed.as_secs_f64() * 1e6 / (BATCH * steps) as f64);
        }
    }
    times.sort_by(f64::total_cmp);
    let median = times[25];
    println!(
        "{name:28} {:8.3} {:8.3} {:8.3} {:12.0}",
        times[5],
        median,
        times[45],
        1e6 / median
    );
}

fn main() {
    println!(
        "{:28} {:>8} {:>8} {:>8} {:>12}",
        "scenario", "p10 us", "p50 us", "p90 us", "steps/s"
    );
    let base = fixture();
    measure("buy_one", &base, 1, buy);

    let mut full = base.clone();
    for slot in 0..9 {
        place(&mut full.run, 1, slot, 1, Position::Bench(slot));
    }
    let first = place(&mut full.run, 2, 0, 1, Position::Field(0));
    full.run.set_offer(1, full.run.shop().offers()[0]);
    let mut check = full.clone();
    let id = buy(&mut check);
    assert_eq!(
        (check.run.unit(id).stars, check.run.economy().coins()),
        (2, 96)
    );
    measure("buy_two_full_bench", &full, 1, buy);

    for slot in 0..2 {
        let filler = full.run.board().bench()[slot].unwrap().unit().unwrap();
        full.run.sell_unit(filler);
    }
    let second = place(&mut full.run, 2, 0, 2, Position::Bench(0));
    place(&mut full.run, 2, 0, 2, Position::Bench(1));
    equip(&mut full.run, first, 0, 1);
    equip(&mut full.run, second, 0, 2);
    let mut check = full.clone();
    let id = buy(&mut check);
    assert_eq!(
        (
            check.run.unit(id).stars,
            check.run.items().equipment()[0].definition_id
        ),
        (3, 12)
    );
    measure("buy_chain_with_equipment", &full, 1, buy);

    measure("refresh_five", &base, 1, refresh);
    let mut empty_tier = base.clone();
    place(&mut empty_tier.run, 5, 0, 3, Position::Field(0));
    let five = empty_tier.run.catalog().character_id(5, 0);
    assert_eq!(empty_tier.run.card_pool().unwrap().remaining(five), 0);
    measure("refresh_exhausted_tier", &empty_tier, 1, refresh);

    for (name, stars) in [("sell_one", 1), ("sell_three_equipped", 3)] {
        let mut f = base.clone();
        let unit = place(&mut f.run, 2, 0, stars, Position::Field(0));
        if stars == 3 {
            for slot in 0..3 {
                equip(&mut f.run, unit, slot, 10);
            }
        }
        measure(name, &f, 1, |f| f.run.sell_unit(unit));
    }

    let mut battle = base.clone();
    place(&mut battle.run, 1, 14, 1, Position::Field(0));
    for _ in 0..2 {
        let opening_coins = battle.run.economy().coins();
        settle(&mut battle, NodeOutcome::RewardClaimed { opening_coins });
    }
    battle
        .route
        .complete_investment(&mut battle.run, below(&mut battle.rng))
        .unwrap();
    for (name, xp) in [("settle_battle", 0), ("settle_level_up", 50)] {
        battle.run.set_shop_progress(7, xp);
        let mut check = battle.clone();
        settle(
            &mut check,
            NodeOutcome::Combat {
                result: NodeResult::Win,
                progress_percent: 100.0,
            },
        );
        assert_eq!(check.run.economy().level(), if xp == 0 { 7 } else { 8 });
        measure(name, &battle, 1, |f| {
            settle(
                f,
                NodeOutcome::Combat {
                    result: NodeResult::Win,
                    progress_percent: 100.0,
                },
            )
        });
    }

    // 第一阶段的八个正式节点各执行刷新、购买、结算三个操作。
    let mut mixed = base.clone();
    place(&mut mixed.run, 1, 14, 1, Position::Field(0));
    measure("stage_one_mixed", &mixed, 24, |f| {
        for _ in 0..8 {
            match f.route.stage() {
                RouteStage::InvestmentChoice => {
                    f.route
                        .complete_investment(&mut f.run, below(&mut f.rng))
                        .unwrap();
                }
                RouteStage::SupplyChoice => {
                    let equipment = [1];
                    let supply = run_core::route::SupplyOption {
                        character: f.run.catalog().character_id(1, 0),
                        equipment: &equipment,
                    };
                    f.route
                        .take_supply(&mut f.run, &[supply; 3], 0, below(&mut f.rng))
                        .unwrap();
                }
                _ => {}
            }
            refresh(f);
            buy(f);
            let outcome = if f.route.current().kind == NodeKind::Reward {
                NodeOutcome::RewardClaimed {
                    opening_coins: f.run.economy().coins(),
                }
            } else {
                NodeOutcome::Combat {
                    result: NodeResult::Win,
                    progress_percent: 100.0,
                }
            };
            settle(f, outcome);
        }
    });
}
