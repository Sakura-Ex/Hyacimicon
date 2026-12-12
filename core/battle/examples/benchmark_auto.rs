//! 单线程自动战斗基准，解析与预热在计时区间外完成。
use battle_core::model::{BattleEvent, Trigger};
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
