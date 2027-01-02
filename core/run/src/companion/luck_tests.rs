use super::*;
use crate::simulation::{Operation, RunAccount, RunSession};

#[cfg(feature = "diagnostics")]
#[test]
fn old_account_without_luck_reads_as_disabled() {
    let mut raw = serde_json::to_value(RunAccount::STANDARD).unwrap();
    let field = raw.as_object_mut().unwrap().remove("lucky_escapade");
    assert_eq!(field, Some(false.into()));
    assert_eq!(
        serde_json::from_value::<RunAccount>(raw).unwrap(),
        RunAccount::STANDARD
    );
}

const PAIRS: [(u32, u32); 9] = [
    (102001, 102007),
    (102002, 102007),
    (102003, 102007),
    (104001, 104003),
    (104002, 104004),
    (105006, 105007),
    (109001, 109002),
    (112005, 112007),
    (112006, 112008),
];

#[test]
fn lucky_only_changes_eligible_effects_and_keeps_the_tea_plane() {
    for &base in EFFECTS.iter().copied().flatten() {
        let original = CompanionRoll::fixture(base);
        let upgraded = PAIRS.iter().find(|p| p.0 == base).map(|p| p.1);
        for percent in [0, 19, 20, 99] {
            let mut roll = original;
            let mut calls = 0;
            roll.try_lucky(|bound| {
                calls += 1;
                assert_eq!(bound, 100);
                percent
            });
            assert_eq!(calls, usize::from(upgraded.is_some()));
            let first = original.select(false);
            let after = roll.select(false);
            assert_eq!(first.id, after.id);
            assert_eq!(
                after.effect.0,
                upgraded.filter(|_| percent < 20).unwrap_or(base)
            );
            for node in crate::route::ROUTE {
                assert_eq!(first.tea(node.key), after.tea(node.key));
            }
            assert_eq!(roll.select(true), after);
        }
    }
}

#[test]
fn account_upgrades_are_drawn_once_and_survive_refresh_fork_and_replay() {
    let mut account = RunAccount::STANDARD;
    assert!(!account.lucky_escapade && RunAccount::fully_unlocked(false).lucky_escapade);
    account.lucky_escapade = true;
    let (seed, base) = (0..10000)
        .find_map(|seed| {
            let base = RunSession::new(seed);
            let original = base.companion();
            (PAIRS.iter().any(|p| p.0 == original.effect.0)
                && original != RunSession::with_account(seed, account).companion())
            .then_some((seed, base))
        })
        .unwrap();
    #[cfg(feature = "diagnostics")]
    let mut active = RunSession::with_account_trace(seed, account, true);
    #[cfg(not(feature = "diagnostics"))]
    let mut active = RunSession::with_account(seed, account);
    let pal = active.companion();
    assert_eq!(pal.id, base.companion().id);
    assert!(PAIRS.contains(&(base.companion().effect.0, pal.effect.0)));
    assert_eq!(active.rivals(), base.rivals());
    assert_eq!(active.opening_affixes(), base.opening_affixes());
    assert_eq!(active.decision().1, base.decision().1);
    active
        .submit(active.decision().0, Operation::Refresh)
        .unwrap();
    let mut fork = active.fork().unwrap();
    for g in [&mut active, &mut fork] {
        assert_eq!(g.companion(), pal);
        g.submit(g.decision().0, Operation::Choose(0)).unwrap();
        assert_eq!(g.companion(), pal);
        assert_eq!(g.account(), account);
    }
    #[cfg(feature = "diagnostics")]
    {
        let trace = active.trace().unwrap();
        assert_eq!(trace.companion.1, pal.effect.0);
        assert_eq!(
            RunSession::replay_all(trace.clone()).unwrap().trace(),
            Some(trace)
        );
        let mut tampered = trace.clone();
        tampered.account.lucky_escapade = false;
        assert!(RunSession::replay_all(tampered).is_err());
    }
}
