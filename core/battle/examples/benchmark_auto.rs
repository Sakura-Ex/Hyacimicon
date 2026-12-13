//! 单线程自动战斗基准，解析与预热在计时区间外完成。
use battle_core::{
    batch::{run_batch, BatchRequest},
    decision::Automatic,
    diagnostics::{self, ScenarioFile},
    engine::{simulate, simulate_with_policy},
    model::{BattleEvent, BattleResult, Trigger},
};
use std::{hint::black_box, time::Instant};

fn main() {
    for (name, bytes, trials) in [
        ("duel", include_bytes!("duel.json").as_slice(), 600),
        (
            "team-waves",
            include_bytes!("team-waves.json").as_slice(),
            120,
        ),
        (
            "team-waves-128-idle",
            include_bytes!("team-waves.json").as_slice(),
            120,
        ),
        (
            "anaxa",
            include_bytes!("anaxa-s2-full-battle.json").as_slice(),
            20,
        ),
    ] {
        let mut input = ScenarioFile::from_slice(bytes).unwrap().battle;
        if name == "team-waves-128-idle" {
            // 该场景没有灼烧，用未触发的监听器测量无关事件的分派成本。
            input.mechanics.triggers = vec![
                Trigger {
                    owner: input.allies[0].id.clone(),
                    event: BattleEvent::BeforeBurnDamage,
                    subject: None,
                    action: None,
                    uses: 0,
                    effects: vec![],
                    expires_on: None,
                    duration: 0,
                };
                128
            ];
        }
        measure_single(name, trials, |seed| simulate(&input, seed).unwrap());
        if matches!(name, "team-waves" | "anaxa") {
            measure_single(&format!("{name}-policy"), trials, |seed| {
                simulate_with_policy(&input, seed, &mut || false, &mut Automatic).unwrap()
            });
            measure_single(&format!("{name}-trace"), trials, |seed| {
                diagnostics::simulate(&input, seed, true).unwrap()
            });
        }
        if name != "team-waves-128-idle" {
            measure(&format!("{name}-batch"), trials, |count| {
                let request = BatchRequest {
                    trials: count,
                    seed: 0,
                };
                black_box(run_batch(&input, &request, &mut || false).unwrap());
            });
        }
    }
}

fn measure_single(name: &str, trials: u32, mut run: impl FnMut(u64) -> BattleResult) {
    measure(name, trials, |count| {
        for seed in 0..u64::from(count) {
            black_box(run(seed));
        }
    });
}

fn measure(name: &str, trials: u32, mut run: impl FnMut(u32)) {
    run(1);
    let mut samples = [0.0; 7];
    for sample in &mut samples {
        let start = Instant::now();
        run(trials);
        *sample = start.elapsed().as_secs_f64() * 1e6 / f64::from(trials);
    }
    samples.sort_by(f64::total_cmp);
    println!("{name}: {:.2} us/battle", samples[3]);
}
