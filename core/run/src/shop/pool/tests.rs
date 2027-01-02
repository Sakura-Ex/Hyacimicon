use super::*;

#[test]
fn doubled_shop_weights_follow_drawable_copies_and_never_inflate_stock() {
    let mut catalog = crate::tests::catalog([2, 0, 0, 0, 0], 3);
    Arc::get_mut(&mut catalog)
        .unwrap()
        .bind_s2_roles(&[100402, 111202])
        .unwrap();
    let mut pool = CardPool::new(catalog);
    pool.double_shop_weights(&[100402]);
    let first = pool.character_id(1, 0);
    let second = pool.character_id(1, 1);
    pool.reserve(first, 29);
    let group = DrawGroup::Tier(ShopTier::new(1).unwrap());
    assert_eq!(pool.available(group), 31);
    let mut fork = pool.clone();
    assert_eq!(
        pool.draw_group(group, |n| {
            assert_eq!(n, 32);
            1
        }),
        first
    );
    assert_eq!(pool.remaining(first), 0);
    assert_eq!(
        pool.draw_group(group, |n| {
            assert_eq!(n, 30);
            0
        }),
        second
    );
    fork.acquire_reserved(first, 9);
    assert_eq!(fork.remaining(first), 1);
    assert_eq!(
        fork.draw_group(group, |n| {
            assert_eq!(n, 30);
            0
        }),
        second
    );
    fork.return_owned(first, 1);
    assert_eq!(
        fork.draw_group(group, |n| {
            assert_eq!(n, 33);
            3
        }),
        first
    );
}

#[test]
fn owned_cap_blocks_dealing_but_preserves_stock() {
    let mut pool = CardPool::new(crate::tests::fixtures());
    let id = pool.character_id(1, 0);
    pool.reserve(id, 9);
    pool.acquire_reserved(id, 9);
    assert_eq!((pool.remaining(id), pool.drawable(id)), (21, 0));
    pool.return_owned(id, 1);
    assert_eq!((pool.remaining(id), pool.drawable(id)), (22, 22));
    pool.set_retreating(id, true);
    pool.exclude_from_shop(id);
    pool.set_retreating(id, false);
    assert_eq!((pool.remaining(id), pool.drawable(id)), (22, 0));
}

#[test]
fn counts_define_ids_and_capacity_per_character() {
    let mut pool = CardPool::new(crate::tests::catalog([2, 1, 2, 1, 1], 3));
    for (index, (cost, ordinal, copies)) in [
        (1, 0, 30),
        (1, 1, 30),
        (2, 0, 25),
        (3, 0, 18),
        (3, 1, 18),
        (4, 0, 10),
        (5, 0, 9),
    ]
    .into_iter()
    .enumerate()
    {
        let id = pool.character_id(cost, ordinal);
        assert_eq!(id.index(), index);
        assert_eq!((pool.capacity(id), pool.remaining(id)), (copies, copies));
    }
    let first = pool.character_id(1, 0);
    let second = pool.character_id(1, 1);
    pool.reserve(first, 30);
    assert_eq!(pool.capacity(first), 30);
    assert_eq!(pool.remaining(second), 30);
    assert_eq!(pool.deal(&[100, 0, 0, 0, 0], |_| 0), Some(second));
}
