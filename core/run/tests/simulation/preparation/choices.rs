use super::*;

#[test]
fn silver_wolf_unlocks_in_star_order_and_cannot_skip_the_console() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[150602; 9], &[]);
    let wolf = field(&mut g, 150602, 0);
    let mut chosen = Vec::new();
    for expected in 1..=3 {
        let Menu::SilverWolf { star, options } = g.observe().menu else {
            panic!("{:?}", g.observe().menu)
        };
        assert_eq!(star, expected);
        assert_ne!(options[0], options[1]);
        for id in options {
            assert_eq!(
                currency_wars_rules::silver_wolf_console_star(id.number()),
                Some(star)
            );
        }
        only_choices(&mut g, 2);
        assert_eq!(g.observe(), g.fork().unwrap().observe());
        #[cfg(feature = "diagnostics")]
        {
            let mut trace = g.trace().unwrap().clone();
            trace.events.last_mut().unwrap().visible.swap(0, 1);
            assert!(matches!(
                RunSession::replay_all(trace),
                Err(Error::ReplayMismatch { .. })
            ));
        }
        let mut fork = g.fork().unwrap();
        step(&mut fork, Op::Choose(1));
        assert_eq!(
            fork.observe()
                .run
                .unwrap()
                .traits
                .silver_wolf_console
                .last(),
            Some(&options[1].number())
        );
        step(&mut g, Op::Choose(0));
        chosen.push(options[0].number());
        assert_eq!(g.observe().run.unwrap().traits.silver_wolf_console, chosen);
    }
    check_replay(&g);
    let team = lineup(&mut g);
    assert_eq!(
        team.members
            .iter()
            .find(|m| m.unit == wolf)
            .unwrap()
            .silver_wolf_console,
        chosen
    );
}

#[test]
fn svarog_starts_with_three_colors_and_keeps_the_next_choices_on_fork() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[110702], &[]);
    field(&mut g, 110702, 0);
    let Menu::Svarog(first) = g.observe().menu else {
        panic!()
    };
    assert_eq!(
        first
            .iter()
            .map(|(id, cost)| (id.number(), *cost))
            .collect::<Vec<_>>(),
        [(1001, 0), (2001, 0), (3001, 0)]
    );
    only_choices(&mut g, 3);
    step(&mut g, Op::Choose(0));
    assert_eq!(lineup(&mut g).svarog, [1001]);
    win(&mut g);
    let Menu::Svarog(next) = g.observe().menu else {
        panic!("{:?}", g.observe().menu)
    };
    assert_eq!(next.len(), 4);
    assert_eq!(next[3].0.number(), 4001);
    assert_eq!(next[3].1, 0);
    assert!(
        !next
            .iter()
            .any(|(id, _)| matches!(id.number(), 1001 | 1003 | 5001))
    );
    assert_eq!(g.observe(), g.fork().unwrap().observe());
    let coins = g.observe().run.unwrap().coins;
    let available = next.iter().filter(|(_, cost)| *cost <= coins).count();
    only_choices(&mut g, available);
    for (i, (id, price)) in next.iter().enumerate() {
        let mut fork = g.fork().unwrap();
        if *price > coins {
            rejected(&mut fork, Op::Choose(i));
            continue;
        }
        step(&mut fork, Op::Choose(i));
        let state = fork.observe().run.unwrap();
        assert_eq!(state.coins, coins - price);
        assert_eq!(state.traits.svarog_enhancements, [1001, id.number()]);
        check_replay(&fork);
    }
}

#[test]
fn three_star_clara_can_unlock_five_more_selections_once() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[110702; 9], &[]);
    field(&mut g, 110702, 0);
    step(&mut g, Op::Choose(2));
    step(&mut g, Op::Start);
    win(&mut g);
    let Menu::Svarog(next) = g.observe().menu else {
        panic!()
    };
    let ultimate = next.iter().position(|(id, _)| id.number() == 5001).unwrap();
    step(&mut g, Op::Choose(ultimate));
    for remaining in (1..=5).rev() {
        let obs = g.observe();
        assert_eq!(obs.run.unwrap().traits.svarog_pending, remaining);
        let Menu::Svarog(choices) = obs.menu else {
            panic!()
        };
        assert_eq!(choices.len(), 4);
        assert!(choices.iter().all(|(id, _)| id.number() != 5001));
        rejected(&mut g, Op::Gear(GearAction::SellEquipment(0)));
        step(&mut g, Op::Choose(3));
    }
    assert_eq!(g.observe().run.unwrap().traits.svarog_pending, 0);
    check_replay(&g);
}

#[test]
fn console_interrupts_spotlight_repositioning_and_resumes_the_saved_pair() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[150602], &[]);
    reposition_before_spotlight(&mut g);
    let saved = g.observe().menu;
    step(&mut g, Op::ReturnToPreparation);
    let previous = g.observe().menu;
    field(&mut g, 150602, 0);
    assert!(matches!(g.observe().menu, Menu::SilverWolf { .. }));
    only_choices(&mut g, 2);
    step(&mut g, Op::Choose(0));
    assert_eq!(g.observe().menu, previous);
    step(&mut g, Op::ReturnToSelection);
    assert_eq!(g.observe().menu, saved);
    check_replay(&g);
}
