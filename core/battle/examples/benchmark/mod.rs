//! 各项测量使用相同的场景、种子和批次大小。
pub mod scenes;
use battle_core::{
    batch::{run_batch, BatchRequest},
    decision::Automatic,
    diagnostics,
    engine::{simulate, simulate_with_policy, BattleSession, BattleStep, PreparedBattle},
};
use std::hint::black_box;

/// 逐项交给计时器或分配计数器。单场循环与批量评估都保留结果到本次调用结束。
pub fn suite(filter: Option<&str>, mut measure: impl FnMut(&str, u32, &mut dyn FnMut(u32))) {
    let mut matched = false;
    for (name, input, count) in scenes::scenes() {
        let mut case = |suffix: &str, n, run: &mut dyn FnMut(u32)| {
            let label = format!("{name}{suffix}");
            if filter.is_none_or(|only| only == label) {
                matched = true;
                measure(&label, n, run);
            }
        };
        case("", count, &mut |n| {
            repeat(n, |seed| simulate(&input, seed).unwrap())
        });
        case("-setup", 1024, &mut |n| {
            repeat(n, |seed| BattleSession::new(&input, seed).unwrap())
        });
        let prepared = PreparedBattle::new(&input).unwrap();
        case("-start", 1024, &mut |n| {
            repeat(n, |seed| prepared.start(seed).unwrap())
        });
        case("-prepared", count, &mut |n| {
            repeat(n, |seed| prepared.simulate(seed).unwrap())
        });
        if name == "team-waves-128-idle" {
            continue;
        }
        case("-batch", count, &mut |trials| {
            let request = BatchRequest { trials, seed: 0 };
            black_box(run_batch(&input, &request, &mut || false).unwrap());
        });
        if name == "duel" {
            continue;
        }
        case("-policy", count, &mut |n| {
            repeat(n, |seed| {
                simulate_with_policy(&input, seed, &mut || false, &mut Automatic).unwrap()
            })
        });
        case("-trace", count, &mut |n| {
            repeat(n, |seed| diagnostics::simulate(&input, seed, true).unwrap())
        });
        let mut root = BattleSession::new(&input, 42).unwrap();
        assert!(matches!(root.advance().unwrap(), BattleStep::Decision(_)));
        case("-fork", 1024, &mut |n| repeat(n, |_| root.fork().unwrap()));
    }
    assert!(matched, "unknown benchmark {filter:?}");
}

fn repeat<T>(count: u32, mut run: impl FnMut(u64) -> T) {
    for seed in 0..u64::from(count) {
        black_box(run(seed));
    }
}
