use super::*;

#[test]
fn replacing_the_giant_awards_the_original_bundle_even_if_the_new_spawn_escapes() {
    use crate::{environment::TrotterTheme, opponents::Plan, route::ROUTE};
    let mut group = Plan::draw(false, |_| 0)
        .lineup(21, ROUTE[21], None, Some(TrotterTheme::Super), &[], false)
        .unwrap();
    let giant = group.giant_trotter.unwrap();
    group.apply_console(15, true, |_| 0);
    assert_eq!(group.console_trotters, [giant]);
    let bundle = || {
        (0..12)
            .map(|i| {
                let trigger = if i < 11 {
                    DropTrigger::Replaced(giant)
                } else {
                    DropTrigger::Defeat(giant)
                };
                (
                    DropRule {
                        id: DropId(i),
                        trigger,
                        quality: Q::Gold,
                    },
                    single(Q::Gold, R::Coins(u32::from(i))),
                )
            })
            .collect::<Vec<_>>()
    };
    let original = receipt_drops(bundle(), &[], 0.).unwrap();
    assert_eq!(original.len(), 11);
    assert_eq!(
        receipt_drops(bundle(), &[DropId(3)], 100.).unwrap(),
        original
    );
    for (end, count) in [
        (SpawnOutcome::Exited { min_hp_ratio: 0.2 }, 11),
        (SpawnOutcome::Defeated, 12),
    ] {
        let rows: Vec<_> = group
            .members
            .iter()
            .map(|m| {
                (
                    m.id,
                    if m.id == giant {
                        end
                    } else {
                        SpawnOutcome::Pending
                    },
                )
            })
            .collect();
        let receipt = receipt::SpawnReceipt::new(&group, &rows).unwrap();
        let earned: Vec<_> = bundle()
            .into_iter()
            .filter_map(|(rule, drop)| receipt.triggered(rule.trigger, 0.).then_some(drop))
            .collect();
        assert_eq!(earned.len(), count);
        assert_eq!(earned[..11], original);
    }
}

#[test]
fn independent_trotters_can_be_claimed_separately_but_each_bundle_is_atomic() {
    let plan = || {
        [4, 4, 1, 1]
            .into_iter()
            .enumerate()
            .map(|(i, spawn)| {
                (
                    DropRule {
                        id: DropId(i as u16),
                        trigger: DropTrigger::Defeat(SpawnId(spawn)),
                        quality: Q::Blue,
                    },
                    single(Q::Blue, R::Coins(i as u32)),
                )
            })
            .collect()
    };
    for offset in [0, 2] {
        let ids = [DropId(offset), DropId(offset + 1)];
        assert_eq!(
            receipt_drops(plan(), &ids, 100.).unwrap(),
            ids.map(|d| single(Q::Blue, R::Coins(d.0.into())))
        );
        assert_eq!(
            receipt_drops(plan(), &ids[..1], 100.),
            Err(Error::InvalidDropReceipt)
        );
    }
    assert_eq!(
        receipt_drops(plan(), &[DropId(0), DropId(3)], 100.),
        Err(Error::InvalidDropReceipt)
    );
}
#[test]
fn dual_drops_require_both_receipts_and_keep_separate_contents() {
    let plan = || {
        [0, 1]
            .map(|i| {
                (
                    DropRule {
                        id: DropId(i),
                        trigger: DropTrigger::Defeat(SpawnId(4)),
                        quality: Q::Gold,
                    },
                    single(Q::Gold, R::Coins(u32::from(i) + 1)),
                )
            })
            .to_vec()
    };
    assert!(receipt_drops(plan(), &[], 100.).unwrap().is_empty());
    for i in 0..2 {
        assert_eq!(
            receipt_drops(plan(), &[DropId(i)], 100.),
            Err(Error::InvalidDropReceipt)
        );
    }
    let drops = receipt_drops(plan(), &[DropId(1), DropId(0)], 0.).unwrap();
    assert_eq!(
        drops,
        vec![single(Q::Gold, R::Coins(1)), single(Q::Gold, R::Coins(2))]
    );
}

