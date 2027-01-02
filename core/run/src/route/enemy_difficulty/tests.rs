use super::*;

#[test]
fn all_table_entries_are_read_verbatim() {
    for plane in 1..=3 {
        for d in 0..=300 {
            let stats = EnemyDifficultyStats::for_plane(plane, d).unwrap();
            assert_eq!(
                [stats.attack(), stats.hp(), stats.speed()],
                ENEMY_RATIOS[usize::from(plane - 1)][d as usize].map(f64::from)
            );
        }
    }
}
#[test]
fn last_row_and_first_extrapolated_level() {
    for (plane, attack, hp, speed) in [
        (1, 3.0564, 33702.730744558, 3.408),
        (2, 3.26204, 121219.202915407, 4.01),
        (3, 3.46768, 433491.287844806, 4.612),
    ] {
        let stats = EnemyDifficultyStats::for_plane(plane, 301).unwrap();
        assert!((stats.attack() - attack).abs() < 1e-12);
        assert!((stats.hp() - hp).abs() < 1e-6);
        assert!((stats.speed() - speed).abs() < 1e-12);
    }
    assert_eq!(
        EnemyDifficultyStats::for_plane(3, 300).unwrap().hp(),
        f64::from(416818.53_f32)
    );
    for (plane, d) in [(0, 0), (4, 301), (1, 100000), (3, u64::MAX)] {
        assert!(EnemyDifficultyStats::for_plane(plane, d).is_none());
    }
}
