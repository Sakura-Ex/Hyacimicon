use super::*;

#[test]
fn kill_rewards_use_the_attempt_seed_independently_of_settlement() {
    let next = |seed| Draws::attempt(seed, Stream::KillLoot).below(1 << 24);
    assert_eq!(next(35), next(35));
    assert_ne!(next(35), next(36));
    assert_ne!(
        next(35),
        Draws::attempt(35, Stream::Settlement).below(1 << 24)
    );
}
