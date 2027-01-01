use super::*;

#[test]
fn glove_has_one_percent_in_each_slot_and_cannot_repeat() {
    let mut seen = [0; 2];
    for roll in 0..100 {
        let options = draw_console(3, &mut |n| if n == 100 { roll } else { 0 });
        assert_ne!(options[0], options[1]);
        for (i, id) in options.into_iter().enumerate() {
            seen[i] += usize::from(id == GLOVE);
        }
    }
    assert_eq!(seen, [1, 1]);
}

#[test]
fn every_ordinary_pair_is_reachable_once_in_each_order() {
    for (star, count) in [(1, 4), (2, 8), (3, 8)] {
        let mut all = std::collections::BTreeSet::new();
        for first in 0..count {
            for second in 0..count - 1 {
                let pair = draw_console(star, &mut |n| {
                    if n == 100 {
                        99
                    } else if n == count {
                        first
                    } else {
                        second
                    }
                });
                assert_ne!(pair[0], pair[1]);
                for id in pair {
                    assert_eq!(
                        currency_wars_rules::silver_wolf_console_star(id.number()),
                        Some(star)
                    );
                }
                assert!(all.insert(pair.map(ConsoleId::number)));
            }
        }
    }
}
