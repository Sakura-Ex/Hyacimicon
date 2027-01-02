//! 单线程和并行批量基准。可按名称单独运行，或用 --verify 输出跨版本行为指纹。
mod benchmark;
use battle_core::{
    batch::{run_batch, run_batch_parallel, BatchRequest},
    decision::{Decision, DecisionPoint, Observation, Operation, Policy},
    diagnostics,
    engine::{BattleSession, BattleStep},
};
use sha2::{Digest, Sha256};
use std::time::Instant;

fn main() {
    let filter = std::env::args().nth(1);
    if filter.as_deref() == Some("--verify") {
        verify();
        return;
    }
    if filter.as_deref() == Some("--verify-player") {
        verify_player();
        return;
    }
    if filter.as_deref() == Some("--parallel") {
        let mut args = std::env::args().skip(2);
        let trials = args.next().map_or(512, |s| s.parse().unwrap());
        let workers = args.next().map_or(8, |s| s.parse().unwrap());
        parallel_bench(trials, workers);
        return;
    }
    let rounds = std::env::args()
        .nth(2)
        .map_or(9, |s| s.parse::<usize>().unwrap());
    assert!(
        rounds > 0 && rounds % 2 == 1,
        "use a positive odd round count"
    );
    benchmark::suite(filter.as_deref(), |name, count, run| {
        run(count);
        let mut samples = Vec::with_capacity(rounds);
        for _ in 0..rounds {
            let start = Instant::now();
            run(count);
            samples.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(count));
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "{name}: {:.3} us/op (min {:.3}, max {:.3})",
            samples[rounds / 2],
            samples[0],
            samples[rounds - 1]
        );
    });
}

/// 计入线程创建、回收和诊断记录排序。先验证整批，再交替测串行和各并行度。
fn parallel_bench(trials: u32, max_workers: usize) {
    let available = std::thread::available_parallelism().map_or(1, |n| n.get());
    assert!(trials > 0 && max_workers > 0);
    let cap = max_workers.min(available).min(trials as usize);
    let mut workers = 1;
    let mut sizes = vec![workers];
    while workers < cap {
        workers = (workers * 2).min(cap);
        sizes.push(workers);
    }
    println!("trials={trials} available={available} workers={sizes:?}");
    for (name, scene, _) in benchmark::scenes::scenes() {
        if name == "team-waves-128-idle" {
            continue;
        }
        let request = BatchRequest { trials, seed: 42 };
        let run = |workers| {
            if workers == 1 {
                run_batch(&scene, &request, &mut || false).unwrap()
            } else {
                run_batch_parallel(&scene, &request, workers, &|| false).unwrap()
            }
        };
        let expected = serde_json::to_vec(&run(1)).unwrap();
        let mut cases: Vec<_> = sizes
            .iter()
            .map(|&size| {
                assert_eq!(expected, serde_json::to_vec(&run(size)).unwrap());
                (size, Vec::with_capacity(9))
            })
            .collect();
        for _ in 0..9 {
            for (size, samples) in &mut cases {
                let start = Instant::now();
                std::hint::black_box(run(*size));
                samples.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(trials));
            }
            cases.reverse();
        }
        for (size, mut samples) in cases.into_iter().rev() {
            samples.sort_by(f64::total_cmp);
            println!(
                "{name}-w{size}: {:.3} us/op (min {:.3}, max {:.3})",
                samples[4], samples[0], samples[8]
            );
        }
    }
}

struct CheckPolicy<'a>(std::slice::Iter<'a, Decision>);

impl Policy for CheckPolicy<'_> {
    fn decide(
        &mut self,
        point: DecisionPoint,
        view: &Observation,
        legal: &[Operation],
    ) -> Option<Operation> {
        let expected = self.0.next().unwrap();
        assert_eq!((point, legal), (expected.point, expected.legal.as_slice()));
        assert_eq!(
            serde_json::to_vec(view).unwrap(),
            serde_json::to_vec(&expected.observation).unwrap()
        );
        legal.first().cloned()
    }
}

