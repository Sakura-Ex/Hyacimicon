impl Plan {
    pub fn draw(fantastic_animals: bool, draw: impl FnMut(usize) -> usize) -> Self {
        Self::generate(0, fantastic_animals, draw)
    }
}
use super::*;
#[test]
fn every_rival_has_a_valid_pool_and_plane_specific_bosses() {
    for (i, camp) in CAMPS.iter().enumerate() {
        assert!(!CAMPS[..i].iter().any(|c| c.id == camp.id));
        assert!(camp.normals.len() >= 3 && camp.elites.len() >= 2);
        let mut ids = std::collections::HashSet::new();
        for id in camp
            .normals
            .iter()
            .chain(camp.elites)
            .chain(camp.final_bosses)
            .chain([&camp.boss])
        {
            assert!(id.0 > 0 && ids.insert(id));
        }
        assert_eq!(camp.reveal(false, &mut |_| unreachable!()).boss, camp.boss);
        for (j, id) in camp.final_bosses.iter().enumerate() {
            assert_eq!(camp.reveal(true, &mut |_| j).boss, *id);
        }
    }
}
#[test]
fn route_replacements_use_current_node_and_active_assassins() {
    let plan = Plan::draw(false, |_| 0);
    for (i, node) in ROUTE.iter().enumerate() {
        let rival = plan.rivals[usize::from(node.plane() - 1)];
        let lineup = plan.lineup(i, *node, Some(3), None, &[4013, 4035], false);
        if node.kind == NodeKind::Supply {
            assert!(lineup.is_none());
            continue;
        }
        let enemies = lineup.unwrap();
        assert_eq!(enemies.rival, rival.id);
        assert!(!enemies.members.is_empty());
        if node.kind == NodeKind::Boss {
            assert_eq!(enemies.members[0].monster, rival.boss);
        }
        if node.kind == NodeKind::Battle {
            assert_eq!(enemies.members[3].monster, MonsterId(4032028));
            assert_eq!(enemies.members[2].monster, MonsterId(403202801));
            for level in 1..=4 {
                let group = plan
                    .lineup(
                        i,
                        RouteNode {
                            kind: NodeKind::Encounter,
                            ..*node
                        },
                        Some(level),
                        None,
                        &[4013, 4035],
                        false,
                    )
                    .unwrap();
                assert_eq!(group.members.len(), if level <= 2 { 4 } else { 5 });
                assert!(group.members.iter().all(|s| (1..=4).contains(&s.stars)
                    && (rival.elites.contains(&s.monster) || rival.normals.contains(&s.monster))));
            }
            assert_eq!(
                plan.lineup(
                    i,
                    RouteNode {
                        kind: NodeKind::Reward,
                        ..*node
                    },
                    None,
                    None,
                    &[],
                    true,
                )
                .unwrap()
                .members[0]
                    .monster,
                MonsterId(800205803)
            );
        }
    }
}

#[test]
fn console_rolls_keep_ids_stars_and_existing_trotters() {
    let plan = Plan::draw(true, |_| 0);
    let mut enemies = plan.lineup(2, ROUTE[2], None, None, &[4035], true).unwrap();
    let preview = enemies.clone();
    let mut rolls = [15, 14].into_iter();
    enemies.apply_console(15, false, |upper| {
        assert_eq!(upper, 100);
        rolls.next().unwrap()
    });
    assert_eq!(rolls.next(), None);
    assert_eq!(enemies.hacked_trotters, [SpawnId(1), SpawnId(2)]);
    assert_eq!(enemies.bonus_trotter, Some(SpawnId(4)));
    assert_eq!(enemies.console_trotters, [SpawnId(3)]);
    for (before, after) in preview.members.iter().zip(&enemies.members) {
        assert_eq!((before.id, before.stars), (after.id, after.stars));
        if after.id == SpawnId(3) {
            assert_eq!(before.monster.0, 403202801);
            assert_eq!(after.monster, SEQUENCE_TROTTER);
        } else {
            assert_eq!(before, after);
        }
    }
    let mut reward = plan
        .lineup(0, ROUTE[0], None, Some(TrotterTheme::Super), &[], false)
        .unwrap();
    reward.apply_console(30, false, |_| panic!("already trotter"));
    assert!(reward.console_trotters.is_empty());
}

#[test]
fn virus_converts_normals_on_each_encounter_branch_and_protects_assassins() {
    let plan = Plan::draw(true, |_| 0);
    for (i, node) in ROUTE.iter().copied().enumerate() {
        for level in 1..=4 {
            let Some(mut base) = plan.lineup(i, node, Some(level), None, &[4013, 4035], false)
            else {
                continue;
            };
            let infected = plan
                .lineup(i, node, Some(level), None, &[4013, 4035], true)
                .unwrap();
            let start = if node.kind == NodeKind::Encounter && level >= 3 {
                2
            } else {
                1
            };
            let count = match node.kind {
                NodeKind::Battle => 1,
                NodeKind::Encounter => 3,
                _ => 0,
            };
            for member in base.members.iter_mut().skip(start).take(count) {
                member.monster = SEQUENCE_TROTTER;
                base.hacked_trotters.push(member.id);
            }
            assert_eq!(infected, base);
        }
    }
}

#[test]
fn bonus_trotter_is_an_independent_one_in_twenty_extra_slot() {
    let base = Plan::draw(false, |_| 0);
    for roll in 0..20 {
        let mut calls = 0;
        let mut regular_draws = 0;
        let plain = Plan::draw(false, |_| {
            regular_draws += 1;
            0
        });
        let plan = Plan::draw(true, |n| {
            calls += 1;
            if calls <= regular_draws {
                0
            } else {
                assert_eq!(n, 20);
                roll
            }
        });
        assert_eq!(plain.rivals, plan.rivals);
        assert_eq!(plain.companion, plan.companion);
        for (i, node) in ROUTE.iter().enumerate() {
            let original = base.lineup(i, *node, Some(4), None, &[4013, 4035], false);
            let Some(mut actual) = plan.lineup(i, *node, Some(4), None, &[4013, 4035], false)
            else {
                assert_eq!(node.kind, NodeKind::Supply);
                continue;
            };
            if roll == 0 && node.kind != NodeKind::Boss {
                let bonus = actual.members.pop().unwrap();
                assert_eq!(actual.bonus_trotter.take(), Some(bonus.id));
                assert_eq!(bonus.id, SpawnId(actual.members.len() as u16));
                assert_eq!(bonus.monster, MonsterId(800205075));
            }
            assert_eq!(Some(actual), original);
        }
    }
}

#[test]
fn encounter_trotters_are_bound_to_the_revealed_difficulty() {
    let mut plan = Plan::draw(false, |_| 0);
    let index = ROUTE
        .iter()
        .position(|n| n.kind == NodeKind::Encounter)
        .unwrap();
    plan.bonus_trotters[index] = [false, true, false, true];
    for level in [2, 1, 3, 4, 2] {
        let lineup = plan
            .lineup(index, ROUTE[index], Some(level), None, &[], false)
            .unwrap();
        assert_eq!(lineup.bonus_trotter.is_some(), level % 2 == 0);
    }
}
