//! 4.7 金玫之剑舞，按行动前、命中、行动后分别断言。
use super::characters::remembrance::aglaea::SwordDance;

#[test]
fn aglaea_first_joint_uses_current_edge_before_converting_it() {
    for (stars, combo, edge, damage, remaining, layers, bonus) in [
        (1, 0.25, 30, 15.6, 30, 1, 0.),
        (2, 0.30, 40, 33.6, 40, 1, 0.),
        (3, 0.50, 150, 250., 50, 2, 4.),
    ] {
        let mut d = SwordDance::new(stars).unwrap();
        assert_eq!(d.combo_rate(), combo);
        d.before_action(false, true, false);
        d.after_ultimate();
        d.after_action();
        d.before_action(true, true, false);
        assert_eq!(d.edge(), edge);
        assert_eq!(d.layers(), 1);
        assert_eq!(d.pair_bonus(), 0.);
        assert!((d.true_damage(100.) - damage).abs() < 1e-9);
        d.finish_pair();
        d.after_action();
        assert_eq!(
            (d.edge(), d.layers(), d.pair_bonus()),
            (remaining, layers, bonus)
        );
    }
}

#[test]
fn aglaea_consecutive_bonus_requires_the_previous_action_to_be_hers() {
    let mut d = SwordDance::new(1).unwrap();
    for (active, own, ally, edge) in [
        (false, false, true, 0),
        (false, true, false, 0),
        (true, true, false, 10),
        (true, true, false, 25),
        (true, false, false, 25),
        (true, true, false, 35),
        (true, false, true, 40),
        (true, true, false, 50),
    ] {
        d.before_action(active, own, ally);
        d.after_action();
        assert_eq!(d.edge(), edge);
    }
}

#[test]
fn aglaea_caps_bloom_at_four_and_only_a_joint_spends_its_bonus() {
    let mut d = SwordDance::new(3).unwrap();
    d.after_ultimate();
    d.before_action(true, true, false);
    d.after_action();
    d.before_action(true, false, false);
    d.after_action();
    assert_eq!(d.pair_bonus(), 4.);
    d.before_action(true, true, false);
    d.finish_pair();
    assert_eq!(d.pair_bonus(), 0.);
    d.after_action();
    assert_eq!((d.edge(), d.layers()), (50, 3));
    d.before_action(true, true, false);
    assert_eq!(d.edge(), 200);
    d.finish_pair();
    d.after_action();
    assert_eq!((d.edge(), d.layers()), (100, 4));
    d.before_action(true, true, false);
    assert_eq!(d.edge(), 100);
    d.finish_pair();
    d.after_action();
    assert_eq!((d.edge(), d.layers(), d.pair_bonus()), (100, 4, 0.));
}