/// 把事件顺序、随机抽取、逐步观测、合法操作、终局和批次摘要一并纳入版本间比对。
fn verify() {
    for (name, input, _) in benchmark::scenes::scenes() {
        let mut digest = Sha256::new();
        let prepared = battle_core::engine::PreparedBattle::new(&input).unwrap();
        for seed in [0, 1, 42, 49, u64::MAX] {
            assert_eq!(
                serde_json::to_vec(&prepared.simulate(seed).unwrap()).unwrap(),
                serde_json::to_vec(&battle_core::engine::simulate(&input, seed).unwrap()).unwrap(),
            );
            let result = diagnostics::simulate(&input, seed, true).unwrap();
            assert!(!result.trace_truncated);
            digest.update(serde_json::to_vec(&result).unwrap());
            let mut session = BattleSession::new(&input, seed).unwrap();
            let mut windows = Vec::new();
            while let BattleStep::Decision(d) = session.advance().unwrap() {
                digest.update(serde_json::to_vec(d).unwrap());
                windows.push(d.clone());
                let (id, op) = (d.id, d.legal.first().cloned());
                session.submit(id, op).unwrap();
            }
            let expected = serde_json::to_vec(&session.into_result().unwrap()).unwrap();
            let mut check = CheckPolicy(windows.iter());
            let full =
                battle_core::engine::simulate_with_policy(&input, seed, &mut || false, &mut check)
                    .unwrap();
            assert!(check.0.next().is_none());
            assert_eq!(expected, serde_json::to_vec(&full).unwrap());
            let mut windows = windows.into_iter();
            let chosen = prepared
                .start(seed)
                .unwrap()
                .run_with_choices(&mut || false, &mut |point, legal| {
                    let expected = windows.next().unwrap();
                    assert_eq!((point, legal), (expected.point, expected.legal.as_slice()));
                    legal.first().cloned()
                })
                .unwrap();
            assert!(windows.next().is_none());
            assert_eq!(expected, serde_json::to_vec(&chosen).unwrap());
            digest.update(expected);
        }
        let request = BatchRequest {
            trials: 32,
            seed: 42,
        };
        let batch = run_batch(&input, &request, &mut || false).unwrap();
        let expected = serde_json::to_vec(&batch).unwrap();
        for workers in [1, 2, 4] {
            let result = run_batch_parallel(&input, &request, workers, &|| false).unwrap();
            assert_eq!(expected, serde_json::to_vec(&result).unwrap());
        }
        digest.update(expected);
        println!("{name} {:x}", digest.finalize());
    }
}

#[test]
fn stress_exercises_active_units_and_persistent_modifiers() {
    let (_, scene, _) = benchmark::scenes::scenes()
        .into_iter()
        .find(|(name, _, _)| *name == "stress")
        .unwrap();
    let result = battle_core::engine::simulate(&scene, 42).unwrap();
    assert_eq!(result.units.len(), 13);
    assert_eq!(result.summon_axes.len(), 2);
    assert!((result.elapsed_av - 450.).abs() < 1e-9);
    assert!(result.units[..8]
        .iter()
        .all(|unit| unit.modifiers.len() >= 5));
    assert!(result.units[8..]
        .iter()
        .all(|unit| unit.hp < 1_000_000. && unit.hp > 0.));
}

/// 每一段观测、可选技能名及目标、事件和最终结果共同确定玩家轨迹。
fn verify_player() {
    for (name, input, _) in benchmark::scenes::scenes() {
        let prepared = battle_core::engine::PreparedBattle::new(&input).unwrap();
        let mut digest = Sha256::new();
        for seed in [0, 1, 42, 49, u64::MAX] {
            let result =
                benchmark::run_player(prepared.start_player(seed).unwrap(), Some(&mut digest));
            digest.update(serde_json::to_vec(&result).unwrap());
        }
        println!("{name} {:x}", digest.finalize());
    }
}
