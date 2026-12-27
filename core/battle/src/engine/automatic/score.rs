//! 4.8 ComplexSkillAI 预检分。随机项仅由已登记的目标评分路径处理。

/// 首项即组初值。同谐开拓者在首项乘法映射为 1、次项加 10 后检查 11。
fn group(first: f64, terms: &[(bool, f64)]) -> f64 {
    terms.iter().fold(
        first,
        |v, &(multiply, x)| if multiply { v * x } else { v + x },
    )
}

/// 普通加分组在门槛为零时终止预检，成功时保留映射值。
pub(super) fn gated_skill(points: u8, minimum: u8) -> Option<f64> {
    let mapped = f64::from(u8::from(points >= minimum));
    (mapped != 0.).then(|| group(mapped, &[(false, 100.)]))
}

/// 普通攻击和战技预检平分时保留普攻。只比较同一角色的两个合法候选。
pub(super) fn prefers_skill(skill: f64, basic: f64) -> bool {
    skill > basic
}

/// 按声明顺序使用第一个命中段，单点特例优先于后续覆盖范围。
pub(super) fn mapped(
    x: f64,
    ranges: impl IntoIterator<Item = (f64, f64, f64, f64)>,
) -> Option<f64> {
    ranges.into_iter().find_map(|(lo, hi, a, b)| {
        if !(lo..=hi).contains(&x) {
            return None;
        }
        if lo == hi || x == lo {
            Some(a)
        } else if x == hi {
            Some(b)
        } else {
            Some(a + (b - a) * (x - lo) / (hi - lo))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::primitives::point_bonus;
    use super::*;

    #[test]
    fn huohuo_heal_target_matches_the_config_at_curve_boundaries() {
        for hp in [0., 0.5, 0.749999, 0.75, 0.750001, 1.] {
            for neighbors in 0..=2 {
                for controlled in [true, false] {
                    for drawn in [true, false] {
                        let mean_hp = (hp + 0.4 * f64::from(neighbors)) / f64::from(neighbors + 1);
                        let expected =
                            100. * (1. - mean_hp) * if neighbors == 2 { 1.5 } else { 1. }
                                + (10.0_f64 - 13.2 * hp).max(0.1)
                                + if controlled { 10. } else { 0. }
                                + if drawn { 100. } else { 0.1 } * 0.00010000006;
                        let actual = super::super::adjacent::target(
                            hp, mean_hp, neighbors, controlled, drawn,
                        );
                        assert!((actual - expected).abs() < 1e-10);
                    }
                }
            }
        }
    }

    #[test]
    fn huohuo_enemy_strength_and_buff_terms_match_all_tiers() {
        for level in [1., 3., 4.] {
            for (buffs, bonus) in [0., 60., 65., 70., 75., 80., 80.].into_iter().enumerate() {
                assert_eq!(
                    super::super::enemy_buffs::score(level, 0.1, buffs),
                    10. * level + bonus
                );
            }
        }
    }

    #[test]
    fn adjacent_scores_match_huohuo_at_each_resource_level() {
        for turns in 0..=4 {
            for hp in [0.01, 0.499999, 0.5, 0.500001, 1.] {
                for points in 0..=u8::MAX {
                    let previous = 0.1 * point_bonus(points)
                        + if turns > 0 { 0. } else { 40. }
                        + if hp < 0.5 { 100. } else { 0. };
                    let (basic, skill) =
                        super::super::adjacent::scores(f64::from(turns), hp, points);
                    assert_eq!((basic, skill), (10., previous), "{turns} {hp} {points}");
                    assert_eq!(prefers_skill(skill, basic), previous > 10.);
                }
            }
        }
    }
    #[test]
    fn precheck_uses_first_value_and_preserves_gate_bonus() {
        assert_eq!(group(1., &[(false, 10.)]), 11.);
        assert_eq!(group(1., &[(false, 1.), (true, 10000.)]), 20000.);
        assert_eq!(gated_skill(1, 2), None);
        assert_eq!(gated_skill(2, 2), Some(101.));
    }
    #[test]
    fn first_matching_range_handles_overlap_and_singletons() {
        let neighbours = [(0., 0.5, 100., 100.), (0., 1.5, 500., 500.)];
        assert_eq!(mapped(0., neighbours), Some(100.));
        assert_eq!(mapped(1., neighbours), Some(500.));
        assert_eq!(
            mapped(1., [(1., 1., 1000., 1000.), (0., 1., 0., 0.)]),
            Some(1000.)
        );
        assert_eq!(mapped(0.5, [(0., 1., 10., 20.)]), Some(15.));
        assert_eq!(mapped(2., neighbours), None);
    }
    #[test]
    fn black_tide_elite_at_ten_percent_keeps_herta_basic_at_two_points() {
        for (points, expected) in [(1, false), (2, false), (3, true)] {
            assert_eq!(
                prefers_skill(70. + 0.2 * point_bonus(points), 90.),
                expected
            );
        }
        assert!(!prefers_skill(89.999999, 90.));
        assert!(prefers_skill(90.000001, 90.));
    }
}
