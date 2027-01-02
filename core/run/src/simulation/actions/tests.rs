use super::*;

#[test]
fn only_third_plane_diamond_supply_can_roll_crown_and_emblems() {
    use crate::generated_run_catalog::STAR_EMBLEMS;
    for plane in 1..=3 {
        for (i, id) in [350601, 350602].into_iter().enumerate() {
            assert_eq!(
                diamond_supply(plane, |n| {
                    assert_eq!(n, if plane == 3 { 4 } else { 2 });
                    i
                }),
                id
            );
        }
    }
    assert_eq!(diamond_supply(3, |_| 2), crate::items::WEALTH_DIAMOND);
    for (index, &id) in STAR_EMBLEMS.iter().enumerate() {
        let mut draws = [(4, 3), (STAR_EMBLEMS.len(), index)].into_iter();
        assert_eq!(
            diamond_supply(3, |n| {
                let (size, value) = draws.next().unwrap();
                assert_eq!(size, n);
                value
            }),
            id
        );
        assert!(draws.next().is_none());
    }
}
