use super::*;

#[test]
fn check_duplicate_and_overflow_before_requesting_a_roll() {
    assert_eq!(
        CandidatePool::new([(1, 1), (1, 1)]).unwrap_err(),
        PoolError::Duplicate
    );
    assert_eq!(
        CandidatePool::new([(1, usize::MAX), (2, 1)]).unwrap_err(),
        PoolError::WeightOverflow
    );
    let mut empty = CandidatePool::new([(3, 0)]).unwrap();
    assert_eq!(
        empty.draw(|_| panic!()),
        Err(PoolError::Insufficient {
            required: 1,
            available: 0
        })
    );
}

#[test]
fn intervals_shrink_without_reordering_and_invalid_roll_keeps_pool() {
    let pool = CandidatePool::new([(9, 2), (2, 3), (4, 0), (7, 1)]).unwrap();
    for (roll, id) in [9, 9, 2, 2, 2, 7].into_iter().enumerate() {
        assert_eq!(pool.clone().draw(|_| roll), Ok(id));
    }
    let mut pool = pool;
    assert_eq!(
        pool.draw(|upper| upper),
        Err(PoolError::InvalidRoll {
            upper: 6,
            actual: 6
        })
    );
    assert_eq!(pool.draw(|_| 0), Ok(9));
    assert_eq!(
        pool.draw(|upper| {
            assert_eq!(upper, 4);
            2
        }),
        Ok(2)
    );
    assert_eq!(pool.draw(|_| panic!()), Ok(7));
}