#[test]
fn extra_trotter_bundle_weights_by_plane() {
    for (plane, expected) in [
        (1, [35, 10, 35, 10, 8, 2, 0]),
        (2, [8, 2, 42, 13, 25, 10, 0]),
        (3, [0, 0, 10, 5, 50, 25, 10]),
    ] {
        let mut counts = [0; 7];
        for roll in 0..100 {
            let index = match bonus_trotter_reward(plane, roll) {
                (Q::White, 1) => 0,
                (Q::White, 2) => 1,
                (Q::Blue, 1) => 2,
                (Q::Blue, 2) => 3,
                (Q::Gold, 1) => 4,
                (Q::Gold, 2) => 5,
                (Q::Rainbow, 1) => 6,
                _ => panic!(),
            };
            counts[index] += 1;
        }
        assert_eq!(counts, expected);
    }
}

#[test]
fn configured_quantity_keeps_whole_units_and_rolls_only_remainder() {
    assert_eq!(quantity(20000, |_| panic!()), 2);
    for units in [
        11000, 1200, 6600, 1000, 13000, 12000, 6700, 6000, 5000, 1500,
    ] {
        let total: usize = (0..10000)
            .map(|roll| {
                quantity(units, |n| {
                    assert_eq!(n, 10000);
                    roll
                })
            })
            .sum();
        assert_eq!(total, units);
    }
}
#[test]
fn simulation_accepts_all_training_pools() {
    let mut game = RunSession::new(42);
    game.submit(game.decision().0, Operation::Choose(0))
        .unwrap();
    let run = game.game().unwrap().run();
    let mut rng = Draws::attempt(405, Stream::Settlement);
    for key in [
        NodeId(1, 1),
        NodeId(1, 2),
        NodeId(1, 8),
        NodeId(2, 6),
        NodeId(3, 6),
    ] {
        for tea in [false, true] {
            let drops = reward_node(run, key, tea, &mut rng);
            assert!(!drops.is_empty());
            assert!(drops.iter().all(|d| d.valid_for(run)));
            if tea && key == NodeId(2, 6) {
                assert_eq!(drops.len(), 7);
                assert!(
                    matches!(&*drops[2].contents, [R::Character(a),R::Character(b),R::Character(c)] if a==b && b==c && run.actual_cost(*a).number()==3)
                );
            }
        }
    }
    // 普通节点应保留配置中的固定矿，并覆盖各行的可选额外掉落。
    for (node, min, max) in [
        (NodeId(1, 1), 4, 5),
        (NodeId(1, 2), 4, 6),
        (NodeId(1, 8), 6, 9),
        (NodeId(2, 6), 5, 9),
        (NodeId(3, 6), 4, 8),
    ] {
        let mut limits = (usize::MAX, 0);
        for _ in 0..2048 {
            let group = reward_node(run, node, false, &mut rng);
            limits = (limits.0.min(group.len()), limits.1.max(group.len()));
            if matches!(node, NodeId(1, 8) | NodeId(2, 6)) {
                assert!(
                    group
                        .iter()
                        .any(|d| d.contents.as_ref() == [R::Box(GearBox::Basic)])
                );
            }
            if node == NodeId(3, 6) {
                assert!(
                    group
                        .iter()
                        .any(|d| d.contents.as_ref() == [R::Box(GearBox::Advanced)])
                );
            }
        }
        assert_eq!(limits, (min, max), "{node:?}");
    }
    for node in crate::route::ROUTE {
        if matches!(node.kind, NodeKind::Battle | NodeKind::Encounter) {
            assert!(!reward_node(run, node.key, false, &mut rng).is_empty());
        }
    }
    for plane in 1..=3 {
        for level in 1..=5 {
            let drop = encounter(run, plane, level, &mut rng);
            assert!(drop.valid_for(run));
            match (plane, level) {
                (1, 1) => assert_eq!(&*drop.contents, [R::Coins(2)]),
                (1, 2) => assert_eq!(&*drop.contents, [R::ShopRefreshes(4)]),
                (2, 4) => assert_eq!(&*drop.contents, [R::Item(Item::PerfectProjector)]),
                (3, 2) => assert!(
                    matches!(&*drop.contents,[R::Character(id)] if run.actual_cost(*id).number()==5)
                ),
                (3, 4) => assert_eq!(&*drop.contents, [R::Equipment(WEALTH_DIAMOND)]),
                (_, 5) => assert_eq!(drop.quality, Q::Rainbow),
                _ => {}
            }
        }
    }
    for quality in [Q::White, Q::Blue, Q::Gold, Q::Rainbow] {
        for _ in 0..128 {
            let drop = crystal(run, quality, &mut rng);
            assert_eq!(drop.quality, quality);
            assert!(drop.valid_for(run), "{drop:?}");
        }
    }
}
