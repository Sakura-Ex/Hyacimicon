//! 对比角色机制组装与重复模拟。场景指纹和固定种子结果在计时区间外计算。
use battle_core::{
    diagnostics::ScenarioFile,
    elements::{Element, ElementProfile},
    engine::simulate,
    model::{Effect, HpCost, Scenario, TalentTemplate, Target},
};
use sha2::{Digest, Sha256};
use std::{hint::black_box, time::Instant};

fn base() -> Scenario {
    let mut s = ScenarioFile::from_slice(include_bytes!("duel.json"))
        .unwrap()
        .battle;
    let hero = &mut s.allies[0];
    hero.stats.max_hp = 28306.0;
    hero.initial_hp = 288.0;
    hero.actions[0].effects.insert(
        0,
        Effect::ConsumeHp {
            target: Target::SelfUnit,
            cost: HpCost::Max { ratio: 0.45 },
            minimum_hp: 0.0,
        },
    );
    let foe = &mut s.waves[0][0];
    foe.stats.max_hp = 5000000.0;
    foe.initial_hp = foe.stats.max_hp;
    for id in ["hero", "enemy"] {
        s.mechanics.element_profiles.insert(
            id.into(),
            ElementProfile {
                damage_bonus: [(Element::Wind, 0.0)].into(),
                resistance: [(Element::Wind, 0.0)].into(),
            },
        );
    }
    s
}

fn prepare(base: &Scenario, stars: u8) -> Scenario {
    let mut s = base.clone();
    s.add_blade_front_talents("hero", stars).unwrap();
    s
}

fn median<T>(n: u64, mut run: impl FnMut(u64) -> T) -> f64 {
    let mut times = [0.0; 9];
    for t in &mut times {
        let start = Instant::now();
        for seed in 0..n {
            black_box(run(seed));
        }
        *t = start.elapsed().as_secs_f64() * 1e6 / n as f64;
    }
    times.sort_by(f64::total_cmp);
    times[4]
}

fn main() {
    let b = base();
    for stars in 1..=3 {
        let s = prepare(&b, stars);
        let mut results = Sha256::new();
        for seed in 0..128 {
            results.update(serde_json::to_vec(&simulate(&s, seed).unwrap()).unwrap());
        }
        println!(
            "{stars} input={:x} results={:x}",
            Sha256::digest(serde_json::to_vec(&s).unwrap()),
            results.finalize()
        );
        let source = include_str!("../rules/blade-front.talent");
        let compile = median(1000, |_| {
            TalentTemplate::compile(black_box(source), stars).unwrap()
        });
        println!("{stars} compile={compile:.3} us");
        let assembly = median(4000, |_| prepare(&b, stars));
        let runtime = median(1500, |seed| simulate(&s, seed).unwrap());
        println!("{stars} prepare={assembly:.3} us simulate={runtime:.3} us");
    }
}
