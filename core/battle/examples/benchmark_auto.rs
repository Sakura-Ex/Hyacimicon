//! 单线程自动战斗基准，解析与预热在计时区间外完成。
use battle_core::{diagnostics::ScenarioFile, engine::simulate};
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
            "anaxa",
            include_bytes!("anaxa-s2-full-battle.json").as_slice(),
            20,
        ),
    ] {
        let input = ScenarioFile::from_slice(bytes).unwrap().battle;
        black_box(simulate(&input, 0).unwrap());
        let mut samples = [0.0; 7];
        for sample in &mut samples {
            let start = Instant::now();
            for seed in 0..trials {
                black_box(simulate(&input, seed).unwrap());
            }
            *sample = start.elapsed().as_secs_f64() * 1e6 / trials as f64;
        }
        samples.sort_by(f64::total_cmp);
        println!("{name}: {:.2} us/battle", samples[3]);
    }
}
