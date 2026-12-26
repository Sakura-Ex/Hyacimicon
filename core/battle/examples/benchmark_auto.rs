//! 单线程基准。可按名称单独运行，或用 --verify 输出跨版本行为指纹。
mod benchmark;
use battle_core::{
    batch::{run_batch, BatchRequest},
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
            while let BattleStep::Decision(d) = session.advance().unwrap() {
                digest.update(serde_json::to_vec(d).unwrap());
                let (id, op) = (d.id, d.legal.first().cloned());
                session.submit(id, op).unwrap();
            }
            digest.update(serde_json::to_vec(&session.into_result().unwrap()).unwrap());
        }
        let batch = run_batch(
            &input,
            &BatchRequest {
                trials: 32,
                seed: 42,
            },
            &mut || false,
        )
        .unwrap();
        digest.update(serde_json::to_vec(&batch).unwrap());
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
