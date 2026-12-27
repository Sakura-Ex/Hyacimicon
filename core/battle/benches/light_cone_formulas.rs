//! 用同一组输入比较生成包的跨 crate 调用开销。cargo bench --bench formulas
use battle_core::light_cones::formulas::*;
use std::{hint::black_box, time::Instant};

const SIZE: usize = 4096;
const N: usize = 4 * 1024 * 1024;
const ROUNDS: usize = 13;

fn exercise<const CASE: u8>(levels: &[u8; SIZE], inputs: &[f64; SIZE]) -> f64 {
    let mut sum = 0.;
    for i in 0..N {
        let j = i & (SIZE - 1);
        let rank = levels[j];
        let x = inputs[j];
        let value = match CASE {
            0 => harmony::shine_bright_like_her::action_advance(rank, []),
            1 => destruction::no_shifts_on_rainy_days::ultimate_defense_ignore(rank, []),
            2 => hunt::in_the_night::basic_and_skill_damage(rank, [x]),
            3 => elation::until_the_flowers_bloom_again::extra_regeneration(rank, [x]),
            4 => elation::dazzled_by_a_flowery_world::capped_allies(rank, [x, 11., 2.]),
            5 => elation::dazzled_by_a_flowery_world::capped_allies(
                rank,
                [
                    x,
                    inputs[(j + 1) & (SIZE - 1)],
                    inputs[(j + 2) & (SIZE - 1)],
                ],
            ),
            _ => unreachable!(),
        };
        sum += value.unwrap_or(0.);
    }
    black_box(sum)
}

fn sample<const CASE: u8>(levels: &[u8; SIZE], inputs: &[f64; SIZE]) -> u128 {
    let t = Instant::now();
    let checksum = exercise::<CASE>(black_box(levels), black_box(inputs));
    let elapsed = t.elapsed().as_nanos();
    black_box(checksum);
    elapsed
}

fn main() {
    // 固定输入序列，在计时区间外生成。常量、叠影及带动态参数的调用分别比较。
    let mut state = 0x56765432u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state >> 8
    };
    let levels = std::array::from_fn(|_| (next() % 5 + 1) as u8);
    let inputs = std::array::from_fn(|_| next() as f64 / 32768.);
    let mut samples = [[0; ROUNDS]; 6];
    for i in 0..ROUNDS {
        samples[0][i] = sample::<0>(&levels, &inputs);
        samples[1][i] = sample::<1>(&levels, &inputs);
        samples[2][i] = sample::<2>(&levels, &inputs);
        samples[3][i] = sample::<3>(&levels, &inputs);
        samples[4][i] = sample::<4>(&levels, &inputs);
        samples[5][i] = sample::<5>(&levels, &inputs);
    }
    for (name, mut times) in [
        "fixed",
        "rank",
        "scale",
        "floor",
        "min-fixed",
        "min-dynamic",
    ]
    .into_iter()
    .zip(samples)
    {
        times.sort_unstable();
        println!(
            "{name:12} {:>7.3} ns/次",
            times[ROUNDS / 2] as f64 / N as f64
        );
    }
}
