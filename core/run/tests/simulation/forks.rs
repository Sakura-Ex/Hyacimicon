use super::*;

#[test]
fn divergent_forks_reject_foreign_input_even_at_the_same_step() {
    let mut parent = RunSession::new(42);
    let mut child = parent.fork().unwrap();
    let shared = parent.decision().0;
    parent.submit(shared, Op::Refresh).unwrap();
    child.submit(shared, Op::Choose(0)).unwrap();
    let a = parent.decision().0;
    let b = child.decision().0;
    assert_eq!(a.number(), b.number());
    assert_ne!(a, b);
    assert!(matches!(
        child.submit(a, Op::Shop(ShopAction::Lock(true))),
        Err(Error::Stale)
    ));
    assert!(matches!(parent.submit(b, Op::Choose(0)), Err(Error::Stale)));
    assert_eq!(child.decision().0, b);
    assert_eq!(parent.decision().0, a);
    assert!(!child.game().unwrap().run().shop().locked());
    child.submit(b, Op::Shop(ShopAction::Lock(true))).unwrap();
    parent.submit(a, Op::Choose(0)).unwrap();
    let mut nested = child.fork().unwrap();
    let shared = child.decision().0;
    nested
        .submit(shared, Op::Shop(ShopAction::Lock(false)))
        .unwrap();
    child
        .submit(shared, Op::Shop(ShopAction::Lock(false)))
        .unwrap();
    assert_eq!(nested.decision().1, child.decision().1);
    assert_ne!(nested.decision().0, child.decision().0);
}

#[test]
fn opening_refresh_is_atomic_and_forks_keep_random_progress() {
    let mut game = RunSession::new(42);
    let (id, View::Environments { options: first, .. }) = game.decision() else {
        panic!()
    };
    let mut fork = game.fork().unwrap();
    assert!(matches!(
        RunSession::new(42).submit(id, Op::Refresh),
        Err(Error::Stale)
    ));
    assert!(game.submit(id, Op::Choose(3)).is_err());
    game.submit(id, Op::Refresh).unwrap();
    assert!(matches!(game.submit(id, Op::Choose(0)), Err(Error::Stale)));
    let (
        id2,
        View::Environments {
            options,
            refresh_available: false,
        },
    ) = game.decision()
    else {
        panic!()
    };
    assert!(options.iter().all(|p| !first.contains(p)));
    assert!(game.submit(id2, Op::Refresh).is_err());
    step(&mut fork, Op::Refresh);
    assert_eq!(game.decision().1, fork.decision().1);
    assert_ne!(game.decision().0, fork.decision().0);
    step(&mut game, Op::Choose(1));
    assert!(fork.game().is_none());
    step(&mut fork, Op::Choose(1));
    assert_eq!(
        game.game().unwrap().run().environment().map(|env| env.id),
        fork.game().unwrap().run().environment().map(|env| env.id)
    );
}

#[test]
fn rivals_are_visible_before_the_environment_and_fixed_for_both_branches() {
    let mut found = std::collections::HashSet::new();
    for seed in 0..128 {
        let mut game = RunSession::new(seed);
        let preview = *game.rivals();
        for (i, rival) in preview.iter().enumerate() {
            found.insert(rival.id);
            assert!(!preview[..i].iter().any(|other| other.id == rival.id));
        }
        let mut fork = game.fork().unwrap();
        step(&mut game, Op::Refresh);
        step(
            &mut fork,
            Op::SetDifficulty(run_core::Difficulty::A8.stage(1).unwrap()),
        );
        for branch in [&mut game, &mut fork] {
            assert_eq!(branch.rivals(), &preview);
            step(branch, Op::Choose(0));
            assert_eq!(branch.rivals(), &preview);
        }
    }
    assert_eq!(found.len(), 20);
}

#[test]
fn battle_and_menu_forks() {
    let mut g = opening(135);
    let ActionResult::Battle(first) = step(&mut g, Op::Start) else {
        panic!()
    };
    let mut f = g.fork().unwrap();
    let ActionResult::Battle(retry) = step(&mut g, Op::Restart) else {
        panic!()
    };
    assert_eq!(first.seed, retry.seed);
    for game in [&mut g, &mut f] {
        step(game, Op::Pause);
        let ActionResult::Battle(next) = step(game, Op::Reenter) else {
            panic!()
        };
        assert_ne!(first.seed, next.seed);
        win(game);
        step(game, Op::Start);
        win(game);
        step(game, Op::Reveal);
    }
    assert_eq!(g.decision().1, f.decision().1);
    let (
        _,
        View::Playing(Decision::InvestmentSlots {
            options,
            refreshes: [3, 3, 3],
        }),
    ) = g.decision()
    else {
        panic!()
    };
    let mut fork = g.fork().unwrap();
    for _ in 0..3 {
        step(&mut g, Op::RefreshSlot(0));
        step(&mut fork, Op::RefreshSlot(0));
        assert_eq!(g.decision().1, fork.decision().1);
        assert_ne!(g.decision().0, fork.decision().0);
        let (_, View::Playing(Decision::InvestmentSlots { options: new, .. })) = g.decision()
        else {
            panic!()
        };
        assert!(!options.contains(&new[0]));
    }
    assert!(g.submit(g.decision().0, Op::RefreshSlot(0)).is_err());
}
