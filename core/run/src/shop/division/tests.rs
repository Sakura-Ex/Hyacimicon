use super::*;
use crate::Difficulty;

#[test]
fn all_mapped_stages_and_the_irregular_attack_steps_are_present() {
    for (i, curve) in ATTACK.iter().enumerate() {
        let d = Difficulty::try_from(i as u8).unwrap();
        assert_eq!(d.configured_stage_count() as usize, curve.len());
        for n in 1..=d.configured_stage_count() {
            let r = d.stage(n).unwrap().level_ratios();
            assert_eq!(
                (r.hp_percent, r.attack_percent, r.counter_percent),
                (HP[i], curve[n as usize - 1], 100)
            );
        }
    }
    let a = |n| {
        Difficulty::A4
            .stage(n)
            .unwrap()
            .level_ratios()
            .attack_percent
    };
    assert_eq!((a(5), a(6), a(7)), (285, 275, 285));
    assert_eq!(
        Difficulty::A8
            .stage(u32::MAX)
            .unwrap()
            .level_ratios()
            .attack_percent,
        2400
    );
}
